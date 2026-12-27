//! Clip sound: decodes the sound tracks of playing video clips and sends them, in step
//! with the clips, to the audio output.
//!
//! A sound track is decoded whole into memory the first time its clip plays (or is
//! selected), on a worker thread, so reverse, bounce and jumps cost nothing later. Decoded
//! sounds stay cached within [`BUDGET_BYTES`], least recently heard dropped first.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use openvj_audio::AudioOutput;
use openvj_audio::mixer::{Pcm, Voice, pan_gains};
use openvj_core::{Sounding, db_gain};

/// Memory kept for decoded sounds (16-bit stereo at 48 kHz is about 11 MB a minute).
const BUDGET_BYTES: usize = 768 << 20;
/// Longest sound decoded from one file; the rest of a longer file stays silent.
const MAX_SECS: f64 = 30.0 * 60.0;
/// Sound tracks decoded at the same time.
const MAX_DECODES: usize = 2;
/// Preference keys: the switch is stored as "off" so that sound is on by default.
const PREF_OFF: &str = "clip_sound_off";
const PREF_DEVICE: &str = "audio_output";
const DEFAULT_DEVICE: &str = "System default";

enum Track {
    /// Waiting for, or being decoded by, a worker.
    Queued,
    Decoding,
    Ready(Arc<Pcm>),
    /// No sound track, or it couldn't be read.
    Silent,
}

struct Entry {
    track: Track,
    last_heard: f64,
}

type Decoded = (PathBuf, Result<Option<Pcm>, String>);

pub struct ClipSound {
    pub on: bool,
    output: Option<AudioOutput>,
    /// The output failed to open; not retried until the device or switch changes.
    failed: bool,
    pub devices: Vec<String>,
    pub device: usize,
    pub status: String,
    tracks: HashMap<PathBuf, Entry>,
    decoding: usize,
    done_tx: Sender<Decoded>,
    done_rx: Receiver<Decoded>,
    /// The settings shown in the UI changed.
    pub dirty: bool,
}

impl ClipSound {
    pub fn new() -> Self {
        let (done_tx, done_rx) = mpsc::channel();
        let saved = crate::prefs::text(PREF_DEVICE);
        let mut devices = vec![DEFAULT_DEVICE.to_owned()];
        if !saved.is_empty() {
            devices.push(saved);
        }
        let on = !crate::prefs::flag(PREF_OFF);
        let mut sound = Self {
            on,
            output: None,
            failed: false,
            device: devices.len() - 1,
            devices,
            status: if on { "Opens when a clip with sound plays.".into() } else { "Off".into() },
            tracks: HashMap::new(),
            decoding: 0,
            done_tx,
            done_rx,
            dirty: true,
        };
        sound.refresh_devices();
        sound
    }

    pub fn toggle(&mut self) {
        self.on = !self.on;
        crate::prefs::set_flag(PREF_OFF, !self.on);
        self.output = None;
        self.failed = false;
        self.status = if self.on { "Opens when a clip with sound plays.".into() } else { "Off".into() };
        self.dirty = true;
    }

    /// Lists the output devices again, keeping the chosen one if it's still there.
    pub fn refresh_devices(&mut self) {
        let current = self.devices.get(self.device).cloned();
        self.devices.truncate(1);
        self.devices.extend(openvj_audio::output_device_names());
        self.device = current.and_then(|c| self.devices.iter().position(|d| *d == c)).unwrap_or(0);
        self.dirty = true;
    }

    pub fn pick(&mut self, i: usize) {
        self.device = i.min(self.devices.len().saturating_sub(1));
        let name = if self.device == 0 { "" } else { self.devices[self.device].as_str() };
        crate::prefs::set_text(PREF_DEVICE, name);
        self.output = None;
        self.failed = false;
        if self.on {
            self.open();
        }
        self.dirty = true;
    }

