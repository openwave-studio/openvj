//! Kick detection by a small tree ensemble, ported from
//! [fosfora](https://github.com/kevinraymond/fosfora)'s `kick_model.rs` (MIT or Apache-2.0,
//! © Kevin Raymond) together with its trained model, `kick_model.json`.
//!
//! A low-end burst alone can't tell a kick from a bass note: both are rises below 150 Hz.
//! The ensemble scores every analysis hop on per-band log-flux and relative level in eleven
//! bands from 30 Hz to 10 kHz (the 4096-point FFT below 250 Hz, the 1024-point one above),
//! and the flatness and peakiness of the 30–250 Hz spectrum (a kick is spread out there, a
//! bass note is tonal), for this hop and the two before it. No lookahead, so no added delay.
//!
//! fosfora trained it on Creative Commons electronic music from the Free Music Archive (CC BY
//! and CC0; the tracks are listed in `KICK_MODEL.md` next to this crate's manifest), labelled
//! from separated drum stems. It reports F1 .71 on the MDB Drums recordings, against .51 for
//! a plain low-end flux detector.

use std::sync::OnceLock;

use serde::Deserialize;

/// Band edges in Hz: the first five bands are read off the large FFT, the rest off the short.
const EDGES: [f64; 12] = [30.0, 60.0, 90.0, 130.0, 180.0, 250.0, 400.0, 700.0, 1200.0, 2500.0, 5000.0, 10000.0];
const N_BANDS: usize = EDGES.len() - 1;
const LARGE_FFT_MAX_HZ: f64 = 250.0;
/// The flatness and peakiness span on the large FFT.
const LOW_SPAN_HZ: (f64, f64) = (30.0, 250.0);
/// Features per hop: band flux, band level, low-span flatness, low-span peakiness.
const N_FRAME: usize = 2 * N_BANDS + 2;
/// This hop and the two before it.
const CONTEXT: usize = 3;
const N_INPUT: usize = N_FRAME * CONTEXT;
/// Magnitudes below this (−54 dB under a full-scale tone) count as the floor when the model
/// looks at change. The model was trained with it.
const FLUX_FLOOR: f64 = 2e-3;

/// The ensemble as fosfora exports it: flat node arrays, one root per tree. An internal node
/// goes left when `x[feature] <= threshold`.
#[derive(Deserialize)]
struct Ensemble {
    format: u32,
    baseline: f32,
    n_features: usize,
    /// The probability the model was tuned to call a kick.
    kick_threshold: f32,
    roots: Vec<u32>,
    feature: Vec<u16>,
    threshold: Vec<f32>,
    left: Vec<u32>,
    right: Vec<u32>,
    value: Vec<f32>,
    leaf: Vec<u8>,
}

impl Ensemble {
    fn probability(&self, x: &[f32; N_INPUT]) -> f32 {
        let mut raw = self.baseline;
        for &root in &self.roots {
            let mut i = root as usize;
            while self.leaf[i] == 0 {
                i = if x[self.feature[i] as usize] <= self.threshold[i] { self.left[i] } else { self.right[i] }
                    as usize;
            }
            raw += self.value[i];
        }
        1.0 / (1.0 + (-raw).exp())
    }
}

fn ensemble() -> &'static Ensemble {
    static ENSEMBLE: OnceLock<Ensemble> = OnceLock::new();
    ENSEMBLE.get_or_init(|| {
        let e: Ensemble = serde_json::from_str(include_str!("kick_model.json")).expect("kick_model.json parses");
        assert_eq!(e.format, 1, "kick_model.json format");
        assert_eq!(e.n_features, N_INPUT, "kick_model.json was trained on other features");
        e
    })
}

/// A band as a bin range `[lo, hi)` on one of the two spectra.
#[derive(Clone, Copy)]
struct Band {
    large: bool,
    lo: usize,
    hi: usize,
}

/// Bin index of `hz`, rounding half to even like the pipeline that trained the model.
fn bin(hz: f64, bin_hz: f64) -> usize {
    (hz / bin_hz).round_ties_even() as usize
}

/// Scores each hop. Owns the band layout for one sample rate and the two previous hops'
/// features.
pub(crate) struct KickDetector {
    bands: [Band; N_BANDS],
    low_span: (usize, usize),
    history: [[f32; N_FRAME]; CONTEXT - 1],
}

