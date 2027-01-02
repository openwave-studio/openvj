//! The show thread: renders the composition and presents the output windows in step with
//! their displays, so the interface can't hold the output up.
//!
//! Stage 1 of the `move-output-to-render-thread` change. The interface thread still plays
//! the composition (clock, clips, inputs) and sends a [`Snapshot`] of it every tick. This
//! thread renders the newest one with its own clock, maps it to the screens and presents
//! each output window. Both threads use the engine through one lock, each for a millisecond
//! or so at a time; the interface never holds it while it draws or rebuilds its lists.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use openvj_core::{ClipId, Composition, Effect, ModInputs, OutputSetup};
use openvj_render::{Engine, Overlay, PresentWindow, Presenter, wgpu};

/// The pace while no output window is showing: the monitors and Syphon still need frames.
const IDLE_FRAME: Duration = Duration::from_micros(16_667);
/// Snapshots kept waiting at most; older ones are dropped (after their events).
const MAX_QUEUED: usize = 8;

/// The engine, shared by the interface thread (uploads, thumbnails, settings) and the show
/// thread (rendering).
#[derive(Clone)]
pub struct SharedEngine(Arc<Mutex<Engine>>);

impl SharedEngine {
    pub fn new(engine: Engine) -> Self {
        Self(Arc::new(Mutex::new(engine)))
    }

    /// The engine, for a short while. Don't hold it across interface work, and never take
    /// it twice in one expression.
    pub fn lock(&self) -> MutexGuard<'_, Engine> {
        // A panic while rendering leaves nothing half-written that matters more than going on.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Turns every effect's event inputs (momentary triggers, such as Acuarela's Reset) back
/// off: they fire for one rendered frame.
pub fn clear_events(comp: &mut Composition) {
    for fx in comp
        .effects
        .iter_mut()
        .chain(comp.layers.iter_mut().flat_map(|l| l.effects.iter_mut()))
        .chain(comp.groups.iter_mut().flat_map(|g| g.effects.iter_mut()))
    {
        fx.clear_events();
    }
    for clip in comp.layers.iter_mut().flat_map(|l| l.clips.iter_mut().flatten()) {
        clip.effects.iter_mut().for_each(Effect::clear_events);
    }
}

/// Whether any effect has an event input on.
pub fn has_events(comp: &Composition) -> bool {
    comp.effects
        .iter()
        .chain(comp.layers.iter().flat_map(|l| l.effects.iter()))
        .chain(comp.groups.iter().flat_map(|g| g.effects.iter()))
        .chain(comp.layers.iter().flat_map(|l| l.clips.iter().flatten()).flat_map(|c| c.effects.iter()))
        .any(Effect::has_events)
}

/// What the interface thread wants on the output, as of one of its ticks.
pub struct Snapshot {
    pub comp: Composition,
    pub inputs: ModInputs,
    pub preview: Option<ClipId>,
    /// The output setup to map the mix through, and whether slices show the test card.
    pub mapping: Option<(OutputSetup, bool)>,
    /// Per screen: the outlines to draw over its window while the mapping window is open.
    pub overlays: Vec<Overlay>,
}

/// An output window's surface, created on the main thread.
pub struct WindowSurface {
    pub surface: wgpu::Surface<'static>,
    /// How to configure it: format, size in pixels and vsync.
    pub config: wgpu::SurfaceConfiguration,
}

enum Msg {
    Frame(u64, Box<Snapshot>),
    /// Output window `index` (the screen it shows) has a surface to present to.
    Window(usize, WindowSurface),
    Resized(usize, (u32, u32)),
    /// Whether the window is showing; a hidden window isn't presented to.
    Visible(usize, bool),
    Quit,
}

/// One frame of the show thread, for the performance report.
#[derive(Clone, Copy)]
pub struct ShowTick {
    pub at: Instant,
    /// Rendering and mapping, in milliseconds.
    pub work_ms: f32,
    /// How many output windows got the frame.
    pub presented: u32,
}

/// Keeps the two threads from using the GPU in a way wgpu forbids.
///
/// wgpu's `Surface::configure` waits for the GPU to finish and fails if another thread hands
/// it more work meanwhile. Slint configures its windows on the interface thread (when a window
/// opens or changes size), and draws them wrongly after a failure, so the interface thread
/// holds the show thread's GPU work back for those moments. The show thread guards its own
/// configuring with an error scope and tries again.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<GateState>, Condvar)>);

#[derive(Default)]
struct GateState {
    /// How many holds are open.
    held: u32,
    /// The show thread is inside a frame: it has taken its windows' frames, or is rendering
    /// or presenting.
    busy: bool,
}

/// The longest a hold waits for the show thread's frame under way, which can be as long as
/// the display takes to want its next frame.
const HOLD_PATIENCE: Duration = Duration::from_millis(500);
/// The longest the show thread waits for holds to end. Past it the show goes on: a hold that
/// never ends (a stuck interface) must not freeze the output.
const SHOW_PATIENCE: Duration = Duration::from_secs(1);

impl Gate {
    fn state(&self) -> MutexGuard<'_, GateState> {
        self.0.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Holds the show thread's GPU work back, once its frame under way is handed over, until
    /// the event loop's next turn starts (the window code calls [`Gate::release`] there).
    /// Slint opens and sizes its windows at the end of a turn, so call this just before
    /// showing one.
    pub fn hold(&self) {
        let mut state = self.state();
        state.held += 1;
        let until = Instant::now() + HOLD_PATIENCE;
        while state.busy {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = self.0.1.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Ends every hold.
    pub fn release(&self) {
        let mut state = self.state();
        if state.held > 0 {
            state.held = 0;
            drop(state);
            self.0.1.notify_all();
        }
    }

    /// The show thread's side: waits out the holds, then marks its GPU work as under way until
    /// the returned guard drops.
    fn enter(&self) -> Busy<'_> {
        let mut state = self.state();
        let until = Instant::now() + SHOW_PATIENCE;
        while state.held > 0 {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = self.0.1.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        state.busy = true;
        Busy(self)
    }
}

struct Busy<'a>(&'a Gate);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.state().busy = false;
        self.0.0.1.notify_all();
    }
}

