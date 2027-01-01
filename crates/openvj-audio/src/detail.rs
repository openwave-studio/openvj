//! Audio detail: narrow bands, kick, onset, spectral shape, build-up and drop, pitch classes
//! and key.
//!
//! [`DetailAnalyzer`] consumes samples as they arrive and analyses them once per *hop*
//! (every 512 samples: about 94 times a second at 48 kHz, whatever the frame rate), so a
//! kick reads the same at 30 and at 120 fps and a slow frame misses none. Each hop takes a 4096-point FFT (bands, shape,
//! pitch) and a 1024-point one (onset and noisiness, which need the timing).
//!
//! The band edges, the brightness scale, the level-independent flux, the key detector and
//! the kick model ([`crate::kick`]) come from [fosfora](https://github.com/kevinraymond/fosfora)
//! (MIT or Apache-2.0, © Kevin Raymond), whose shaders read these values, and so do the
//! zero-crossing rate, the loudness meter ([`crate::loudness`]) and the build-up and drop
//! detector ([`crate::structure`]). The pitch-class and onset code is openVJ's own and
//! simpler than fosfora's.

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::kick::KickDetector;
use crate::loudness::{LoudnessMeter, SILENCE_LUFS};
use crate::structure::{StructureInput, StructureTracker};
use crate::{FLOOR_DB, PEAK_DECAY_DB, RANGE_DB, SPREAD_DB};

pub const FINE_BAND_COUNT: usize = 7;
pub const FINE_BAND_NAMES: [&str; FINE_BAND_COUNT] =
    ["Sub bass", "Bass", "Low mid", "Mid", "Upper mid", "Presence", "Brilliance"];
/// Edges of the narrow bands in Hz (fosfora's).
const FINE_EDGES: [f32; FINE_BAND_COUNT + 1] = [20.0, 60.0, 250.0, 500.0, 2000.0, 4000.0, 6000.0, 20000.0];
pub const PITCH_CLASSES: usize = 12;
pub const PITCH_NAMES: [&str; PITCH_CLASSES] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];

const FFT_SIZE: usize = 4096;
/// The short window that onsets are timed on (21 ms at 48 kHz).
const SHORT_FFT: usize = 1024;
/// Samples per hop, as in fosfora, whose kick model looks at three hops in a row.
const HOP: usize = 512;
/// More backlog than this (seconds) is skipped, e.g. after the app was stalled.
const MAX_BACKLOG: f32 = 0.5;
/// Below this RMS (−80 dB) the input counts as silent.
const SILENCE_RMS: f32 = 1e-4;
/// Magnitudes are floored this far below the recent spectrum peak before taking logs, so
/// bins in the noise floor don't read as change.
const FLUX_RANGE_DB: f32 = 50.0;

/// Brightness maps the power-weighted mean of log2(frequency) over this range onto 0..1.
const BRIGHT_LO_HZ: f32 = 40.0;
const BRIGHT_HI_HZ: f32 = 18000.0;
/// This spread around the centroid, in octaves, reads as a bandwidth of 1.
const BANDWIDTH_OCTAVES: f32 = 4.0;
/// Rolloff is the frequency below which this share of the power lies.
const ROLLOFF_SHARE: f32 = 0.85;
/// Smoothing of the shape values, in seconds.
const SHAPE_SMOOTH: f32 = 0.06;

/// Log-spaced bands that onset and noisiness are measured over.
const ONSET_BANDS: usize = 48;
const ONSET_LO_HZ: f32 = 30.0;
const ONSET_HI_HZ: f32 = 16000.0;
/// Onset's running average, in seconds, and how far above it a hop must rise.
const ONSET_AVERAGE: f32 = 1.0;
const ONSET_OVER_AVERAGE: f32 = 2.0;
const ONSET_THRESHOLD: f32 = 0.02;
/// The rise (mean nepers per band) that reads as a full onset.
const ONSET_RANGE: f32 = 0.25;
/// How fast onset and kick fall back, in seconds.
const EVENT_DECAY: f32 = 0.1;

/// How fast the kick falls back, in seconds (fosfora's release).
const KICK_DECAY: f32 = 0.06;
/// The kick model measures change above a fixed floor (−54 dB), so its answer depends on
/// the input level, and on a quiet input it goes deaf (30 dB down, it found 1 kick hop of
/// 880 in a test recording). openVJ doesn't know the input's gain, so the model is shown
/// every input as if its loudest recent partial sat at this level, and turning the input up
/// or down changes nothing.
const KICK_REFERENCE_DB: f32 = -14.0;
/// How fast that loudest partial is forgotten, in dB per second.
const KICK_PEAK_DECAY_DB: f32 = 0.25;

/// The zero-crossing rate is counted over this many of the newest samples (fosfora's).
const ZCR_SAMPLES: usize = 2048;
/// How fast the zero-crossing rate rises and falls, in seconds (fosfora's).
const ZCR_ATTACK: f32 = 0.02;
const ZCR_RELEASE: f32 = 0.10;
/// The same for build-up.
const BUILDUP_ATTACK: f32 = 0.08;
const BUILDUP_RELEASE: f32 = 0.25;
/// How fast a drop's impact falls back, in seconds.
const IMPACT_DECAY: f32 = 0.4;

/// The build-up and drop detector reads absolute levels, and was tuned on music played at
/// full digital level. openVJ doesn't know the input's gain, so loudness and sub bass are
/// shifted until the loudest passage of the last [`LOUD_WINDOW`] seconds (by short-term
/// loudness) sits at this level, which is about where the loud parts of a mastered track do.
const LOUD_REFERENCE_LUFS: f32 = -10.0;
/// Long enough to hold the level through a breakdown, so a drop isn't turned down as it lands.
const LOUD_WINDOW: usize = 60;
/// Nothing quieter than this is brought up to the reference: it is noise, not music.
const LOUD_FLOOR_LUFS: f32 = -50.0;
/// Loudness maps onto 0..1 from here to 0 LUFS, and the sub bass from here to 0 dB (fosfora's).
const LOUD_RANGE: f32 = 60.0;
/// Momentary loudness this far above short-term reads as a full loudness rise (fosfora's).
const TREND_RANGE_LU: f32 = 8.0;
/// fosfora's sub bass level was calibrated with magnitudes reading 6 dB lower than they do now.
const SUBBASS_COMPENSATION_DB: f32 = -6.02;
/// Below this shifted loudness there is no music to find onsets in (fosfora's gate).
const STRUCTURE_GATE_LUFS: f32 = -55.0;
/// Onset strength is judged against the strongest of this many seconds, and held this long.
const ONSET_STRENGTH_WINDOW: f32 = 4.0;
const ONSET_STRENGTH_HOLD: f32 = 0.2;

/// Pitch classes are read from spectral peaks in this range.
const CHROMA_LO_HZ: f32 = 65.0;
const CHROMA_HI_HZ: f32 = 4000.0;
/// Above this, peaks count less (they are mostly overtones and cymbals).
const CHROMA_TAPER_HZ: f32 = 2000.0;
/// Peaks this far below the strongest one are ignored.
const CHROMA_RANGE_DB: f32 = 40.0;
const CHROMA_RELEASE: f32 = 0.15;
/// Averaging time for the strongest note, in seconds.
const NOTE_SMOOTH: f32 = 0.25;
const MIDDLE_C_HZ: f32 = 261.625_58;

