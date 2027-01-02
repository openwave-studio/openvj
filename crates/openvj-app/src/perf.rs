//! Frame timing recorder: where each frame's time goes and how evenly frames reach the output.
//!
//! Click the fps readout in the status bar to start recording and again to stop; the report is
//! saved in `~/Documents/openVJ/Performance`. `OPENVJ_PERF=report.txt` records from start-up
//! for `OPENVJ_PERF_SECONDS` (20 by default), saves the report there and quits.
//!
//! The show thread renders and presents the output; its frames are reported on their own.
//! The interface thread's ticks are split into playing the composition (inputs), handing the
//! frame to the show thread, and keeping the interface up to date. Slint draws the main
//! window between ticks; [`DrawProbe`] times that. What is left of a tick is the event loop
//! itself: input handlers, waiting for the display, dialogs.

use std::cell::Cell;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::show::ShowTick;

/// A frame that arrives this late has missed at least one refresh of a 60 Hz display.
const LATE_MS: f32 = 25.0;
/// Show work under this leaves room in a 60 Hz frame, so a late frame was not the rendering's doing.
const SHOW_BUDGET_MS: f32 = 12.0;
/// A gap this long between show frames is a pause (no window to pace it), not a late frame.
const PAUSE_MS: f32 = 2000.0;
/// Recording stops by itself after this long (about 50 MB of samples at most).
const MAX_RECORDING: Duration = Duration::from_secs(30 * 60);

/// Times Slint drawing one window, from its rendering notifier.
#[derive(Default)]
pub struct DrawProbe {
    began: Cell<Option<Instant>>,
    spent: Cell<Duration>,
}

impl DrawProbe {
    pub fn attach(self: &Rc<Self>, window: &slint::Window) {
        let probe = self.clone();
        // Not every renderer has a notifier; the report then shows no drawing time.
        let _ = window.set_rendering_notifier(move |state, _| match state {
            slint::RenderingState::BeforeRendering => probe.began.set(Some(Instant::now())),
            slint::RenderingState::AfterRendering => {
                let now = Instant::now();
                if let Some(began) = probe.began.take() {
                    probe.spent.set(probe.spent.get() + (now - began));
                }
            }
            _ => {}
        });
    }

    fn take_spent(&self) -> f32 {
        ms(self.spent.take())
    }
}

fn ms(d: Duration) -> f32 {
    d.as_secs_f32() * 1000.0
}

/// One tick of the frame timer, in milliseconds.
#[derive(Clone, Copy, Default)]
struct Tick {
    /// Seconds since the recording started.
    at: f32,
    /// Inputs: tempo, video frames, cameras, MIDI, OSC, audio.
    update: f32,
    /// Handing the frame to the show thread, and Syphon.
    render: f32,
    /// Pushing state to the interface.
    sync: f32,
    /// Slint drawing the main window after this tick.
    draw_main: f32,
    /// Time until the next tick started.
    interval: f32,
}

impl Tick {
    fn busy(&self) -> f32 {
        self.update + self.render + self.sync + self.draw_main
    }

    /// Time the event loop spent on something else: input handlers, waiting for the display,
    /// a dialog, or simply idling until the timer fired.
    fn rest(&self) -> f32 {
        (self.interval - self.busy()).max(0.0)
    }
}

struct Recording {
    since: Instant,
    ticks: Vec<Tick>,
}

#[derive(Default)]
pub struct Perf {
    pub main: Rc<DrawProbe>,
    /// The graphics card, for the report.
    pub gpu: String,
    rec: Option<Recording>,
    marks: [Option<Instant>; 3],
    /// `OPENVJ_PERF`: where to save the start-up recording, and for how long it runs.
    auto: Option<(PathBuf, Duration)>,
}

/// Facts about the session that go in the report's header.
pub struct Context {
    pub size: (u32, u32),
    pub layers: usize,
    pub live_clips: usize,
    pub output_open: bool,
    pub layout: i32,
}

