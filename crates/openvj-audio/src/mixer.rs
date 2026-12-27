//! Plays clip sound in step with clip positions.
//!
//! The frame loop says, for every clip that should sound, where it is (seconds into its
//! sound) at a given instant, how fast that position moves (1.0 = normal speed, negative =
//! backwards) and how loud each side is. [`Mixer::render`] runs on the audio thread and
//! plays each sound from there at that speed: it works out where the clip should be at the
//! moment it renders, nudges its own speed only when it has drifted noticeably (so a steady
//! clip plays at exact pitch), and cuts to a new spot with a short fade when the clip jumps
//! (a retrigger, a Random jump, a cue point). Speed changes therefore change pitch, as on a
//! turntable and in Resolume.
//!
//! The mixer is pure, so it can be tested without an audio device.

use std::sync::Arc;
use std::time::Instant;

/// A whole sound track in memory: interleaved 16-bit stereo.
pub struct Pcm {
    pub rate: u32,
    pub samples: Vec<i16>,
}

impl Pcm {
    /// Wraps interleaved stereo samples at `rate`.
    pub fn new(rate: u32, samples: Vec<i16>) -> Self {
        Self { rate: rate.max(1), samples }
    }

    /// Stereo frames in the sound.
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    pub fn secs(&self) -> f64 {
        self.frames() as f64 / self.rate as f64
    }

    /// Memory the samples take.
    pub fn bytes(&self) -> usize {
        self.samples.len() * 2
    }

    /// The stereo sample at fractional frame `pos`, linearly interpolated; silence outside.
    fn at(&self, pos: f64) -> (f32, f32) {
        let n = self.frames();
        if n == 0 || pos < 0.0 || pos >= n as f64 {
            return (0.0, 0.0);
        }
        let i = pos as usize;
        let f = (pos - i as f64) as f32;
        let j = if i + 1 < n { i + 1 } else { i };
        let s = |k: usize| self.samples[k] as f32 / 32768.0;
        let (l0, r0, l1, r1) = (s(2 * i), s(2 * i + 1), s(2 * j), s(2 * j + 1));
        (l0 + (l1 - l0) * f, r0 + (r1 - r0) * f)
    }
}

impl std::fmt::Debug for Pcm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pcm({:.2} s at {} Hz)", self.secs(), self.rate)
    }
}

/// One clip that should sound now, as the frame loop sees it.
#[derive(Clone, Debug)]
pub struct Voice {
    /// Stable id (the clip's), so the mixer keeps its playhead from frame to frame.
    pub id: u64,
    pub pcm: Arc<Pcm>,
    /// Position in seconds into the sound at `at`.
    pub secs: f64,
    /// When the clip was at `secs`.
    pub at: Instant,
    /// Seconds of sound per second of wall time (1 = normal, 2 = double speed, −1 = backwards).
    pub rate: f64,
    /// Gain of the left and right channels (volume and pan applied).
    pub gain: (f32, f32),
    /// The position wraps round the sound's end, as a looping clip does.
    pub looping: bool,
}

/// A jump larger than this, in seconds, is a cut rather than drift.
const JUMP_SECS: f64 = 0.04;
/// Fade length for cuts, starts and stops, in seconds.
const FADE_SECS: f64 = 0.005;
/// Gain changes ramp over this long, so volume moves don't crackle.
const RAMP_SECS: f64 = 0.01;
/// Below this speed a clip counts as paused and is silent (a held sample would buzz).
const MIN_RATE: f64 = 0.02;
/// Drift below this, in seconds, is left alone, so a steady clip plays at exact pitch.
const DEAD_ZONE: f64 = 0.008;
/// How quickly larger drift is pulled back: this fraction of the error per second…
const PULL: f64 = 2.0;
/// …but never moving the speed by more than this much (1.5% is about a quarter tone).
const MAX_PULL: f64 = 0.015;
/// A voice the frame loop stops mentioning keeps extrapolating this long before it fades,
/// so a stalled frame doesn't make the sound drop out.
const STALE_SECS: f64 = 2.0;

/// A sound playing in the mixer.
struct Playhead {
    id: u64,
    pcm: Arc<Pcm>,
    /// Current position in frames of the sound.
    pos: f64,
    /// Target from the frame loop: frame position at `target_at`, and rate.
    target: f64,
    target_at: Instant,
    target_rate: f64,
    looping: bool,
    gain: (f32, f32),
    target_gain: (f32, f32),
    /// Fade multiplier 0..1 and where it's heading (0 = stopping, 1 = playing).
    fade: f32,
    fade_to: f32,
    /// Dropped once silent (a stopped voice, or the old position after a cut).
    retiring: bool,
}