/// A musical key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// Pitch class of the tonic, 0 = C.
    pub tonic: u8,
    pub minor: bool,
}

/// One hop of detail. Bands, kick, onset and flux are scaled by the analyser's gain
/// (the composition's Reactivity); the rest describes the sound and is not.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Detail {
    /// Narrow band levels, 0..1, auto-gained like the four wide bands.
    pub bands: [f32; FINE_BAND_COUNT],
    /// 0..1 spike on kick drums.
    pub kick: f32,
    /// 0..1 spike when anything new starts, whatever its level.
    pub onset: f32,
    /// How fast the spectrum is changing, 0..1 (onset before thresholding).
    pub flux: f32,
    /// Spectral centroid on a log scale from 40 Hz to 18 kHz, 0..1.
    pub brightness: f32,
    /// Spectral flatness, 0 (a tone) to 1 (noise).
    pub noisiness: f32,
    /// Frequency below which 85% of the power lies, on the brightness scale.
    pub rolloff: f32,
    /// Spread around the centroid, 0..1 (1 is four octaves).
    pub bandwidth: f32,
    /// Zero-crossing rate: the frequency of the tone that would cross zero as often, on the
    /// brightness scale. Low for bass and pure tones, high for hiss. Holds through silence.
    pub zcr: f32,
    /// 0..1, rising over the seconds of a riser: louder, brighter, busier, the sub bass gone.
    pub buildup: f32,
    /// 1 on the hop a drop lands (a build-up, then loudness and sub bass back), else 0.
    pub drop: f32,
    /// 1 when a drop lands, falling back over about a second.
    pub impact: f32,
    /// Strength of each pitch class from C, 0..1, the strongest near 1.
    pub chroma: [f32; PITCH_CLASSES],
    /// The strongest pitch class lately, 0 = C. Holds through silence.
    pub note: u8,
    /// The detected key, once there is one. Holds through silence.
    pub key: Option<Key>,
    /// 0..1: how well the music fits that key.
    pub key_confidence: f32,
}

pub struct DetailAnalyzer {
    sample_rate: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Turns an FFT bin into an amplitude: a full-scale sine reads 1.
    scale: f32,
    /// The last `FFT_SIZE` samples, oldest first.
    history: Vec<f32>,
    /// Samples since the last hop.
    pending: usize,
    buffer: Vec<Complex32>,
    scratch: Vec<Complex32>,
    mag: Vec<f32>,
    mag_prev: Vec<f32>,
    short_fft: Arc<dyn Fft<f32>>,
    short_window: Vec<f32>,
    short_scale: f32,
    short_buffer: Vec<Complex32>,
    short_mag: Vec<f32>,
    short_mag_prev: Vec<f32>,
    short_peak_db: f32,
    log2_hz: Vec<f32>,
    fine_bins: [(usize, usize); FINE_BAND_COUNT],
    fine_peaks_db: [f32; FINE_BAND_COUNT],
    onset_bins: Vec<(usize, usize)>,
    onset_prev: Vec<f32>,
    onset_average: f32,
    kick: KickDetector,
    peak_db: f32,
    /// This hop's unsmoothed centroid and onset rise, for the structure tracker.
    centroid_now: f32,
    onset_now: f32,
    /// The onset rises of the last few seconds, and the held strength.
    onset_recent: std::collections::VecDeque<f32>,
    onset_strength: f32,
    loudness: LoudnessMeter,
    /// The loudest short-term loudness of each of the last seconds, newest last; the last
    /// entry is still being filled.
    loud_seconds: std::collections::VecDeque<f32>,
    loud_second_hops: usize,
    sub_bass_bins: (usize, usize),
    structure: StructureTracker,
    hops: u64,
    chroma_bins: (usize, usize),
    note_energy: [f32; PITCH_CLASSES],
    key: KeyDetector,
    detail: Detail,
    /// The highest kick, onset, flux and drop since [`Self::frame`] was last called.
    held: [f32; 4],
    /// Multiplier on bands, kick and onset (the composition's Reactivity).
    pub gain: f32,
    /// Release time of the bands in seconds.
    pub release: f32,
}