impl Perf {
    pub fn new() -> Self {
        let auto = std::env::var_os("OPENVJ_PERF").map(|path| {
            let secs = std::env::var("OPENVJ_PERF_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(20.0);
            (PathBuf::from(path), Duration::from_secs_f64(secs))
        });
        let mut perf = Self { auto, ..Self::default() };
        if perf.auto.is_some() {
            perf.start();
        }
        perf
    }

    pub fn is_recording(&self) -> bool {
        self.rec.is_some()
    }

    pub fn start(&mut self) {
        self.main.take_spent();
        self.rec = Some(Recording { since: Instant::now(), ticks: Vec::new() });
    }

    /// Stops recording and saves the report, with the show thread's frames over the same
    /// time. Returns where it went.
    pub fn stop(&mut self, ctx: &Context, show: &[ShowTick]) -> Option<anyhow::Result<PathBuf>> {
        let rec = self.rec.take()?;
        let text = report(&rec.ticks, show, &self.gpu, ctx);
        let path = match self.auto.take() {
            Some((path, _)) => path,
            None => match default_path() {
                Some(path) => path,
                None => return Some(Err(anyhow::anyhow!("no home folder"))),
            },
        };
        Some(save(&path, &text).map(|()| path))
    }

    /// True once the start-up recording (`OPENVJ_PERF`) has run its time, or any recording has
    /// run for half an hour: the caller then stops it.
    pub fn is_due(&self) -> bool {
        let Some(rec) = &self.rec else { return false };
        let limit = self.auto.as_ref().map_or(MAX_RECORDING, |(_, limit)| *limit);
        rec.since.elapsed() >= limit
    }

    /// True when this recording was started by `OPENVJ_PERF`, which quits the app when done.
    pub fn quits_when_done(&self) -> bool {
        self.auto.is_some()
    }

    /// The frame starts.
    pub fn begin(&mut self) {
        let now = Instant::now();
        // The windows were drawn since the last tick ended: that time belongs to it.
        let draw_main = self.main.take_spent();
        if let Some(rec) = &mut self.rec {
            if let Some(last) = rec.ticks.last_mut() {
                last.draw_main = draw_main;
                last.interval = (now - rec.since).as_secs_f32() * 1000.0 - last.at * 1000.0;
            }
            rec.ticks.push(Tick { at: (now - rec.since).as_secs_f32(), ..Tick::default() });
        }
        self.marks = [Some(now), None, None];
    }

    /// The inputs are up to date; rendering starts.
    pub fn updated(&mut self) {
        self.marks[1] = Some(Instant::now());
    }

    /// The picture is rendered; the interface work starts.
    pub fn rendered(&mut self) {
        self.marks[2] = Some(Instant::now());
    }

    /// The frame is done.
    pub fn end(&mut self) {
        let now = Instant::now();
        let (Some(rec), [Some(begin), Some(updated), Some(rendered)]) = (&mut self.rec, self.marks) else { return };
        if let Some(tick) = rec.ticks.last_mut() {
            tick.update = ms(updated - begin);
            tick.render = ms(rendered - updated);
            tick.sync = ms(now - rendered);
        }
    }
}

fn default_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Some(
        PathBuf::from(home)
            .join("Documents")
            .join("openVJ")
            .join("Performance")
            .join(format!("openvj-performance-{stamp}.txt")),
    )
}

fn save(path: &Path, text: &str) -> anyhow::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// The value below which `p` (0 to 1) of the sorted samples fall.
fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f32 * p).round() as usize]
}

fn sorted(values: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut v: Vec<f32> = values.collect();
    v.sort_by(f32::total_cmp);
    v
}

fn row(out: &mut String, name: &str, values: impl Iterator<Item = f32>) {
    let v = sorted(values);
    let mean = if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 };
    let _ = writeln!(
        out,
        "  {name:<28}{mean:>8.2}{:>8.2}{:>8.2}{:>8.2}{:>9.2}",
        percentile(&v, 0.5),
        percentile(&v, 0.95),
        percentile(&v, 0.99),
        v.last().copied().unwrap_or(0.0),
    );
}

fn pacing(out: &mut String, what: &str, intervals: &[f32]) {
    if intervals.is_empty() {
        return;
    }
    let total: f32 = intervals.iter().sum();
    let over = |limit: f32| intervals.iter().filter(|&&i| i > limit).count();
    let _ = writeln!(
        out,
        "{what}: {} frames, {:.1} per second on average",
        intervals.len(),
        intervals.len() as f32 * 1000.0 / total.max(1.0)
    );
    let _ = writeln!(
        out,
        "  late (over {LATE_MS:.0} ms): {} ({:.2}%)   over 50 ms: {}   over 100 ms: {}   over 250 ms: {}",
        over(LATE_MS),
        over(LATE_MS) as f32 * 100.0 / intervals.len() as f32,
        over(50.0),
        over(100.0),
        over(250.0),
    );
}