impl Playhead {
    fn len(&self) -> f64 {
        self.pcm.frames() as f64
    }

    fn wrap(&self, pos: f64) -> f64 {
        if self.looping && self.len() > 0.0 { pos.rem_euclid(self.len()) } else { pos }
    }

    /// Distance from `a` to `b` in frames, the short way round for a looping sound.
    fn distance(&self, a: f64, b: f64) -> f64 {
        let d = b - a;
        let n = self.len();
        if self.looping && n > 0.0 {
            let d = d.rem_euclid(n);
            if d > n / 2.0 { d - n } else { d }
        } else {
            d
        }
    }
}

/// Mixes clip sounds on the audio thread.
pub struct Mixer {
    out_rate: u32,
    heads: Vec<Playhead>,
    /// When the last buffer was rendered, which is where the playheads are.
    rendered_at: Option<Instant>,
}

impl Mixer {
    pub fn new(out_rate: u32) -> Self {
        Self { out_rate: out_rate.max(1), heads: Vec::new(), rendered_at: None }
    }

    pub fn sample_rate(&self) -> u32 {
        self.out_rate
    }

    /// Sounds playing or fading out.
    pub fn active(&self) -> usize {
        self.heads.len()
    }

    /// Takes the frame loop's latest list of voices. Voices it no longer lists fade out.
    pub fn update(&mut self, voices: &[Voice]) {
        for h in &mut self.heads {
            if !h.retiring && !voices.iter().any(|v| v.id == h.id) {
                h.fade_to = 0.0;
                h.retiring = true;
            }
        }
        for v in voices {
            let rate = v.rate;
            let paused = rate.abs() < MIN_RATE;
            let gain = v.gain;
            let frame = v.secs * v.pcm.rate as f64;
            // Where the clip was when the playheads last moved, to compare like with like.
            let then = self.rendered_at.map_or(0.0, |r| secs_between(v.at, r));
            let frame_then = frame + rate * v.pcm.rate as f64 * then;
            if let Some(h) = self.heads.iter_mut().find(|h| h.id == v.id && !h.retiring) {
                let new_sound = !Arc::ptr_eq(&h.pcm, &v.pcm);
                // Where our playhead thinks the clip is now vs where the clip says it is.
                let off = if new_sound { f64::INFINITY } else { h.distance(h.pos, frame_then).abs() };
                if off > JUMP_SECS * v.pcm.rate as f64 && !paused {
                    // A cut: let the old position fade out and start a new one at the target.
                    h.fade_to = 0.0;
                    h.retiring = true;
                    h.id = u64::MAX;
                    self.heads.push(Self::head(v, frame_then, gain, 0.0));
                    continue;
                }
                h.target = frame;
                h.target_at = v.at;
                h.target_rate = rate;
                h.looping = v.looping;
                h.target_gain = gain;
                h.fade_to = if paused { 0.0 } else { 1.0 };
                if paused {
                    h.pos = h.wrap(frame_then);
                }
            } else {
                // Fade in from silence when starting, so the first sample doesn't click.
                let mut h = Self::head(v, frame_then, gain, 0.0);
                h.fade_to = if paused { 0.0 } else { 1.0 };
                self.heads.push(h);
            }
        }
    }

    /// A new playhead at `pos` (where the clip was at the last render).
    fn head(v: &Voice, pos: f64, gain: (f32, f32), fade: f32) -> Playhead {
        Playhead {
            id: v.id,
            pcm: v.pcm.clone(),
            pos,
            target: v.secs * v.pcm.rate as f64,
            target_at: v.at,
            target_rate: v.rate,
            looping: v.looping,
            gain,
            target_gain: gain,
            fade,
            fade_to: 1.0,
            retiring: false,
        }
    }