    fn open(&mut self) {
        let name = (self.device > 0).then(|| self.devices[self.device].clone());
        match AudioOutput::open(name.as_deref()) {
            Ok(out) => {
                self.status = format!("{} · {} Hz", out.name(), out.sample_rate());
                self.output = Some(out);
            }
            Err(e) => {
                self.status = format!("⚠ {e:#}");
                eprintln!("openVJ: could not open audio output: {e:#}");
                self.failed = true;
            }
        }
        self.dirty = true;
    }

    /// Sends this frame's sounding clips to the output. `prefetch` is decoded ahead (the
    /// selected clip), so it sounds the moment it is launched. `master_db` is the
    /// composition's volume. `at` is the instant the clips were at the positions in
    /// `sounding`, which happened at `now` on the composition clock.
    pub fn update(&mut self, sounding: &[Sounding], prefetch: Option<&Path>, master_db: f32, now: f64, at: Instant) {
        while let Ok((path, result)) = self.done_rx.try_recv() {
            self.decoding = self.decoding.saturating_sub(1);
            let track = match result {
                Ok(Some(pcm)) => Track::Ready(Arc::new(pcm)),
                Ok(None) => Track::Silent,
                Err(e) => {
                    eprintln!("openVJ: no sound from {}: {e}", path.display());
                    Track::Silent
                }
            };
            if let Some(entry) = self.tracks.get_mut(&path) {
                entry.track = track;
            }
            self.dirty = true;
        }
        if !self.on {
            return;
        }
        for s in sounding {
            self.want(&s.path, now);
        }
        if let Some(p) = prefetch {
            self.want(p, now);
        }
        self.start_decodes();

        let mut voices = Vec::new();
        for s in sounding {
            let Some(Entry { track: Track::Ready(pcm), .. }) = self.tracks.get(&s.path) else { continue };
            voices.push(Voice {
                id: s.clip_id.0,
                pcm: pcm.clone(),
                secs: s.secs,
                at,
                rate: s.rate,
                gain: pan_gains(s.gain, s.pan),
                looping: s.looping,
            });
        }
        if self.output.is_none() && !voices.is_empty() && !self.failed {
            self.open();
        }
        if let Some(out) = &self.output {
            out.set_voices(voices, db_gain(master_db));
        }
        self.evict();
    }

    fn want(&mut self, path: &Path, now: f64) {
        let entry = self.tracks.entry(path.to_owned()).or_insert(Entry { track: Track::Queued, last_heard: now });
        entry.last_heard = now;
    }

    fn start_decodes(&mut self) {
        let rate = self.output.as_ref().map_or(48_000, AudioOutput::sample_rate);
        while self.decoding < MAX_DECODES {
            let Some((path, entry)) = self.tracks.iter_mut().find(|(_, e)| matches!(e.track, Track::Queued)) else {
                break;
            };
            entry.track = Track::Decoding;
            self.decoding += 1;
            let (path, tx) = (path.clone(), self.done_tx.clone());
            let spawned = thread::Builder::new().name("openvj-sound".into()).spawn(move || {
                let result = openvj_media::decode_audio(&path, rate, MAX_SECS)
                    .map(|pcm| pcm.map(|samples| Pcm::new(rate, samples)))
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send((path, result));
            });
            if spawned.is_err() {
                self.decoding -= 1;
                break;
            }
        }
    }

    /// Drops the least recently heard sounds while over budget.
    fn evict(&mut self) {
        let size = |e: &Entry| match &e.track {
            Track::Ready(p) => p.bytes(),
            _ => 0,
        };
        let mut total: usize = self.tracks.values().map(size).sum();
        while total > BUDGET_BYTES {
            let Some(oldest) = self
                .tracks
                .iter()
                .filter(|(_, e)| size(e) > 0)
                .min_by(|a, b| a.1.last_heard.total_cmp(&b.1.last_heard))
                .map(|(p, _)| p.clone())
            else {
                break;
            };
            if let Some(e) = self.tracks.remove(&oldest) {
                total -= size(&e);
            }
        }
    }
}