#[derive(Default)]
struct Shared {
    gate: Gate,
    rendered: AtomicU64,
    ticks: Mutex<Option<Vec<ShowTick>>>,
}

/// The interface thread's end of the show thread.
pub struct Show {
    tx: Sender<Msg>,
    shared: Arc<Shared>,
    sent: u64,
}

impl Show {
    /// Starts the show thread. `clock` is the app's clock, so both threads tell the same time.
    pub fn start(engine: SharedEngine, clock: Instant) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        if let Err(e) = std::thread::Builder::new().name("show".into()).spawn(move || run(&engine, clock, &rx, &state))
        {
            eprintln!("openVJ: the show thread won't start: {e}");
        }
        Self { tx, shared, sent: 0 }
    }

    /// Sends what to show next. Returns its number, to compare with [`Show::rendered`].
    pub fn send(&mut self, snapshot: Snapshot) -> u64 {
        self.sent += 1;
        let _ = self.tx.send(Msg::Frame(self.sent, Box::new(snapshot)));
        self.sent
    }

    /// The number of the newest snapshot that has been rendered.
    pub fn rendered(&self) -> u64 {
        self.shared.rendered.load(Ordering::Acquire)
    }

    /// A way to hand window surfaces and sizes to the show thread from the window code.
    pub fn windows(&self) -> WindowSink {
        WindowSink(self.tx.clone())
    }

    /// The gate that holds the show thread's GPU work back while a Slint window is configured.
    pub fn gate(&self) -> Gate {
        self.shared.gate.clone()
    }

    /// Starts keeping a [`ShowTick`] per frame.
    pub fn record(&self) {
        *self.shared.ticks.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
    }

    /// Stops keeping them and returns what was kept.
    pub fn take_recording(&self) -> Vec<ShowTick> {
        self.shared.ticks.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default()
    }
}