impl KickDetector {
    pub(crate) fn new(sample_rate: f32, large_fft: usize, short_fft: usize) -> Self {
        let sr = f64::from(sample_rate);
        let (bin_l, bin_s) = (sr / large_fft as f64, sr / short_fft as f64);
        let bands = std::array::from_fn(|i| {
            let (lo_hz, hi_hz) = (EDGES[i], EDGES[i + 1]);
            let large = hi_hz <= LARGE_FFT_MAX_HZ;
            let bin_hz = if large { bin_l } else { bin_s };
            let lo = bin(lo_hz, bin_hz);
            Band { large, lo: lo.max(1), hi: bin(hi_hz, bin_hz).max(lo + 1) }
        });
        Self {
            bands,
            low_span: (bin(LOW_SPAN_HZ.0, bin_l), bin(LOW_SPAN_HZ.1, bin_l)),
            history: [[0.0; N_FRAME]; CONTEXT - 1],
        }
    }

    /// Scores this hop from the two magnitude spectra (a full-scale sine reads 1) and the
    /// hop before's, as 0..1 with 0.5 meaning "a kick". Call once per hop, silent or not,
    /// so the history stays in step. The spectra are multiplied by `gain` first; 1 scores as
    /// fosfora does.
    pub(crate) fn process(
        &mut self,
        large: &[f32],
        large_prev: &[f32],
        short: &[f32],
        short_prev: &[f32],
        gain: f32,
    ) -> f32 {
        let frame = self.frame(large, large_prev, short, short_prev, gain);
        let mut x = [0.0f32; N_INPUT];
        x[..N_FRAME].copy_from_slice(&frame);
        for (k, h) in self.history.iter().enumerate() {
            x[N_FRAME * (k + 1)..N_FRAME * (k + 2)].copy_from_slice(h);
        }
        self.history.rotate_right(1);
        self.history[0] = frame;
        // The tuned threshold lands on 0.5, linear on either side.
        let (p, t) = (ensemble().probability(&x), ensemble().kick_threshold);
        if p < t { 0.5 * p / t } else { 0.5 + 0.5 * (p - t) / (1.0 - t) }.clamp(0.0, 1.0)
    }

    fn frame(&self, large: &[f32], large_prev: &[f32], short: &[f32], short_prev: &[f32], gain: f32) -> [f32; N_FRAME] {
        let mut f = [0.0f32; N_FRAME];
        let gain = f64::from(gain);
        let mut levels = [0.0f64; N_BANDS];
        for (i, b) in self.bands.iter().enumerate() {
            let (cur, prev) = if b.large { (large, large_prev) } else { (short, short_prev) };
            let (lo, hi) = (b.lo.min(cur.len()), b.hi.min(cur.len()));
            let n = hi.saturating_sub(lo).max(1) as f64;
            let (mut flux, mut power) = (0.0f64, 0.0f64);
            for k in lo..hi {
                let c = f64::from(cur[k]) * gain;
                flux += (c.max(FLUX_FLOOR).ln() - (f64::from(prev[k]) * gain).max(FLUX_FLOOR).ln()).max(0.0);
                power += c * c;
            }
            f[i] = (flux / n) as f32;
            levels[i] = (power / n).max(1e-12).ln();
        }
        // Levels relative to the hop's own mean, so overall loudness drops out.
        let mean = levels.iter().sum::<f64>() / N_BANDS as f64;
        for (i, l) in levels.iter().enumerate() {
            f[N_BANDS + i] = (l - mean) as f32;
        }
        let span = &large[self.low_span.0.min(large.len())..self.low_span.1.min(large.len())];
        let n = span.len().max(1) as f64;
        let mean_mag = span.iter().map(|&m| f64::from(m) * gain).sum::<f64>() / n;
        let mean_log = span.iter().map(|&m| (f64::from(m) * gain).max(1e-9).ln()).sum::<f64>() / n;
        let peak = span.iter().fold(0.0f64, |a, &m| a.max(f64::from(m) * gain));
        f[2 * N_BANDS] = (mean_log.exp() / mean_mag.max(1e-12)) as f32;
        f[2 * N_BANDS + 1] = (peak / mean_mag.max(1e-12)) as f32;
        f
    }
}
