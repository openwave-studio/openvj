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
use std::sync::{Arc, Mutex, MutexGuard};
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

#[derive(Default)]
struct Shared {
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
    fn configure(&mut self, device: &wgpu::Device) {
        if self.config.width > 0 && self.config.height > 0 {
            self.surface.configure(device, &self.config);
            self.stale = false;
        }
    }

    /// The window's next frame to draw into, if it can take one now.
    fn acquire(&mut self, device: &wgpu::Device) -> Option<wgpu::SurfaceTexture> {
        if !self.visible || self.config.width == 0 || self.config.height == 0 {
            return None;
        }
        if self.stale {
            self.configure(device);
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
    fn the_newest_snapshot_wins() {
        let mut queue: VecDeque<_> = (1..=3).map(|i| (i, snapshot(Composition::demo()))).collect();
        assert_eq!(next_snapshot(&mut queue).map(|(seq, _)| seq), Some(3));
        assert!(queue.is_empty());
        assert!(next_snapshot(&mut queue).is_none());
    }
}