impl Drop for Show {
    fn drop(&mut self) {
        // Not joined: the thread may be waiting for a display, and the app is quitting.
        let _ = self.tx.send(Msg::Quit);
    }
}

/// Hands window surfaces and sizes to the show thread.
#[derive(Clone)]
pub struct WindowSink(Sender<Msg>);

impl WindowSink {
    pub fn surface(&self, index: usize, surface: WindowSurface) {
        let _ = self.0.send(Msg::Window(index, surface));
    }

    pub fn resized(&self, index: usize, size: (u32, u32)) {
        let _ = self.0.send(Msg::Resized(index, size));
    }

    pub fn visible(&self, index: usize, visible: bool) {
        let _ = self.0.send(Msg::Visible(index, visible));
    }
}

struct Output {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    visible: bool,
    /// The size changed (or the surface was lost): configure before the next frame.
    stale: bool,
}

impl Output {
    /// Configures the window's surface. This can fail when the interface thread hands the GPU
    /// work at the same moment (Slint drawing its windows); the surface then stays stale and
    /// the next frame tries again.
    fn configure(&mut self, device: &wgpu::Device) {
        if self.config.width > 0 && self.config.height > 0 {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            self.surface.configure(device, &self.config);
            self.stale = pollster::block_on(scope.pop()).is_some();
        }
    }

    /// The window's next frame to draw into, if it can take one now.
    fn acquire(&mut self, device: &wgpu::Device) -> Option<wgpu::SurfaceTexture> {
        if !self.visible || self.config.width == 0 || self.config.height == 0 {
            return None;
        }
        if self.stale {
            self.configure(device);
            if self.stale {
                return None;
            }
        }
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => Some(t),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                // Usable now; configure again before the next one.
                self.stale = true;
                Some(t)
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.stale = true;
                None
            }
            // Hidden behind another window, or the display is busy: skip this frame.
            _ => None,
        }
    }
}

/// Picks what to render from the waiting snapshots: the newest, but never skipping one
/// whose effects have an event on, since an event must be rendered once.
fn next_snapshot(queue: &mut VecDeque<(u64, Box<Snapshot>)>) -> Option<(u64, Box<Snapshot>)> {
    while queue.len() > 1 && !queue.front().is_some_and(|(_, s)| has_events(&s.comp)) {
        queue.pop_front();
    }
    queue.pop_front()
}