    /// Adds the next `out.len() / 2` stereo frames to `out` (interleaved L, R), the sound
    /// at `now`.
    pub fn render(&mut self, out: &mut [f32], now: Instant) {
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        let out_rate = self.out_rate as f64;
        let fade_step = (1.0 / (FADE_SECS * out_rate)) as f32;
        let ramp = (1.0 / (RAMP_SECS * out_rate)).min(1.0) as f32;
        for h in &mut self.heads {
            let src_rate = h.pcm.rate as f64;
            // Seconds since the target arrived; past STALE_SECS a voice the frame loop has
            // stopped updating fades rather than running on forever.
            let since = now.saturating_duration_since(h.target_at).as_secs_f64();
            if !h.retiring && since > STALE_SECS {
                h.fade_to = 0.0;
                h.retiring = true;
            }
            // Pull towards where the clip should be by now, if it has drifted.
            let expected = h.wrap(h.target + h.target_rate * src_rate * since);
            let err_secs = h.distance(h.pos, expected) / src_rate;
            let pull = if err_secs.abs() < DEAD_ZONE {
                0.0
            } else {
                (err_secs * PULL).clamp(-MAX_PULL, MAX_PULL) * h.target_rate.abs().max(MIN_RATE)
            };
            let step = (h.target_rate + pull) * src_rate / out_rate;
            let mut gain = h.gain;
            for frame in out.as_chunks_mut::<2>().0 {
                gain.0 += (h.target_gain.0 - gain.0) * ramp;
                gain.1 += (h.target_gain.1 - gain.1) * ramp;
                if h.fade < h.fade_to {
                    h.fade = (h.fade + fade_step).min(h.fade_to);
                } else if h.fade > h.fade_to {
                    h.fade = (h.fade - fade_step).max(h.fade_to);
                }
                if h.fade > 0.0 {
                    let (l, r) = h.pcm.at(h.pos);
                    frame[0] += l * gain.0 * h.fade;
                    frame[1] += r * gain.1 * h.fade;
                }
                h.pos = h.wrap(h.pos + step);
            }
            h.gain = gain;
        }
        // The playheads are now a buffer ahead of `now`.
        self.rendered_at = Some(now + std::time::Duration::from_secs_f64(frames as f64 / out_rate));
        self.heads.retain(|h| !(h.retiring && h.fade <= 0.0));
    }
}

/// Seconds from `a` to `b`, negative when `b` is earlier.
fn secs_between(a: Instant, b: Instant) -> f64 {
    b.saturating_duration_since(a).as_secs_f64() - a.saturating_duration_since(b).as_secs_f64()
}