impl DetailAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(1) as f32;
        let mut planner = FftPlanner::new();
        let (fft, short_fft) = (planner.plan_fft_forward(FFT_SIZE), planner.plan_fft_forward(SHORT_FFT));
        let hann = |n: usize| -> Vec<f32> {
            (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1) as f32).cos()).collect()
        };
        let (window, short_window) = (hann(FFT_SIZE), hann(SHORT_FFT));
        let scale = 2.0 / window.iter().sum::<f32>();
        let bins = FFT_SIZE / 2 + 1;
        let hz_per_bin = sample_rate / FFT_SIZE as f32;
        // Inclusive bin range of a band in an FFT of `size`, never empty and never the DC bin.
        let range_in = |size: usize, lo: f32, hi: f32| {
            let (hz_per_bin, last) = (sample_rate / size as f32, size / 2);
            let lo = ((lo / hz_per_bin).ceil() as usize).clamp(1, last);
            let hi = ((hi / hz_per_bin).floor() as usize).clamp(lo, last);
            (lo, hi)
        };
        let range = |lo: f32, hi: f32| range_in(FFT_SIZE, lo, hi);
        let ratio = ONSET_HI_HZ / ONSET_LO_HZ;
        let edge = |i: usize| ONSET_LO_HZ * ratio.powf(i as f32 / ONSET_BANDS as f32);
        let mut onset_bins: Vec<(usize, usize)> =
            (0..ONSET_BANDS).map(|i| range_in(SHORT_FFT, edge(i), edge(i + 1))).collect();
        // Low bands are narrower than a bin; merge those that share one.
        onset_bins.dedup();
        let scratch =
            vec![Complex32::default(); fft.get_inplace_scratch_len().max(short_fft.get_inplace_scratch_len())];
        Self {
            sample_rate,
            fft,
            window,
            scale,
            history: vec![0.0; FFT_SIZE],
            pending: 0,
            buffer: vec![Complex32::default(); FFT_SIZE],
            scratch,
            mag: vec![0.0; bins],
            mag_prev: vec![0.0; bins],
            short_fft,
            short_scale: 2.0 / short_window.iter().sum::<f32>(),
            short_window,
            short_buffer: vec![Complex32::default(); SHORT_FFT],
            short_mag: vec![0.0; SHORT_FFT / 2 + 1],
            short_mag_prev: vec![0.0; SHORT_FFT / 2 + 1],
            short_peak_db: FLOOR_DB,
            log2_hz: (0..bins).map(|i| (i.max(1) as f32 * hz_per_bin).log2()).collect(),
            fine_bins: std::array::from_fn(|b| range(FINE_EDGES[b], FINE_EDGES[b + 1])),
            fine_peaks_db: [FLOOR_DB; FINE_BAND_COUNT],
            onset_prev: vec![0.0; onset_bins.len()],
            onset_bins,
            onset_average: 0.0,
            kick: KickDetector::new(sample_rate, FFT_SIZE, SHORT_FFT),
            peak_db: FLOOR_DB,
            centroid_now: 0.0,
            onset_now: 0.0,
            onset_recent: std::collections::VecDeque::new(),
            onset_strength: 0.0,
            loudness: LoudnessMeter::new(sample_rate),
            loud_seconds: std::collections::VecDeque::with_capacity(LOUD_WINDOW + 1),
            loud_second_hops: 0,
            // fosfora's band edges round to the nearest bin, and the upper one is left out.
            sub_bass_bins: {
                let lo = ((FINE_EDGES[0] / hz_per_bin).round() as usize).min(bins - 1);
                (lo, ((FINE_EDGES[1] / hz_per_bin).round() as usize).clamp(lo + 1, bins))
            },
            structure: StructureTracker::new(),
            hops: 0,
            chroma_bins: range(CHROMA_LO_HZ, CHROMA_HI_HZ),
            note_energy: [0.0; PITCH_CLASSES],
            key: KeyDetector::new(),
            detail: Detail::default(),
            held: [0.0; 4],
            gain: 1.0,
            release: crate::DEFAULT_RELEASE,
        }
    }

    /// The latest hop's values.
    pub fn detail(&self) -> Detail {
        self.detail
    }

    /// The values for a video frame: the latest hop's, with kick, onset and flux at the
    /// highest they reached since the last call, so a spike that rose and fell between two
    /// frames is still seen. A drop lasts one hop, so it reads 1 on exactly one frame.
    pub fn frame(&mut self) -> Detail {
        let [kick, onset, flux, drop] = std::mem::take(&mut self.held);
        let d = self.detail;
        Detail { kick: kick.max(d.kick), onset: onset.max(d.onset), flux: flux.max(d.flux), drop, ..d }
    }

    /// Appends mono samples (−1..1) and analyses every full hop among them.
    pub fn push(&mut self, mut samples: &[f32]) {
        let max = ((self.sample_rate * MAX_BACKLOG) as usize).max(FFT_SIZE);
        if samples.len() > max {
            samples = &samples[samples.len() - max..];
        }
        while !samples.is_empty() {
            let take = (HOP - self.pending).min(samples.len());
            self.history.drain(..take);
            self.history.extend_from_slice(&samples[..take]);
            self.pending += take;
            samples = &samples[take..];
            if self.pending == HOP {
                self.pending = 0;
                self.analyze_hop();
            }
        }
    }

    pub fn reset(&mut self) {
        let (gain, release) = (self.gain, self.release);
        *self = Self::new(self.sample_rate as u32);
        (self.gain, self.release) = (gain, release);
    }

    fn analyze_hop(&mut self) {
        let dt = HOP as f32 / self.sample_rate;
        std::mem::swap(&mut self.mag, &mut self.mag_prev);
        std::mem::swap(&mut self.short_mag, &mut self.short_mag_prev);
        for (b, (s, w)) in self.buffer.iter_mut().zip(self.history.iter().zip(&self.window)) {
            *b = Complex32::new(s * w, 0.0);
        }
        self.fft.process_with_scratch(&mut self.buffer, &mut self.scratch);
        for (m, c) in self.mag.iter_mut().zip(&self.buffer) {
            *m = c.norm() * self.scale;
        }
        let newest = &self.history[FFT_SIZE - SHORT_FFT..];
        for (b, (s, w)) in self.short_buffer.iter_mut().zip(newest.iter().zip(&self.short_window)) {
            *b = Complex32::new(s * w, 0.0);
        }
        self.short_fft.process_with_scratch(&mut self.short_buffer, &mut self.scratch);
        for (m, c) in self.short_mag.iter_mut().zip(&self.short_buffer) {
            *m = c.norm() * self.short_scale;
        }
        let recent = &self.history[FFT_SIZE / 2..];
        let rms = (recent.iter().map(|s| s * s).sum::<f32>() / recent.len() as f32).sqrt();
        let silent = rms < SILENCE_RMS;

        self.bands(dt);
        let band_power = self.onset(silent, dt);
        self.kick(silent, dt);
        self.shape(&band_power, silent, dt);
        self.chroma(silent, dt);
        self.zcr(silent, dt);
        self.structure(silent, dt);
        let d = &self.detail;
        self.held =
            [self.held[0].max(d.kick), self.held[1].max(d.onset), self.held[2].max(d.flux), self.held[3].max(d.drop)];
    }

    /// Zero-crossing rate of the newest samples.
    fn zcr(&mut self, silent: bool, dt: f32) {
        // Not while the input is going quiet either: the silence would count as no crossings.
        let newest = &self.history[FFT_SIZE - HOP..];
        if silent || newest.iter().map(|s| s * s).sum::<f32>() < SILENCE_RMS * SILENCE_RMS * HOP as f32 {
            return;
        }
        let newest = &self.history[FFT_SIZE - ZCR_SAMPLES..];
        let crossings = newest.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count();
        let rate = crossings as f32 / (ZCR_SAMPLES - 1) as f32;
        // A sine crosses zero twice a cycle.
        let target = log_scale_or_zero(rate * self.sample_rate * 0.5);
        let zcr = &mut self.detail.zcr;
        let tau = if target > *zcr { ZCR_ATTACK } else { ZCR_RELEASE };
        *zcr += (target - *zcr) * (1.0 - (-dt / tau).exp());
    }

    /// Build-up and drop: see [`crate::structure`].
    fn structure(&mut self, silent: bool, dt: f32) {
        let loudness = self.loudness.process(&self.history[FFT_SIZE - HOP..]);
        // The level to shift by: the loudest second of the last minute.
        let hops_per_second = (self.sample_rate / HOP as f32).round().max(1.0) as usize;
        if self.loud_second_hops == 0 {
            if self.loud_seconds.len() == LOUD_WINDOW {
                self.loud_seconds.pop_front();
            }
            self.loud_seconds.push_back(SILENCE_LUFS);
        }
        self.loud_second_hops = (self.loud_second_hops + 1) % hops_per_second;
        if let Some(now) = self.loud_seconds.back_mut() {
            *now = now.max(loudness.short_term);
        }
        let loudest = self.loud_seconds.iter().copied().fold(LOUD_FLOOR_LUFS, f32::max);
        let shift = LOUD_REFERENCE_LUFS - loudest;
        let momentary = loudness.momentary + shift;
        let gated = silent || momentary < STRUCTURE_GATE_LUFS;

        let (lo, hi) = self.sub_bass_bins;
        let sub_bass = (self.mag[lo..hi].iter().map(|m| m * m).sum::<f32>() / (hi - lo) as f32).sqrt();
        let sub_bass = if sub_bass < 1e-10 {
            0.0
        } else {
            ((db(sub_bass) + shift + SUBBASS_COMPENSATION_DB + LOUD_RANGE) / LOUD_RANGE).clamp(0.0, 1.0)
        };

        // Onset strength: this hop's rise against the strongest lately, held a moment.
        let window = (ONSET_STRENGTH_WINDOW * self.sample_rate / HOP as f32) as usize;
        if self.onset_recent.len() >= window.max(1) {
            self.onset_recent.pop_front();
        }
        let rise = if gated { 0.0 } else { self.onset_now };
        self.onset_recent.push_back(rise);
        let strongest = self.onset_recent.iter().copied().fold(1e-6, f32::max);
        self.onset_strength = (rise / strongest).min(1.0).max(self.onset_strength * (-dt / ONSET_STRENGTH_HOLD).exp());

        let input = StructureInput {
            loudness: ((momentary + LOUD_RANGE) / LOUD_RANGE).clamp(0.0, 1.0),
            loudness_trend: ((loudness.momentary - loudness.short_term) / TREND_RANGE_LU).clamp(0.0, 1.0),
            centroid: self.centroid_now,
            sub_bass,
            onset: self.onset_strength,
        };
        self.hops += 1;
        let dropped = self.structure.process(&input, self.hops as f64 * f64::from(dt));
        let d = &mut self.detail;
        d.drop = (dropped && !silent) as u8 as f32;
        d.impact = d.drop.max(d.impact * (-dt / IMPACT_DECAY).exp());
        let target = if silent { 0.0 } else { self.structure.buildup() };
        let tau = if target > d.buildup { BUILDUP_ATTACK } else { BUILDUP_RELEASE };
        d.buildup += (target - d.buildup) * (1.0 - (-dt / tau).exp());
    }

    /// The narrow bands, auto-gained as the four wide bands are.
    fn bands(&mut self, dt: f32) {
        let release = (-dt / self.release.max(0.001)).exp();
        let mut now = [0.0; FINE_BAND_COUNT];
        for (b, now) in now.iter_mut().enumerate() {
            let (lo, hi) = self.fine_bins[b];
            *now = db(self.mag[lo..=hi].iter().copied().fold(0.0, f32::max));
            self.fine_peaks_db[b] = now.max(self.fine_peaks_db[b] - PEAK_DECAY_DB * dt).max(FLOOR_DB);
        }
        let loudest = self.fine_peaks_db.iter().copied().fold(FLOOR_DB, f32::max);
        for (b, level) in self.detail.bands.iter_mut().enumerate() {
            let reference = self.fine_peaks_db[b].max(loudest - SPREAD_DB);
            let target = ((now[b] - (reference - RANGE_DB)) / RANGE_DB).clamp(0.0, 1.0);
            let target = (target * self.gain).clamp(0.0, 1.0);
            *level = if target >= *level { target } else { target + (*level - target) * release };
        }
    }

    /// Onset: how much the log-spaced bands rose since the last hop, against what is usual
    /// lately. Measured on log magnitudes, so it follows change and not level. Returns each
    /// band's mean power for [`Self::shape`].
    fn onset(&mut self, silent: bool, dt: f32) -> Vec<f32> {
        let peak = self.short_mag[1..].iter().copied().fold(0.0, f32::max);
        self.short_peak_db = db(peak).max(self.short_peak_db - PEAK_DECAY_DB * dt).max(FLOOR_DB);
        let floor = 10f32.powf((self.short_peak_db - FLUX_RANGE_DB) / 20.0);
        let mut power = Vec::with_capacity(self.onset_bins.len());
        let mut logs = Vec::with_capacity(self.onset_bins.len());
        for &(lo, hi) in &self.onset_bins {
            let p = self.short_mag[lo..=hi].iter().map(|m| m * m).sum::<f32>() / (hi - lo + 1) as f32;
            power.push(p);
            logs.push(p.sqrt().max(floor).ln());
        }
        let n = logs.len();
        let mut rise = 0.0;
        for i in 0..n {
            // Compare with the loudest neighbour a hop ago, so a gliding note isn't an onset
            // (the idea behind SuperFlux, Böck & Widmer 2013).
            let before =
                self.onset_prev[i.saturating_sub(1)..=(i + 1).min(n - 1)].iter().copied().fold(f32::MIN, f32::max);
            rise += (logs[i] - before.max(floor.ln())).max(0.0);
        }
        let raw = if silent { 0.0 } else { rise / n as f32 };
        self.onset_now = raw;
        self.onset_prev = logs;
        let over = raw - ONSET_OVER_AVERAGE * self.onset_average - ONSET_THRESHOLD;
        self.onset_average += (raw - self.onset_average) * (1.0 - (-dt / ONSET_AVERAGE).exp());
        let decay = (-dt / EVENT_DECAY).exp();
        let d = &mut self.detail;
        d.onset = ((over / ONSET_RANGE).clamp(0.0, 1.0) * self.gain).min(1.0).max(d.onset * decay);
        d.flux = ((raw / (ONSET_RANGE * 2.0)).clamp(0.0, 1.0) * self.gain).min(1.0).max(d.flux * decay);
        power
    }

    /// Kick: fosfora's model scores the hop; see [`crate::kick`].
    fn kick(&mut self, silent: bool, dt: f32) {
        let peak = db(self.mag[1..].iter().copied().fold(0.0, f32::max));
        self.peak_db = peak.max(self.peak_db - KICK_PEAK_DECAY_DB * dt).max(FLOOR_DB);
        let gain = 10f32.powf((KICK_REFERENCE_DB - self.peak_db) / 20.0);
        // Scored on every hop, silent or not, so the model's history stays in step.
        let score = self.kick.process(&self.mag, &self.mag_prev, &self.short_mag, &self.short_mag_prev, gain);
        let score = if silent { 0.0 } else { score };
        let d = &mut self.detail;
        d.kick = (score * self.gain).min(1.0).max(d.kick * (-dt / KICK_DECAY).exp());
    }

    /// Brightness, bandwidth, rolloff and noisiness.
    fn shape(&mut self, band_power: &[f32], silent: bool, dt: f32) {
        let (mut power, mut sum, mut sum_sq) = (0.0f64, 0.0f64, 0.0f64);
        for (m, log2_hz) in self.mag.iter().zip(&self.log2_hz).skip(1) {
            let (p, x) = (f64::from(m * m), f64::from(*log2_hz));
            power += p;
            sum += x * p;
            sum_sq += x * x * p;
        }
        let mut target = [0.0f32; 4];
        if !silent && power > 1e-12 {
            let mean = sum / power;
            let spread = (sum_sq / power - mean * mean).max(0.0).sqrt() as f32;
            let mut below = 0.0f64;
            let rolloff_bin = self.mag.iter().skip(1).position(|m| {
                below += f64::from(m * m);
                below >= power * f64::from(ROLLOFF_SHARE)
            });
            let rolloff_hz = (rolloff_bin.unwrap_or(0) + 1) as f32 * self.sample_rate / FFT_SIZE as f32;
            // Flatness: geometric over arithmetic mean of the bands' power.
            let n = band_power.len() as f64;
            let log_mean = band_power.iter().map(|p| (f64::from(*p) + 1e-12).ln()).sum::<f64>() / n;
            let mean_power = band_power.iter().map(|p| f64::from(*p) + 1e-12).sum::<f64>() / n;
            let flatness = (log_mean.exp() / mean_power).clamp(0.0, 1.0) as f32;
            target = [
                log_scale(2f32.powf(mean as f32)),
                flatness,
                log_scale(rolloff_hz),
                (spread / BANDWIDTH_OCTAVES).min(1.0),
            ];
        }
        self.centroid_now = target[0];
        let a = 1.0 - (-dt / SHAPE_SMOOTH).exp();
        let d = &mut self.detail;
        for (v, t) in [&mut d.brightness, &mut d.noisiness, &mut d.rolloff, &mut d.bandwidth].into_iter().zip(target) {
            *v += (t - *v) * a;
        }
    }

    /// Pitch classes from the spectrum's peaks, the strongest note and the key.
    fn chroma(&mut self, silent: bool, dt: f32) {
        let mut energy = [0.0f32; PITCH_CLASSES];
        let (lo, hi) = self.chroma_bins;
        let hi = hi.min(self.mag.len() - 2);
        let strongest = self.mag[lo..=hi].iter().copied().fold(0.0, f32::max);
        let floor = strongest * 10f32.powf(-CHROMA_RANGE_DB / 20.0);
        if !silent && strongest > 0.0 {
            let hz_per_bin = self.sample_rate / FFT_SIZE as f32;
            for i in lo.max(2)..=hi {
                let (a, b, c) = (self.mag[i - 1], self.mag[i], self.mag[i + 1]);
                if b <= floor || b <= a || b < c {
                    continue;
                }
                // The peak's true frequency lies between bins: fit a parabola to the logs.
                let (la, lb, lc) = (a.max(1e-9).ln(), b.ln(), c.max(1e-9).ln());
                let offset = (0.5 * (la - lc) / (la - 2.0 * lb + lc)).clamp(-0.5, 0.5);
                let hz = (i as f32 + offset) * hz_per_bin;
                let class = (12.0 * (hz / MIDDLE_C_HZ).log2()).round().rem_euclid(12.0) as usize;
                let taper = ((CHROMA_HI_HZ - hz) / (CHROMA_HI_HZ - CHROMA_TAPER_HZ)).clamp(0.0, 1.0);
                energy[class % PITCH_CLASSES] += b * b * taper;
            }
        }
        let top = energy.iter().copied().fold(0.0, f32::max);
        let release = (-dt / CHROMA_RELEASE).exp();
        let d = &mut self.detail;
        for (v, e) in d.chroma.iter_mut().zip(energy) {
            // Square root, so the weaker notes of a chord still show.
            let target = if top > 0.0 { (e / top).sqrt() } else { 0.0 };
            *v = if target >= *v { target } else { target + (*v - target) * release };
        }
        let a = 1.0 - (-dt / NOTE_SMOOTH).exp();
        for (n, e) in self.note_energy.iter_mut().zip(energy) {
            *n += (e - *n) * a;
        }
        if top > 0.0 {
            d.note =
                (0..PITCH_CLASSES).max_by(|a, b| self.note_energy[*a].total_cmp(&self.note_energy[*b])).unwrap() as u8;
        }
        self.key.process(&energy, silent, dt);
        d.key = self.key.key();
        d.key_confidence = self.key.confidence;
    }
}