fn report(ticks: &[Tick], show: &[ShowTick], gpu: &str, ctx: &Context) -> String {
    // The last tick has no interval yet.
    let ticks = &ticks[..ticks.len().saturating_sub(1)];
    let mut out = String::new();
    let seconds = ticks.last().map_or(0.0, |t| t.at);
    let _ = writeln!(out, "openVJ {} performance report", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "{} {}, GPU: {gpu}", std::env::consts::OS, std::env::consts::ARCH);
    let _ = writeln!(
        out,
        "Recorded {seconds:.1} s. Composition {}x{}, {} layers, {} clips playing at the end, layout {}, output window {}.",
        ctx.size.0,
        ctx.size.1,
        ctx.layers,
        ctx.live_clips,
        ctx.layout,
        if ctx.output_open { "open" } else { "closed" },
    );
    let _ = writeln!(out);

    // The show thread: what the audience sees.
    let show_intervals: Vec<f32> =
        show.windows(2).map(|w| ms(w[1].at.saturating_duration_since(w[0].at))).filter(|&i| i < PAUSE_MS).collect();
    let presented = show.iter().filter(|t| t.presented > 0).count();
    let _ = writeln!(out, "SHOW THREAD (renders and presents the output)");
    pacing(&mut out, "Frames rendered", &show_intervals);
    let _ = writeln!(out, "  {presented} of {} frames went to an output window", show.len());
    let late: Vec<&[ShowTick]> =
        show.windows(2).filter(|w| ms(w[1].at.saturating_duration_since(w[0].at)) > LATE_MS).collect();
    let by_work = late.iter().filter(|w| w[1].work_ms > SHOW_BUDGET_MS).count();
    let _ = writeln!(
        out,
        "  late frames: {}, of which {} had over {SHOW_BUDGET_MS:.0} ms of rendering; the others waited for the \
         display or the engine",
        late.len(),
        by_work
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "Milliseconds per frame        average  median     95%     99%    worst");
    row(&mut out, "time between frames", show_intervals.iter().copied());
    row(&mut out, "rendering and mapping", show.iter().map(|t| t.work_ms));
    let _ = writeln!(out);

    let _ = writeln!(out, "INTERFACE THREAD");
    let intervals: Vec<f32> = ticks.iter().map(|t| t.interval).collect();
    pacing(&mut out, "Ticks", &intervals);
    let _ = writeln!(out);
    let _ = writeln!(out, "Milliseconds per tick         average  median     95%     99%    worst");
    row(&mut out, "time between ticks", ticks.iter().map(|t| t.interval));
    row(&mut out, "inputs and playback", ticks.iter().map(|t| t.update));
    row(&mut out, "handing over the frame", ticks.iter().map(|t| t.render));
    row(&mut out, "updating the interface", ticks.iter().map(|t| t.sync));
    row(&mut out, "drawing the main window", ticks.iter().map(|t| t.draw_main));
    row(&mut out, "event loop and waiting", ticks.iter().map(Tick::rest));
    let _ = writeln!(out);

    let mut worst: Vec<&Tick> = ticks.iter().collect();
    worst.sort_by(|a, b| b.interval.total_cmp(&a.interval));
    let _ = writeln!(out, "The 15 longest interface ticks (ms), with the show frames rendered during each");
    let _ = writeln!(out, "      at s    total   inputs handover  ui sync  ui draw     rest   show frames");
    let start = show.first().map(|t| t.at);
    for t in worst.iter().take(15) {
        // Show frames can only be placed on the interface's timeline roughly: both clocks
        // started within a frame of each other.
        let during = start.map_or(0, |start| {
            let from = t.at;
            let to = t.at + t.interval / 1000.0;
            show.iter()
                .filter(|s| {
                    let at = s.at.saturating_duration_since(start).as_secs_f32();
                    at >= from && at < to
                })
                .count()
        });
        let _ = writeln!(
            out,
            "  {:>8.2} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>13}",
            t.at,
            t.interval,
            t.update,
            t.render,
            t.sync,
            t.draw_main,
            t.rest(),
            during
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(at: f32, interval: f32, render: f32, sync: f32) -> Tick {
        Tick { at, interval, render, sync, ..Tick::default() }
    }

    #[test]
    fn percentiles_pick_from_sorted_samples() {
        let v = sorted((1..=100).map(|i| i as f32));
        assert_eq!(percentile(&v, 0.5), 51.0);
        assert_eq!(percentile(&v, 1.0), 100.0);
        assert_eq!(percentile(&[], 0.5), 0.0);
    }

    #[test]
    fn report_shows_the_show_thread_keeping_pace_through_an_interface_stall() {
        let mut ticks: Vec<Tick> = (0..100).map(|i| tick(i as f32 * 0.016, 16.0, 0.1, 2.0)).collect();
        ticks[10] = tick(0.16, 80.0, 0.1, 70.0); // The interface stalled.
        ticks.push(Tick::default()); // The open tick, which the report drops.
        let start = Instant::now();
        let mut show: Vec<ShowTick> = (0..100u64)
            .map(|i| ShowTick { at: start + Duration::from_millis(i * 16), work_ms: 1.0, presented: 1 })
            .collect();
        show[50].at += Duration::from_millis(30); // One late show frame, with heavy rendering.
        show[50].work_ms = 40.0;
        let ctx = Context { size: (1920, 1080), layers: 3, live_clips: 2, output_open: true, layout: 0 };
        let text = report(&ticks, &show, "Test GPU", &ctx);
        assert!(text.contains("Frames rendered: 99 frames"), "{text}");
        assert!(text.contains("100 of 100 frames went to an output window"), "{text}");
        assert!(text.contains("late frames: 1, of which 1 had over 12 ms"), "{text}");
        assert!(text.contains("Ticks: 100 frames"), "{text}");
        // The 80 ms interface stall had five show frames rendered during it.
        let stall = text.lines().find(|l| l.contains("    80.0 ")).unwrap_or_else(|| panic!("{text}"));
        assert!(stall.trim_end().ends_with('5'), "{stall}");
    }

    #[test]
    fn rest_is_what_the_measured_work_leaves() {
        let t = Tick { interval: 16.0, update: 1.0, render: 2.0, sync: 3.0, draw_main: 4.0, at: 0.0 };
        assert_eq!(t.rest(), 6.0);
        assert_eq!(Tick { interval: 5.0, ..t }.rest(), 0.0);
    }
}