/// Left and right gains for `volume` (linear) and `pan` (−1 left … +1 right), as a
/// balance control: the centre leaves both sides at full volume.
pub fn pan_gains(volume: f32, pan: f32) -> (f32, f32) {
    let pan = pan.clamp(-1.0, 1.0);
    (volume * (1.0 - pan).min(1.0), volume * (1.0 + pan).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const RATE: u32 = 1000;

    /// The audio clock in the tests: the time of the next sample to render.
    struct Clock {
        start: Instant,
        frames: u64,
    }

    impl Clock {
        fn new() -> Self {
            Self { start: Instant::now(), frames: 0 }
        }

        /// The instant `secs` after the start.
        fn at(&self, secs: f64) -> Instant {
            self.start + Duration::from_secs_f64(secs)
        }

        fn now(&self) -> Instant {
            self.at(self.frames as f64 / RATE as f64)
        }
    }

    /// A sound whose left channel holds its own frame index (as a ramp, up to 30 000), right
    /// channel negated.
    fn ramp(frames: usize) -> Arc<Pcm> {
        let samples = (0..frames).flat_map(|i| [(i % 30_000) as i16, -((i % 30_000) as i16)]).collect();
        Arc::new(Pcm::new(RATE, samples))
    }

    /// The clip is at `secs` now (at the clock's next sample).
    fn voice(c: &Clock, pcm: &Arc<Pcm>, secs: f64, rate: f64) -> Voice {
        Voice { id: 1, pcm: pcm.clone(), secs, at: c.now(), rate, gain: (1.0, 1.0), looping: true }
    }

    /// Renders `n` frames and returns the left channel as frame indices of the sound.
    fn left(m: &mut Mixer, c: &mut Clock, n: usize) -> Vec<f32> {
        let mut out = vec![0.0; n * 2];
        m.render(&mut out, c.now());
        c.frames += n as u64;
        out.chunks(2).map(|f| f[0] * 32768.0).collect()
    }

    #[test]
    fn plays_from_the_clip_position_after_fading_in() {
        let pcm = ramp(4000);
        let mut m = Mixer::new(RATE);
        let mut c = Clock::new();
        m.update(&[voice(&c, &pcm, 1.0, 1.0)]);
        let l = left(&mut m, &mut c, 100);
        // After the 5 ms fade-in, it's the ramp from frame 1000 on.
        assert!((l[50] - 1050.0).abs() < 1.0, "got {}", l[50]);
        assert!((l[99] - 1099.0).abs() < 1.0);
        assert!(l[0] < 0.3 * 1000.0, "fades in rather than starting at full volume");
    }

    #[test]
    fn speed_changes_how_fast_the_sound_plays() {
        let pcm = ramp(4000);
        let mut m = Mixer::new(RATE);
        let mut c = Clock::new();
        m.update(&[voice(&c, &pcm, 0.5, 2.0)]);
        let l = left(&mut m, &mut c, 100);
        assert!((l[60] - l[50] - 20.0).abs() < 0.5, "two frames of sound per output frame");
    }

    #[test]
    fn backwards_plays_in_reverse() {
        let pcm = ramp(4000);
        let mut m = Mixer::new(RATE);
        let mut c = Clock::new();
        m.update(&[voice(&c, &pcm, 2.0, -1.0)]);
        let l = left(&mut m, &mut c, 100);
        assert!(l[60] < l[50]);
        assert!((l[50] - 1950.0).abs() < 1.0);
    }

    #[test]
    fn jumps_cut_with_a_fade_instead_of_sliding() {
        let pcm = ramp(4000);
        let mut m = Mixer::new(RATE);
        let mut c = Clock::new();
        m.update(&[voice(&c, &pcm, 1.0, 1.0)]);
        left(&mut m, &mut c, 100);
        // The clip was retriggered: now at 3.0 s.
        m.update(&[voice(&c, &pcm, 3.0, 1.0)]);
        assert_eq!(m.active(), 2, "old position fades out, new one fades in");
        let l = left(&mut m, &mut c, 50);
        assert!((l[40] - 3040.0).abs() < 1.0, "got {}", l[40]);
        assert_eq!(m.active(), 1, "the old position is gone once silent");
    }

    #[test]
    fn small_drift_is_pulled_back_without_a_cut() {
        let pcm = ramp(40_000);
        let mut m = Mixer::new(RATE);
        let mut c = Clock::new();
        m.update(&[voice(&c, &pcm, 1.0, 1.0)]);
        left(&mut m, &mut c, 100); // Now at ~1.1 s.
        // The clip says 1.12 s: 20 ms ahead, under the jump threshold.
        m.update(&[voice(&c, &pcm, 1.12, 1.0)]);
        assert_eq!(m.active(), 1);
        let mut l = Vec::new();
        for k in 0..20 {
            m.update(&[voice(&c, &pcm, 1.12 + 0.1 * k as f64, 1.0)]);
            l = left(&mut m, &mut c, 100);
        }
        // After 2 s of output it should be at 1.12 + 2.0 s, within the dead zone.
        assert!((l[99] - 3119.0).abs() <= 9.0, "got {}", l[99]);
    }

    #[test]
    fn a_steady_clip_plays_at_exact_pitch_however_late_its_updates_arrive() {
        let pcm = ramp(20_000);
        let mut m = Mixer::new(RATE);
        let mut c = Clock::new();
        let mut steps = Vec::new();
        for k in 0..30u64 {
            // The frame loop measured the clip up to 60 ms before this buffer, by a varying amount.
            let late = ((k * 37) % 60) as f64 / 1000.0;
            let t = c.frames as f64 / RATE as f64 - late;
            let v = Voice { at: c.at(t), ..voice(&c, &pcm, 1.0 + t, 1.0) };
            m.update(&[v]);
            let l = left(&mut m, &mut c, 50);
            if k > 0 {
                steps.extend(l.windows(2).map(|w| w[1] - w[0]));
            }
        }
        assert!(steps.iter().all(|d| (d - 1.0).abs() < 1e-3), "speed never wavers");
    }

    #[test]
    fn loops_wrap_without_a_cut() {
        let pcm = ramp(1000);
        let mut m = Mixer::new(RATE);
        let mut c = Clock::new();
        m.update(&[voice(&c, &pcm, 0.95, 1.0)]);
        left(&mut m, &mut c, 40);
        // The clip wrapped round: 0.01 s into the next pass is 6 ms from 0.995.
        m.update(&[voice(&c, &pcm, 0.001, 1.0)]);
        assert_eq!(m.active(), 1, "a wrap is continuous, not a jump");
        let l = left(&mut m, &mut c, 20);
        assert!(l[10] < 50.0, "playing from the start again, got {}", l[10]);
    }

    #[test]
    fn paused_and_dropped_voices_go_silent() {
        let pcm = ramp(4000);
        let mut m = Mixer::new(RATE);
        let mut c = Clock::new();
        m.update(&[voice(&c, &pcm, 1.0, 1.0)]);
        left(&mut m, &mut c, 50);
        m.update(&[voice(&c, &pcm, 1.05, 0.0)]);
        let l = left(&mut m, &mut c, 50);
        assert!(l[49].abs() < 1.0, "paused is silent");
        m.update(&[]);
        left(&mut m, &mut c, 50);
        assert_eq!(m.active(), 0);
    }

    #[test]
    fn pan_is_a_balance() {
        assert_eq!(pan_gains(1.0, 0.0), (1.0, 1.0));
        assert_eq!(pan_gains(0.5, -1.0), (0.5, 0.0));
        assert_eq!(pan_gains(1.0, 0.5), (0.5, 1.0));
    }
}