fn db(amplitude: f32) -> f32 {
    20.0 * amplitude.max(1e-9).log10()
}

/// A frequency on the brightness scale: 40 Hz..18 kHz on a log axis as 0..1.
fn log_scale(hz: f32) -> f32 {
    let (lo, hi) = (BRIGHT_LO_HZ.log2(), BRIGHT_HI_HZ.log2());
    ((hz.max(1.0).log2() - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// The same, but nothing at all reads 0 (as in fosfora's zero-crossing rate).
fn log_scale_or_zero(hz: f32) -> f32 {
    if hz > 0.0 { log_scale(hz) } else { 0.0 }
}

/// Key profiles, tonic first: the median pitch-class profiles Faraldo et al. derived from
/// 1,160 annotated electronic tracks, as used by fosfora's key detector.
const PROFILE_MAJOR: [f32; 12] =
    [1.0000, 0.1573, 0.4200, 0.1570, 0.5296, 0.3669, 0.1632, 0.7711, 0.1676, 0.3827, 0.2113, 0.2965];
const PROFILE_MINOR: [f32; 12] =
    [1.0000, 0.2330, 0.3615, 0.3905, 0.2925, 0.3777, 0.1961, 0.7425, 0.2701, 0.2161, 0.4228, 0.2272];
/// The key is judged on about this many seconds of music.
const KEY_AVERAGE: f32 = 20.0;
/// Another key must fit better by this much…
const KEY_MARGIN: f32 = 0.05;
/// …for this many seconds before the detected key changes.
const KEY_HOLD: f32 = 3.0;
/// Below this total energy the average is silence and no longer votes.
const KEY_ENERGY_FLOOR: f32 = 1e-9;
/// A flatter average than this is noise, not a key.
const KEY_MIN_VARIANCE: f32 = 2e-4;

/// Detects the musical key: a slow, energy-weighted average of the pitch classes is
/// correlated against the 24 major and minor profiles, and the winner only changes after a
/// challenger has led by a margin for a few seconds. After fosfora's `KeyDetector`.
struct KeyDetector {
    /// 0..12 major by tonic, 12..24 minor by tonic.
    profiles: [[f32; 12]; 24],
    average: [f32; 12],
    current: Option<usize>,
    challenger: usize,
    challenger_time: f32,
    confidence: f32,
}

impl KeyDetector {
    fn new() -> Self {
        let mut profiles = [[0.0; 12]; 24];
        for tonic in 0..12 {
            for class in 0..12 {
                let degree = (class + 12 - tonic) % 12;
                profiles[tonic][class] = PROFILE_MAJOR[degree];
                profiles[tonic + 12][class] = PROFILE_MINOR[degree];
            }
        }
        Self { profiles, average: [0.0; 12], current: None, challenger: 0, challenger_time: 0.0, confidence: 0.0 }
    }

    fn key(&self) -> Option<Key> {
        self.current.map(|k| Key { tonic: (k % 12) as u8, minor: k >= 12 })
    }

    /// `energy` is this hop's unnormalised pitch-class energy, so loud passages count for
    /// more than quiet ones.
    fn process(&mut self, energy: &[f32; 12], silent: bool, dt: f32) {
        if silent {
            // Hold the key and what it was judged on; lose confidence over a second or so.
            self.confidence *= (-dt).exp();
            return;
        }
        let a = 1.0 - (-dt / KEY_AVERAGE).exp();
        for (m, e) in self.average.iter_mut().zip(energy) {
            *m += (e - *m) * a;
        }
        let total: f32 = self.average.iter().sum();
        let shape = self.average.map(|m| m / total.max(KEY_ENERGY_FLOOR));
        if total < KEY_ENERGY_FLOOR || variance(&shape) < KEY_MIN_VARIANCE {
            // Noise: hold the key, lose confidence.
            self.confidence *= (-dt).exp();
            return;
        }
        let fit = self.profiles.map(|p| pearson(&self.average, &p));
        let best = (0..24).max_by(|a, b| fit[*a].total_cmp(&fit[*b])).unwrap();
        let current = match self.current {
            None => best,
            Some(current) if best != current => {
                if best == self.challenger && fit[best] > fit[current] + KEY_MARGIN {
                    self.challenger_time += dt;
                } else {
                    self.challenger = best;
                    self.challenger_time = 0.0;
                }
                if self.challenger_time >= KEY_HOLD {
                    self.challenger_time = 0.0;
                    best
                } else {
                    current
                }
            }
            Some(current) => {
                self.challenger_time = 0.0;
                current
            }
        };
        self.current = Some(current);
        self.confidence = fit[current].clamp(0.0, 1.0);
    }
}

fn variance(v: &[f32; 12]) -> f32 {
    let mean = v.iter().sum::<f32>() / 12.0;
    v.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / 12.0
}

/// Pearson correlation; 0 when either side is flat.
fn pearson(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let (ma, mb) = (a.iter().sum::<f32>() / 12.0, b.iter().sum::<f32>() / 12.0);
    let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        num += (x - ma) * (y - mb);
        da += (x - ma) * (x - ma);
        db += (y - mb) * (y - mb);
    }
    let den = (da * db).sqrt();
    if den > 1e-12 { num / den } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: u32 = 48_000;
    const R: f32 = RATE as f32;

    fn sine(freq: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amp * (TAU * freq * i as f32 / R).sin()).collect()
    }

    /// Repeatable white noise in −amp..amp.
    fn noise(amp: f32, n: usize) -> Vec<f32> {
        let mut x = 0x2545_f491u32;
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                amp * (x as f32 / u32::MAX as f32 * 2.0 - 1.0)
            })
            .collect()
    }

    fn add(into: &mut [f32], at: usize, sound: &[f32]) {
        for (d, s) in into[at..].iter_mut().zip(sound) {
            *d += s;
        }
    }

    /// A kick drum: a sine sweeping 160 → 50 Hz under a fast decay, with a short click.
    fn kick(amp: f32) -> Vec<f32> {
        let n = (0.25 * R) as usize;
        let mut phase = 0.0f32;
        let mut out: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / R;
                phase += TAU * (50.0 + 110.0 * (-t / 0.03).exp()) / R;
                amp * phase.sin() * (-t / 0.08).exp()
            })
            .collect();
        let click = noise(amp * 0.5, 240);
        for (i, c) in click.iter().enumerate() {
            out[i] += c * (1.0 - i as f32 / 240.0);
        }
        out
    }

    /// A bass note with two overtones and a soft 20 ms attack and release.
    fn bass_note(freq: f32, amp: f32, secs: f32) -> Vec<f32> {
        let n = (secs * R) as usize;
        let ramp = 0.02 * R;
        (0..n)
            .map(|i| {
                let x = TAU * freq * i as f32 / R;
                let env = (i as f32 / ramp).min((n - i) as f32 / ramp).min(1.0);
                amp * env * (x.sin() + 0.4 * (2.0 * x).sin() + 0.2 * (3.0 * x).sin())
            })
            .collect()
    }

    /// Feeds `signal` in frames of `frame` samples and returns each frame's detail.
    fn run(a: &mut DetailAnalyzer, signal: &[f32], frame: usize) -> Vec<Detail> {
        signal
            .chunks(frame)
            .map(|c| {
                a.push(c);
                a.frame()
            })
            .collect()
    }

    /// Counts the times `values` crosses 0.5 upwards.
    fn spikes(values: impl Iterator<Item = f32>) -> usize {
        let mut high = false;
        values
            .filter(|v| {
                let rising = *v >= 0.5 && !high;
                high = rising || (high && *v >= 0.3);
                rising
            })
            .count()
    }

    #[test]
    fn silence_reads_zero_and_no_key() {
        let mut a = DetailAnalyzer::new(RATE);
        a.push(&[0.0; 48_000]);
        let d = a.detail();
        assert_eq!(d.bands, [0.0; FINE_BAND_COUNT]);
        assert_eq!((d.kick, d.onset, d.flux, d.brightness, d.noisiness), (0.0, 0.0, 0.0, 0.0, 0.0));
        assert_eq!(d.chroma, [0.0; 12]);
        assert_eq!(d.key, None);
    }

    #[test]
    fn tones_land_in_their_narrow_band() {
        for (freq, band) in [(35.0, 0), (120.0, 1), (350.0, 2), (1000.0, 3), (3000.0, 4), (5000.0, 5), (10_000.0, 6)] {
            let mut a = DetailAnalyzer::new(RATE);
            // Faded in, so the start of the tone isn't a click across every band.
            let tone: Vec<f32> =
                sine(freq, 0.5, 48_000).iter().enumerate().map(|(i, s)| s * (i as f32 / 9600.0).min(1.0)).collect();
            a.push(&tone);
            let d = a.detail();
            assert!(d.bands[band] > 0.9, "{freq} Hz: {:?}", d.bands);
            for (i, v) in d.bands.iter().enumerate().filter(|(i, _)| *i != band) {
                assert!(*v < 0.25, "{freq} Hz leaks into {}: {:?}", FINE_BAND_NAMES[i], d.bands);
            }
        }
    }

    #[test]
    fn bands_follow_gain_and_release() {
        let mut a = DetailAnalyzer::new(RATE);
        a.gain = 0.5;
        a.push(&sine(120.0, 0.5, 8192));
        assert!((a.detail().bands[1] - 0.5).abs() < 0.05);
        a.push(&[0.0; 4096]);
        a.push(&[0.0; 512]);
        let falling = a.detail().bands[1];
        assert!(falling > 0.0 && falling < 0.5, "{falling}");
        a.push(&[0.0; 48_000]);
        assert!(a.detail().bands[1] < 0.01);
    }

    /// Four kicks a second apart over a bassline that moves from note to note between them.
    fn kicks_over_bassline() -> Vec<f32> {
        let mut track = vec![0.0; 5 * RATE as usize];
        let notes = [55.0, 65.41, 73.42, 49.0, 55.0, 82.41, 61.74, 55.0, 65.41, 73.42];
        let mut bass = Vec::new();
        for f in notes.iter().cycle().take(20) {
            bass.extend(bass_note(*f, 0.2, 0.25));
        }
        add(&mut track, 0, &bass);
        for beat in 1..5 {
            add(&mut track, beat * RATE as usize, &kick(0.9));
        }
        track
    }

    #[test]
    fn kick_fires_on_kicks_and_not_on_bass_notes() {
        let mut a = DetailAnalyzer::new(RATE);
        let out = run(&mut a, &kicks_over_bassline(), 512);
        // The first second is bassline only. Its very first note comes out of silence and
        // may read as a kick; the notes after it must not.
        let bassline = out[47..90].iter().map(|d| d.kick).fold(0.0, f32::max);
        assert!(bassline < 0.5, "bass notes read as kicks: {bassline}");
        assert_eq!(spikes(out[47..].iter().map(|d| d.kick)), 4, "one spike per kick");
        // Each spike comes within about 50 ms of its kick.
        for beat in 1..5 {
            let at = beat * RATE as usize / 512;
            assert!(out[at..at + 5].iter().any(|d| d.kick > 0.5), "kick {beat} is late");
        }
    }

    #[test]
    fn kicks_are_found_on_a_quiet_input() {
        let track: Vec<f32> = kicks_over_bassline().iter().map(|s| s * 0.03).collect();
        let mut a = DetailAnalyzer::new(RATE);
        let out = run(&mut a, &track, 512);
        assert_eq!(spikes(out[47..].iter().map(|d| d.kick)), 4, "30 dB down");
    }

    #[test]
    fn a_held_bass_note_is_not_a_kick() {
        let mut a = DetailAnalyzer::new(RATE);
        let out = run(&mut a, &sine(55.0, 0.6, 3 * RATE as usize), 512);
        let later = out[60..].iter().map(|d| d.kick).fold(0.0, f32::max);
        assert!(later < 0.2, "{later}");
    }

    #[test]
    fn kicks_read_the_same_at_any_frame_rate() {
        let track = kicks_over_bassline();
        for fps in [30, 60, 120] {
            let mut a = DetailAnalyzer::new(RATE);
            let out = run(&mut a, &track, RATE as usize / fps);
            assert_eq!(spikes(out[fps / 2..].iter().map(|d| d.kick)), 4, "{fps} fps");
        }
    }

    #[test]
    fn onset_follows_change_not_level() {
        // A loud steady pad with a quiet hi-hat every half second.
        let mut track = sine(220.0, 0.6, 4 * RATE as usize);
        add(&mut track, 0, &sine(330.0, 0.3, 4 * RATE as usize));
        let hat: Vec<f32> = noise(0.2, 2400).iter().enumerate().map(|(i, s)| s * (-(i as f32) / 600.0).exp()).collect();
        for hit in 2..8 {
            add(&mut track, hit * RATE as usize / 2, &hat);
        }
        let mut a = DetailAnalyzer::new(RATE);
        let out = run(&mut a, &track, 512);
        let steady = out[40..90].iter().map(|d| d.onset).fold(0.0, f32::max);
        assert!(steady < 0.1, "steady pad reads as onsets: {steady}");
        assert_eq!(spikes(out[90..].iter().map(|d| d.onset)), 6, "one onset per hi-hat");
    }

    #[test]
    fn brightness_rises_with_pitch_and_noise_is_noisy() {
        let settle = |signal: &[f32]| {
            let mut a = DetailAnalyzer::new(RATE);
            a.push(signal);
            a.detail()
        };
        let low = settle(&sine(100.0, 0.5, 24_000));
        let mid = settle(&sine(1000.0, 0.5, 24_000));
        let high = settle(&sine(8000.0, 0.5, 24_000));
        assert!(low.brightness < mid.brightness && mid.brightness < high.brightness);
        assert!((mid.brightness - log_scale(1000.0)).abs() < 0.03, "{}", mid.brightness);
        assert!((mid.rolloff - log_scale(1000.0)).abs() < 0.03, "{}", mid.rolloff);
        assert!(mid.noisiness < 0.1 && mid.bandwidth < 0.1, "{mid:?}");
        let hiss = settle(&noise(0.3, 24_000));
        assert!(hiss.noisiness > 0.7 && hiss.bandwidth > 0.15, "{hiss:?}");
        // Quiet noise is just as noisy and bright: shape ignores level.
        let quiet = settle(&noise(0.003, 24_000));
        assert!((quiet.noisiness - hiss.noisiness).abs() < 0.05);
        assert!((quiet.brightness - hiss.brightness).abs() < 0.05);
    }

    fn pitch(class: usize, octave: i32) -> f32 {
        MIDDLE_C_HZ * 2f32.powf(class as f32 / 12.0 + (octave - 4) as f32)
    }

    fn chord(classes: &[usize], secs: f32) -> Vec<f32> {
        let n = (secs * R) as usize;
        let mut out = vec![0.0; n];
        for (i, c) in classes.iter().enumerate() {
            // Root in the bass, the chord above it.
            if i == 0 {
                add(&mut out, 0, &bass_note(pitch(*c, 2), 0.2, secs));
            }
            add(&mut out, 0, &bass_note(pitch(*c, 4), 0.12, secs));
        }
        out
    }

    #[test]
    fn chroma_shows_the_notes_played() {
        let mut a = DetailAnalyzer::new(RATE);
        a.push(&chord(&[9, 0, 4], 1.0)); // A minor: A, C, E
        let d = a.detail();
        for class in [9, 0, 4] {
            assert!(d.chroma[class] > 0.4, "{} missing: {:?}", PITCH_NAMES[class], d.chroma);
        }
        for class in [1, 3, 6, 8, 10] {
            assert!(d.chroma[class] < 0.15, "{} sounding: {:?}", PITCH_NAMES[class], d.chroma);
        }
        assert_eq!(d.note, 9, "the bass note leads");
    }

    /// Low notes are closer together than FFT bins; their pitch class must still be right.
    #[test]
    fn low_notes_land_on_their_pitch_class() {
        for (class, name) in PITCH_NAMES.iter().enumerate() {
            let mut a = DetailAnalyzer::new(RATE);
            a.push(&sine(pitch(class, 2), 0.5, 24_000));
            assert_eq!(a.detail().note as usize, class, "{name} in octave 2");
        }
    }

    fn progression(chords: &[&[usize]], secs: f32) -> Vec<f32> {
        let mut out = Vec::new();
        for c in chords.iter().cycle().take((secs / 1.0) as usize) {
            out.extend(chord(c, 1.0));
        }
        out
    }

    #[test]
    fn detects_the_key_and_holds_it() {
        // A minor: Am, F, C, G with an E major turnaround (harmonic minor's leading tone).
        let am: [&[usize]; 8] =
            [&[9, 0, 4], &[5, 9, 0], &[0, 4, 7], &[7, 11, 2], &[9, 0, 4], &[2, 5, 9], &[4, 8, 11], &[9, 0, 4]];
        let mut a = DetailAnalyzer::new(RATE);
        a.push(&progression(&am, 2.0));
        for chunk in progression(&am, 30.0).chunks(800) {
            a.push(chunk);
        }
        let d = a.detail();
        assert_eq!(d.key, Some(Key { tonic: 9, minor: true }), "confidence {}", d.key_confidence);
        assert!(d.key_confidence > 0.5, "{}", d.key_confidence);

        // One passing chord from far away doesn't change it, and neither does silence.
        a.push(&chord(&[6, 10, 1], 1.0));
        assert_eq!(a.detail().key, Some(Key { tonic: 9, minor: true }));
        for _ in 0..20 {
            a.push(&[0.0; 24_000]);
        }
        assert_eq!(a.detail().key, Some(Key { tonic: 9, minor: true }));
        assert!(a.detail().key_confidence < 0.1);

        // Half a minute in E♭ major moves it.
        let eb: [&[usize]; 4] = [&[3, 7, 10], &[8, 0, 3], &[10, 2, 5], &[3, 7, 10]];
        for chunk in progression(&eb, 40.0).chunks(800) {
            a.push(chunk);
        }
        assert_eq!(a.detail().key, Some(Key { tonic: 3, minor: false }));
    }

    #[test]
    fn other_sample_rates_and_backlogs() {
        let mut a = DetailAnalyzer::new(44_100);
        let tone: Vec<f32> = (0..44_100 * 3).map(|i| 0.5 * (TAU * 40.0 * i as f32 / 44_100.0).sin()).collect();
        a.push(&tone); // three seconds at once: only the last half second is analysed
        assert!(a.detail().bands[0] > 0.9);
        a.reset();
        assert_eq!(a.detail(), Detail::default());
    }

    /// `secs` of a 120 bpm beat: a kick on every beat, a bass note under it, a hat between,
    /// over a held chord.
    fn groove(secs: f32) -> Vec<f32> {
        let mut track = vec![0.0; (secs * R) as usize + RATE as usize];
        for f in [220.0, 261.63, 329.63] {
            add(&mut track, 0, &sine(f, 0.08, (secs * R) as usize));
        }
        let hat = noise(0.15, 1200);
        for beat in 0..(secs * 2.0) as usize {
            let at = beat * RATE as usize / 2;
            add(&mut track, at, &kick(0.9));
            add(&mut track, at, &bass_note(55.0, 0.35, 0.5));
            add(&mut track, at + RATE as usize / 4, &hat);
        }
        track.truncate((secs * R) as usize);
        track
    }

    /// `secs` of riser: noise through a filter that opens from 300 Hz to 12 kHz, growing
    /// louder, with a snare roll that doubles its speed as it goes. No bass.
    fn riser(secs: f32) -> Vec<f32> {
        let n = (secs * R) as usize;
        let white = noise(1.0, n);
        let (mut low, mut high, mut last) = (0.0f32, 0.0f32, 0.0f32);
        let mut out: Vec<f32> = (0..n)
            .map(|i| {
                let x = i as f32 / n as f32;
                let cutoff = 300.0 * 40f32.powf(x);
                low += (white[i] - low) * (1.0 - (-TAU * cutoff / R).exp());
                // A 200 Hz high-pass keeps the sweep out of the bass.
                high = 0.975 * (high + low - last);
                last = low;
                high * (0.08 + 0.25 * x)
            })
            .collect();
        let (mut t, snare) = (0.0f32, noise(0.15, 2400));
        while t < secs - 0.1 {
            let burst: Vec<f32> = snare.iter().enumerate().map(|(i, s)| s * (1.0 - i as f32 / 2400.0)).collect();
            add(&mut out, (t * R) as usize, &burst);
            t += 0.5 / 2f32.powf((4.0 * t / secs).floor());
        }
        out
    }

    /// Half a minute of beat, an eight second riser, and the beat back.
    fn riser_into_drop(amp: f32) -> Vec<f32> {
        let mut track = groove(32.0);
        track.extend(riser(8.0));
        track.extend(groove(20.0));
        track.iter().map(|s| s * amp).collect()
    }

    /// The times of the frames that read a drop, and the highest build-up in each second.
    fn structure_of(signal: &[f32], frame: usize) -> (Vec<f32>, Vec<f32>) {
        let mut a = DetailAnalyzer::new(RATE);
        let details = run(&mut a, signal, frame);
        let per_second = RATE as usize / frame;
        let drops =
            details.iter().enumerate().filter(|(_, d)| d.drop > 0.5).map(|(i, _)| (i * frame) as f32 / R).collect();
        let buildup = details.chunks(per_second).map(|c| c.iter().map(|d| d.buildup).fold(0.0, f32::max)).collect();
        (drops, buildup)
    }

    #[test]
    fn a_riser_builds_up_and_the_beat_coming_back_is_a_drop() {
        let (drops, buildup) = structure_of(&riser_into_drop(0.5), 800);
        assert!(buildup[15..32].iter().all(|b| *b < 0.3), "the beat alone is no build-up: {buildup:?}");
        assert!(buildup[36..40].iter().all(|b| *b > 0.4), "the riser is: {buildup:?}");
        assert!(buildup[45..].iter().all(|b| *b < 0.3), "and it is over after the drop: {buildup:?}");
        assert_eq!(drops.len(), 1, "{drops:?}");
        assert!((40.0..40.6).contains(&drops[0]), "{drops:?}");

        // The impact starts at the drop and is gone two seconds later.
        let mut a = DetailAnalyzer::new(RATE);
        let d = run(&mut a, &riser_into_drop(0.5), 800);
        let at = |secs: f32| d[(secs * 60.0) as usize].impact;
        assert_eq!(at(39.9), 0.0);
        assert!(at(drops[0] + 0.1) > 0.7 && at(drops[0] + 0.4) > 0.3 && at(drops[0] + 2.5) < 0.01);
    }

    #[test]
    fn build_up_and_drop_do_not_depend_on_the_input_level_or_the_frame_rate() {
        let (drops, buildup) = structure_of(&riser_into_drop(0.5), 800);
        // 30 dB quieter, and at 30 frames a second instead of 60.
        let (quiet_drops, quiet_buildup) = structure_of(&riser_into_drop(0.5 * 0.0316), 800);
        assert_eq!(quiet_drops.len(), 1, "{quiet_drops:?}");
        assert!((quiet_drops[0] - drops[0]).abs() < 0.11, "{drops:?} {quiet_drops:?}");
        for (a, b) in buildup.iter().zip(&quiet_buildup).skip(5) {
            assert!((a - b).abs() < 0.05, "{buildup:?}\n{quiet_buildup:?}");
        }
        let (slow_drops, _) = structure_of(&riser_into_drop(0.5), 1600);
        assert_eq!(slow_drops.len(), 1, "a drop is one frame long at any frame rate: {slow_drops:?}");
    }

    #[test]
    fn a_steady_beat_never_drops_and_silence_ends_a_build_up() {
        let (drops, buildup) = structure_of(&groove(70.0), 800);
        assert!(drops.is_empty(), "{drops:?}");
        assert!(buildup[15..].iter().all(|b| *b < 0.3), "{buildup:?}");

        let mut a = DetailAnalyzer::new(RATE);
        let mut track = groove(20.0);
        track.extend(riser(8.0));
        run(&mut a, &track, 800);
        assert!(a.detail().buildup > 0.4);
        let quiet = run(&mut a, &vec![0.0; 2 * RATE as usize], 800);
        assert!(quiet.last().unwrap().buildup < 0.01);
        assert!(quiet.iter().all(|d| d.drop == 0.0));
    }

    #[test]
    fn zero_crossing_rate_tells_a_tone_from_hiss() {
        let mut a = DetailAnalyzer::new(RATE);
        run(&mut a, &sine(200.0, 0.5, RATE as usize), 800);
        // A 200 Hz tone crosses like a 200 Hz tone: log2(200/40) / log2(18000/40) = 0.26.
        let tone = a.detail().zcr;
        assert!((tone - 0.263).abs() < 0.01, "{tone}");
        run(&mut a, &noise(0.5, RATE as usize), 800);
        // White noise crosses on every other sample: half of Nyquist.
        let hiss = a.detail().zcr;
        assert!((hiss - 0.93).abs() < 0.03, "{hiss}");
        // It holds through silence, and level doesn't change it.
        run(&mut a, &vec![0.0; RATE as usize], 800);
        assert!((a.detail().zcr - hiss).abs() < 0.01);
        run(&mut a, &noise(0.005, RATE as usize), 800);
        assert!((a.detail().zcr - hiss).abs() < 0.02);
    }
}
