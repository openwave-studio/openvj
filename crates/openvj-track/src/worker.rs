//! The tracker's own thread: pictures go in through a one-frame mailbox per source, head
//! fits come out, and the caller never waits for a model.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use openvj_core::xray::{HeadFit, HeadTracker};

use crate::{FaceFinder, FaceModels, Picture};

/// A head that hasn't been seen for this long is gone (X-Ray Mirror's 250 ms).
const HOLD: Duration = Duration::from_millis(250);

struct Job {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

#[derive(Default)]
struct State {
    /// The newest picture of each source that hasn't been looked at yet.
    waiting: HashMap<u64, Job>,
    /// The source being looked at now.
    busy: Option<u64>,
    /// The last head seen in each source, and when.
    heads: HashMap<u64, (HeadFit, Instant)>,
    /// Sources to forget.
    dropped: Vec<u64>,
    error: Option<String>,
    quit: bool,
    /// How long the last picture took, for the status line.
    last_took: Option<Duration>,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Face tracking on its own thread. Sources are named by a number of the caller's
/// choosing (a clip id).
pub struct Tracker {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Tracker {
    /// Starts the thread, which loads the bundled models first. A failure shows up in
    /// [`Tracker::error`].
    pub fn start() -> Self {
        Self::start_with(FaceModels::bundled)
    }

    pub fn start_with(load: impl FnOnce() -> anyhow::Result<FaceModels> + Send + 'static) -> Self {
        let shared = Arc::new(Shared { state: Mutex::default(), wake: Condvar::new() });
        let theirs = shared.clone();
        let thread = std::thread::Builder::new()
            .name("openvj face tracker".into())
            .spawn(move || run(&theirs, load))
            .expect("start the face tracker thread");
        Self { shared, thread: Some(thread) }
    }

    /// Whether a picture of this source would be looked at rather than replace one that
    /// is still waiting. Callers use it to skip copying frames the tracker can't keep up with.
    pub fn wants(&self, source: u64) -> bool {
        let s = self.shared.lock();
        s.error.is_none() && !s.waiting.contains_key(&source) && s.busy != Some(source)
    }

    /// Hands over a picture (tightly packed RGBA8). It replaces a waiting one of the same source.
    pub fn submit(&self, source: u64, rgba: &[u8], width: u32, height: u32) {
        if rgba.len() < width as usize * height as usize * 4 || width == 0 || height == 0 {
            return;
        }
        let mut s = self.shared.lock();
        if s.error.is_some() {
            return;
        }
        s.waiting.insert(source, Job { rgba: rgba.to_vec(), width, height });
        drop(s);
        self.shared.wake.notify_one();
    }

    /// The head last seen in this source, if it was seen a moment ago.
    pub fn head(&self, source: u64) -> Option<HeadFit> {
        let s = self.shared.lock();
        s.heads.get(&source).filter(|(_, at)| at.elapsed() <= HOLD).map(|(fit, _)| *fit)
    }

    /// Forgets every source `keep` turns down.
    pub fn retain(&self, keep: impl Fn(u64) -> bool) {
        let mut s = self.shared.lock();
        let gone: Vec<u64> = s.heads.keys().chain(s.waiting.keys()).copied().filter(|k| !keep(*k)).collect();
        for key in gone {
            s.heads.remove(&key);
            s.waiting.remove(&key);
            s.dropped.push(key);
        }
    }

    /// Why tracking can't run (the models didn't load), if so.
    pub fn error(&self) -> Option<String> {
        self.shared.lock().error.clone()
    }

    /// How long the last picture took to track.
    pub fn last_took(&self) -> Option<Duration> {
        self.shared.lock().last_took
    }
}

impl Drop for Tracker {
    fn drop(&mut self) {
        self.shared.lock().quit = true;
        self.shared.wake.notify_one();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(shared: &Shared, load: impl FnOnce() -> anyhow::Result<FaceModels>) {
    let models = match load() {
        Ok(m) => m,
        Err(e) => {
            let mut s = shared.lock();
            s.error = Some(format!("{e:#}"));
            s.waiting.clear();
            return;
        }
    };
    let mut sources: HashMap<u64, (FaceFinder, HeadTracker)> = HashMap::new();
    loop {
        let (key, job) = {
            let mut s = shared.lock();
            loop {
                for key in std::mem::take(&mut s.dropped) {
                    sources.remove(&key);
                }
                if s.quit {
                    return;
                }
                if let Some(key) = s.waiting.keys().next().copied() {
                    s.busy = Some(key);
                    break (key, s.waiting.remove(&key).expect("key just seen"));
                }
                s = shared.wake.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        };
        let started = Instant::now();
        let (finder, head) =
            sources.entry(key).or_insert_with(|| (FaceFinder::new(models.clone()), HeadTracker::default()));
        let picture = Picture { rgba: &job.rgba, width: job.width, height: job.height };
        let fit = match finder.find(picture) {
            Ok(Some(landmarks)) => head.update(&landmarks, job.width, job.height),
            Ok(None) => None,
            Err(e) => {
                eprintln!("openVJ: face tracking failed: {e:#}");
                None
            }
        };
        let mut s = shared.lock();
        s.busy = None;
        s.last_took = Some(started.elapsed());
        match fit {
            Some(fit) => {
                s.heads.insert(key, (fit, Instant::now()));
            }
            // Keep the last fit for a moment (see `HOLD`), but start fresh once it is gone.
            None => {
                if s.heads.get(&key).is_none_or(|(_, at)| at.elapsed() > HOLD) {
                    head.lose();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_picture_gives_no_head_and_the_mailbox_empties() {
        let tracker = Tracker::start();
        assert!(tracker.wants(7));
        let rgba = vec![30u8; 160 * 120 * 4];
        tracker.submit(7, &rgba, 160, 120);
        let deadline = Instant::now() + Duration::from_secs(60);
        while !tracker.wants(7) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(tracker.wants(7), "the picture was looked at");
        assert_eq!(tracker.error(), None);
        assert!(tracker.head(7).is_none());
        assert!(tracker.last_took().is_some());
        // A picture with the wrong size is turned away.
        tracker.submit(8, &rgba, 4000, 4000);
        assert!(tracker.wants(8));
    }

    #[test]
    fn models_that_fail_to_load_are_reported() {
        let tracker = Tracker::start_with(|| anyhow::bail!("no models here"));
        let deadline = Instant::now() + Duration::from_secs(10);
        while tracker.error().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(tracker.error().as_deref(), Some("no models here"));
        assert!(!tracker.wants(1));
    }
}