fn run(engine: &SharedEngine, clock: Instant, rx: &Receiver<Msg>, shared: &Shared) {
    let (device, queue) = {
        let e = engine.lock();
        (e.device().clone(), e.queue().clone())
    };
    let mut presenter = Presenter::new(&device);
    let mut outputs: Vec<Option<Output>> = Vec::new();
    let mut waiting: VecDeque<(u64, Box<Snapshot>)> = VecDeque::new();
    let mut current: Option<(u64, Box<Snapshot>)> = None;
    let mut next_idle = Instant::now();
    loop {
        // Take everything that has arrived. While no window paces the loop, wait here.
        let paced = outputs.iter().flatten().any(|o| o.visible);
        let mut first = if paced {
            rx.try_recv().ok()
        } else {
            match rx.recv_timeout(next_idle.saturating_duration_since(Instant::now())) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        while let Some(msg) = first.take().or_else(|| rx.try_recv().ok()) {
            match msg {
                Msg::Frame(seq, snapshot) => {
                    waiting.push_back((seq, snapshot));
                    if waiting.len() > MAX_QUEUED {
                        waiting.pop_front();
                    }
                }
                Msg::Window(index, w) => {
                    if outputs.len() <= index {
                        outputs.resize_with(index + 1, || None);
                    }
                    outputs[index] = Some(Output { surface: w.surface, config: w.config, visible: true, stale: true });
                }
                Msg::Resized(index, size) => {
                    if let Some(Some(o)) = outputs.get_mut(index) {
                        (o.config.width, o.config.height) = size;
                        o.stale = true;
                    }
                }
                Msg::Visible(index, visible) => {
                    if let Some(Some(o)) = outputs.get_mut(index) {
                        o.visible = visible;
                    }
                }
                Msg::Quit => return,
            }
        }
        if !paced {
            let now = Instant::now();
            if now < next_idle {
                continue; // A message woke us early; the frame isn't due yet.
            }
            next_idle = (next_idle + IDLE_FRAME).max(now);
        }
        if let Some(next) = next_snapshot(&mut waiting) {
            current = Some(next);
        }
        let Some((seq, snapshot)) = current.as_mut() else { continue };

        // From taking the windows' frames to presenting them, the interface thread must not
        // configure a window of its own (see `Gate`).
        let _busy = shared.gate.enter();
        // Waiting for a window's next frame is what keeps the loop in step with its display.
        let frames: Vec<(usize, wgpu::SurfaceTexture)> =
            outputs.iter_mut().enumerate().filter_map(|(i, o)| Some((i, o.as_mut()?.acquire(&device)?))).collect();

        let began = Instant::now();
        {
            let mut e = engine.lock();
            e.render(&snapshot.comp, clock.elapsed().as_secs_f64(), &snapshot.inputs, snapshot.preview);
            if let Some((setup, test_card)) = &snapshot.mapping {
                e.map_output(setup, *test_card);
            }
            if !frames.is_empty() {
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("openvj present") });
                let none = Overlay::default();
                for (i, frame) in &frames {
                    let Some(Some(o)) = outputs.get(*i) else { continue };
                    let view = frame.texture.create_view(&Default::default());
                    let window =
                        PresentWindow { view: &view, format: o.config.format, size: (o.config.width, o.config.height) };
                    // A screen of the output setup, or the plain mix when nothing is mapped.
                    let mapped = snapshot.mapping.as_ref().and_then(|_| e.screen(*i));
                    let source = mapped.unwrap_or_else(|| e.output());
                    let overlay = snapshot.overlays.get(*i).unwrap_or(&none);
                    presenter.draw(&device, &mut encoder, source, &window, overlay);
                }
                queue.submit([encoder.finish()]);
            }
        }
        let work_ms = began.elapsed().as_secs_f32() * 1000.0;
        // An event has now been rendered once; showing this snapshot again must not repeat it.
        clear_events(&mut snapshot.comp);
        let presented = frames.len() as u32;
        for (_, frame) in frames {
            queue.present(frame);
        }
        shared.rendered.store(*seq, Ordering::Release);
        if let Some(ticks) = shared.ticks.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            ticks.push(ShowTick { at: Instant::now(), work_ms, presented });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(comp: Composition) -> Box<Snapshot> {
        Box::new(Snapshot { comp, inputs: ModInputs::default(), preview: None, mapping: None, overlays: Vec::new() })
    }

    #[test]
    fn a_hold_waits_for_the_frame_under_way_and_keeps_the_next_back() {
        let gate = Gate::default();
        let busy = gate.enter();
        let (tx, rx) = mpsc::channel();
        let other = gate.clone();
        let pausing = std::thread::spawn(move || {
            other.hold();
            tx.send(()).unwrap();
        });
        // The hold can't start while the frame is under way.
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
        drop(busy);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        pausing.join().unwrap();

        // The next frame waits until the hold is released.
        let (tx, rx) = mpsc::channel();
        let other = gate.clone();
        let frame = std::thread::spawn(move || {
            let _busy = other.enter();
            tx.send(()).unwrap();
        });
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
        gate.release();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        frame.join().unwrap();
    }

    #[test]
    fn the_newest_snapshot_wins() {
        let mut queue: VecDeque<_> = (1..=3).map(|i| (i, snapshot(Composition::demo()))).collect();
        assert_eq!(next_snapshot(&mut queue).map(|(seq, _)| seq), Some(3));
        assert!(queue.is_empty());
        assert!(next_snapshot(&mut queue).is_none());
    }
}
