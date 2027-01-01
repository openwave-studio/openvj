//! Loudness the broadcast way (EBU R128 / ITU-R BS.1770): the input is K-weighted (a high
//! shelf and a 38 Hz high-pass, roughly how loud the ear finds each frequency), and its mean
//! square is taken over the last 400 ms (momentary) and 3 s (short-term).
//! `LUFS = −0.691 + 10·log10(mean square)`. Neither is gated.
//!
//! Ported from [fosfora](https://github.com/kevinraymond/fosfora)'s `audio/loudness.rs`
//! (commit 96497a6, MIT or Apache-2.0, © Kevin Raymond) for the build-up and drop detector
//! ([`crate::structure`]), which was tuned on it. openVJ's input is mono, so it is measured
//! as the same signal on both channels of a stereo programme.

/// Reported for silence, so the maths downstream stays finite.
pub(crate) const SILENCE_LUFS: f32 = -70.0;
const MOMENTARY_SECONDS: f32 = 0.4;
const SHORT_TERM_SECONDS: f32 = 3.0;

/// A biquad section in direct form I, with `a0 = 1`.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    fn new(b: [f64; 3], a: [f64; 2]) -> Self {
        Self { b: b.map(|v| v as f32), a: a.map(|v| v as f32), x: [0.0; 2], y: [0.0; 2] }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// BS.1770 stage 1: a high shelf, about +4 dB above 1.7 kHz, derived for the sample rate
/// (libebur128's formulation).
fn shelf(rate: f32) -> Biquad {
    let (f0, gain_db, q) = (1681.974450955533_f64, 3.999843853973347_f64, 0.7071752369554196_f64);
    let k = (std::f64::consts::PI * f0 / f64::from(rate)).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    Biquad::new(
        [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    )
}

/// BS.1770 stage 2: a high-pass at about 38 Hz.
fn highpass(rate: f32) -> Biquad {
    let (f0, q) = (38.13547087602444_f64, 0.5003270373238773_f64);
    let k = (std::f64::consts::PI * f0 / f64::from(rate)).tan();
    let a0 = 1.0 + k / q + k * k;
    Biquad::new([1.0, -2.0, 1.0], [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0])
}

/// Momentary and short-term loudness, in LUFS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Loudness {
    pub momentary: f32,
    pub short_term: f32,
}

pub(crate) struct LoudnessMeter {
    shelf: Biquad,
    highpass: Biquad,
    /// K-weighted power of the last three seconds of samples.
    ring: Vec<f32>,
    write: usize,
    filled: usize,
    momentary_len: usize,
    momentary_sum: f64,
    short_term_sum: f64,
}

impl LoudnessMeter {
    pub fn new(sample_rate: f32) -> Self {
        let rate = sample_rate.max(1.0);
        let len = ((SHORT_TERM_SECONDS * rate) as usize).max(1);
        Self {
            shelf: shelf(rate),
            highpass: highpass(rate),
            ring: vec![0.0; len],
            write: 0,
            filled: 0,
            momentary_len: ((MOMENTARY_SECONDS * rate) as usize).clamp(1, len),
            momentary_sum: 0.0,
            short_term_sum: 0.0,
        }
    }

    /// Takes new mono samples, each exactly once, and returns the loudness at their end.
    pub fn process(&mut self, samples: &[f32]) -> Loudness {
        let len = self.ring.len();
        for s in samples {
            let w = self.highpass.process(self.shelf.process(*s));
            // Left and right each carry the signal, and BS.1770 adds their power.
            let power = 2.0 * w * w;
            if self.filled == len {
                self.short_term_sum -= f64::from(self.ring[self.write]);
            }
            if self.filled >= self.momentary_len {
                self.momentary_sum -= f64::from(self.ring[(self.write + len - self.momentary_len) % len]);
            }
            self.ring[self.write] = power;
            self.short_term_sum += f64::from(power);
            self.momentary_sum += f64::from(power);
            self.write = (self.write + 1) % len;
            self.filled = (self.filled + 1).min(len);
        }
        Loudness {
            momentary: lufs(self.momentary_sum, self.filled.min(self.momentary_len)),
            short_term: lufs(self.short_term_sum, self.filled),
        }
    }
}

fn lufs(sum: f64, count: usize) -> f32 {
    let mean = if count == 0 { 0.0 } else { sum / count as f64 };
    if mean <= 1e-12 { SILENCE_LUFS } else { (-0.691 + 10.0 * mean.log10()) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: f32, freq: f32, amp: f32, secs: f32) -> Vec<f32> {
        (0..(rate * secs) as usize).map(|i| amp * (std::f32::consts::TAU * freq * i as f32 / rate).sin()).collect()
    }

    #[test]
    fn a_full_scale_tone_reads_its_reference_level() {
        // BS.1770's own check: a 997 Hz sine at full scale on both channels reads 0 LUFS
        // (−3.01 on one), and 20 dB down reads 20 LU less.
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let loud = LoudnessMeter::new(rate).process(&sine(rate, 997.0, 1.0, 4.0));
            let quiet = LoudnessMeter::new(rate).process(&sine(rate, 997.0, 0.1, 4.0));
            assert!(loud.momentary.abs() < 0.1, "{rate}: {loud:?}");
            assert!((loud.short_term - loud.momentary).abs() < 0.1, "{rate}: {loud:?}");
            assert!((loud.momentary - quiet.momentary - 20.0).abs() < 0.05, "{rate}: {quiet:?}");
        }
    }

    #[test]
    fn momentary_moves_before_short_term_and_silence_is_floored() {
        let mut m = LoudnessMeter::new(48_000.0);
        assert_eq!(m.process(&[0.0; 48_000]).momentary, SILENCE_LUFS);
        m.process(&sine(48_000.0, 500.0, 0.05, 4.0));
        let l = m.process(&sine(48_000.0, 500.0, 0.5, 0.5));
        assert!(l.momentary > l.short_term + 5.0, "{l:?}");
        // Sub bass counts for little: the high-pass takes it out.
        let low = LoudnessMeter::new(48_000.0).process(&sine(48_000.0, 25.0, 0.5, 4.0));
        let mid = LoudnessMeter::new(48_000.0).process(&sine(48_000.0, 500.0, 0.5, 4.0));
        assert!(low.short_term < mid.short_term - 3.0, "{low:?} {mid:?}");
    }
}
