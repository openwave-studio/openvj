//! Song structure: build-up and drop.
//!
//! Ported from [fosfora](https://github.com/kevinraymond/fosfora)'s `audio/structure.rs`
//! (commit 96497a6, MIT or Apache-2.0, © Kevin Raymond) with its constants, so that
//! fosfora's shaders see what they were written for. fosfora's section-change value lives
//! in the same file and is left out: it needs MFCCs, which openVJ doesn't compute.
//!
//! - **Build-up** is a logistic mix of four signs of a riser: loudness rising (momentary
//!   above short-term), the sound brightening (centroid above its 8 s average), onsets
//!   getting denser (their 1 s average above the 8 s one) and the sub bass being pulled out
//!   (below its 8 s average). fosfora measured it to separate the 8 s before a drop from
//!   ordinary music well (AUC .93).
//! - **Drop** fires when build-up has stayed high for 3 s and then loudness jumps while the
//!   sub bass returns, near the loudest the music has been lately; 16 s must pass before the
//!   next. fosfora's own figures for it are modest (about a quarter of hand-labelled drops
//!   found, about a quarter of its firings right), and its notes say the thresholds are not
//!   what limits it.
//!
//! The levels it reads are the ones fosfora reads before its normaliser. fosfora gets its
//! audio from the system at a known level; openVJ's input can have any gain, so
//! [`crate::detail`] shifts loudness and sub bass to a reference level first.
//!
//! The heavy part runs ten times a second, whatever the hop rate. Tuned for electronic music.

use std::collections::VecDeque;

const TICK_HZ: f32 = 10.0;
/// The long average that rises are measured against, in seconds.
const SLOPE_SECONDS: f32 = 8.0;
/// The short onset-density average, in seconds.
const ONSET_FAST_SECONDS: f32 = 1.0;
/// How fast the remembered sub bass peak (what a drop must return to) falls, in seconds.
const SUBBASS_REF_SECONDS: f32 = 10.0;
/// Smoothing of build-up, in seconds.
const BUILD_TAU: f32 = 0.5;
/// These bring the centroid and onset rises to about 0..1.
const CENTROID_RISE_GAIN: f32 = 6.0;
const ONSET_RISE_GAIN: f32 = 4.0;
/// Build-up is `σ(BIAS + Σ weight · sign)`, each sign 0..1.
const BUILD_BIAS: f32 = -2.2;
const BUILD_W_LOUD: f32 = 2.2;
const BUILD_W_CENTROID: f32 = 1.4;
const BUILD_W_ONSET: f32 = 1.2;
const BUILD_W_SUBBASS: f32 = 1.6;

/// Build-up must stay above this…
const DROP_ARM_BUILDUP: f32 = 0.40;
/// …for this many seconds before a drop can fire. Dips drain the timer at twice the rate.
const DROP_ARM_SUSTAIN: f32 = 3.0;
/// The loudness jump is measured from the quietest moment of the last this many seconds.
const DROP_BASELINE_SECONDS: f32 = 1.5;
/// The jump that counts, on the 0..1 loudness scale (60 LU): about 3.6 LU.
const DROP_LOUD_JUMP: f32 = 0.06;
/// The sub bass must be back to this share of its remembered peak.
const DROP_SUBBASS_RETURN: f32 = 0.5;
/// No drop for this many seconds after one.
const DROP_REFRACTORY: f32 = 16.0;
/// A drop must land within this of the recent loudness ceiling (the 90th percentile over
/// [`DROP_CEILING_SECONDS`]), so a recovery from a dip or a crossfade isn't one.
const DROP_DIP_FLOOR: f32 = -0.05;
const DROP_CEILING_SECONDS: f32 = 30.0;

/// What the tracker reads each hop, as fosfora's features are before its normaliser.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct StructureInput {
    /// Momentary loudness, −60..0 LUFS as 0..1.
    pub loudness: f32,
    /// How far momentary loudness is above short-term, 0..1 (1 is 8 LU).
    pub loudness_trend: f32,
    /// Spectral centroid on the brightness scale, unsmoothed.
    pub centroid: f32,
    /// Sub bass (20–60 Hz) level, −60..0 dB as 0..1.
    pub sub_bass: f32,
    /// Onset strength against the strongest of the last seconds, held briefly, 0..1.
    pub onset: f32,
}

pub(crate) struct StructureTracker {
    onset_fast: f32,
    onset_slow: f32,
    centroid_slow: f32,
    subbass_slow: f32,
    subbass_ref: f32,
    buildup: f32,
    /// Seconds build-up has been high.
    high_duration: f32,
    /// Loudness at the last ticks, for the jump's baseline.
    loud_ring: VecDeque<f32>,
    /// The same over [`DROP_CEILING_SECONDS`], and a scratch copy to sort.
    ceiling_ring: VecDeque<f32>,
    ceiling_sorted: Vec<f32>,
    refractory_until: f64,
    last_time: Option<f64>,
    next_tick: f64,
}

impl StructureTracker {
    pub fn new() -> Self {
        let ceiling = (DROP_CEILING_SECONDS * TICK_HZ).round() as usize;
        Self {
            onset_fast: 0.0,
            onset_slow: 0.0,
            centroid_slow: 0.0,
            subbass_slow: 0.0,
            subbass_ref: 0.0,
            buildup: 0.0,
            high_duration: 0.0,
            loud_ring: VecDeque::with_capacity((DROP_BASELINE_SECONDS * TICK_HZ).round() as usize + 1),
            ceiling_ring: VecDeque::with_capacity(ceiling + 1),
            ceiling_sorted: Vec::with_capacity(ceiling + 1),
            refractory_until: 0.0,
            last_time: None,
            next_tick: f64::NEG_INFINITY,
        }
    }

    /// Build-up so far, 0..1 (it moves ten times a second).
    pub fn buildup(&self) -> f32 {
        self.buildup
    }

    /// Takes one hop at `time` seconds and returns whether a drop landed on it.
    pub fn process(&mut self, input: &StructureInput, time: f64) -> bool {
        let dt = self.last_time.map_or(1.0 / TICK_HZ, |last| (time - last).clamp(0.0, 0.1) as f32);
        self.last_time = Some(time);

        let fast = 1.0 - (-dt / ONSET_FAST_SECONDS).exp();
        let slow = 1.0 - (-dt / SLOPE_SECONDS).exp();
        self.onset_fast += (input.onset - self.onset_fast) * fast;
        self.onset_slow += (input.onset - self.onset_slow) * slow;
        self.centroid_slow += (input.centroid - self.centroid_slow) * slow;
        self.subbass_slow += (input.sub_bass - self.subbass_slow) * slow;
        self.subbass_ref = (self.subbass_ref * (-dt / SUBBASS_REF_SECONDS).exp()).max(input.sub_bass);

        // Ticks sit on a fixed grid, so there are ten a second at any hop length; after a
        // gap the grid starts again instead of catching up.
        let interval = 1.0 / f64::from(TICK_HZ);
        if time < self.next_tick {
            return false;
        }
        self.next_tick = if time - self.next_tick >= interval { time + interval } else { self.next_tick + interval };
        self.tick(input, time)
    }

    fn tick(&mut self, input: &StructureInput, time: f64) -> bool {
        let tick_dt = 1.0 / TICK_HZ;
        let loud = input.loudness_trend.clamp(0.0, 1.0);
        let brighter = ((input.centroid - self.centroid_slow) * CENTROID_RISE_GAIN).clamp(0.0, 1.0);
        let busier = ((self.onset_fast - self.onset_slow) * ONSET_RISE_GAIN).clamp(0.0, 1.0);
        let subbass_gone = if self.subbass_slow > 1e-6 {
            ((self.subbass_slow - input.sub_bass) / self.subbass_slow).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let x = BUILD_BIAS
            + BUILD_W_LOUD * loud
            + BUILD_W_CENTROID * brighter
            + BUILD_W_ONSET * busier
            + BUILD_W_SUBBASS * subbass_gone;
        let raw = 1.0 / (1.0 + (-x).exp());
        self.buildup += (raw - self.buildup) * (1.0 - (-tick_dt / BUILD_TAU).exp());

        if self.buildup > DROP_ARM_BUILDUP {
            self.high_duration += tick_dt;
        } else {
            self.high_duration = (self.high_duration - 2.0 * tick_dt).max(0.0);
        }

        let window = (DROP_BASELINE_SECONDS * TICK_HZ).round() as usize;
        if self.loud_ring.len() == window {
            self.loud_ring.pop_front();
        }
        self.loud_ring.push_back(input.loudness);
        let baseline = self.loud_ring.iter().copied().fold(f32::INFINITY, f32::min);
        let jump = input.loudness - baseline;
        let subbass_back = input.sub_bass > DROP_SUBBASS_RETURN * self.subbass_ref;

        if self.ceiling_ring.len() == (DROP_CEILING_SECONDS * TICK_HZ).round() as usize {
            self.ceiling_ring.pop_front();
        }
        self.ceiling_ring.push_back(input.loudness);
        self.ceiling_sorted.clear();
        self.ceiling_sorted.extend(self.ceiling_ring.iter().copied());
        self.ceiling_sorted.sort_by(f32::total_cmp);
        let ceiling = self.ceiling_sorted[((self.ceiling_sorted.len() - 1) as f32 * 0.9).round() as usize];
        let near_ceiling = input.loudness - ceiling >= DROP_DIP_FLOOR;

        let fired = self.high_duration >= DROP_ARM_SUSTAIN
            && time >= self.refractory_until
            && jump >= DROP_LOUD_JUMP
            && subbass_back
            && near_ceiling;
        if fired {
            self.refractory_until = time + f64::from(DROP_REFRACTORY);
            self.high_duration = 0.0;
        }
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOP: f64 = 512.0 / 48_000.0;

    /// Runs `secs` of `input(t)` and returns the drops' times.
    fn run(
        s: &mut StructureTracker,
        from: f64,
        secs: f64,
        input: impl Fn(f64) -> StructureInput,
        buildup: &mut Vec<f32>,
    ) -> Vec<f64> {
        let mut drops = Vec::new();
        let mut t = from;
        while t < from + secs {
            if s.process(&input(t), t) {
                drops.push(t);
            }
            buildup.push(s.buildup());
            t += HOP;
        }
        drops
    }

    fn groove(_: f64) -> StructureInput {
        StructureInput { loudness: 0.8, loudness_trend: 0.0, centroid: 0.5, sub_bass: 0.7, onset: 0.3 }
    }

    /// Eight seconds getting louder, brighter and busier with no sub bass.
    fn riser(from: f64) -> impl Fn(f64) -> StructureInput {
        move |t| {
            let x = ((t - from) / 8.0) as f32;
            StructureInput {
                loudness: 0.6 + 0.15 * x,
                loudness_trend: 0.3,
                centroid: 0.5 + 0.3 * x,
                sub_bass: 0.05,
                onset: 0.3 + 0.6 * x,
            }
        }
    }

    #[test]
    fn a_riser_builds_up_and_the_return_is_a_drop() {
        let mut s = StructureTracker::new();
        let mut b = Vec::new();
        assert!(run(&mut s, 0.0, 30.0, groove, &mut b).is_empty());
        // (The first seconds read high while the averages fill, as in fosfora.)
        assert!(b[b.len() * 3 / 4..].iter().all(|v| *v < 0.2), "steady music is no build-up: {:?}", b.last());
        b.clear();
        assert!(run(&mut s, 30.0, 8.0, riser(30.0), &mut b).is_empty());
        assert!(*b.last().unwrap() > 0.6, "build-up at the top of the riser: {:?}", b.last());
        let drops = run(&mut s, 38.0, 20.0, groove, &mut b);
        assert_eq!(drops.len(), 1, "{drops:?}");
        assert!(drops[0] - 38.0 < 0.3, "the drop lands as the beat returns: {drops:?}");
        assert!(*b.last().unwrap() < 0.2);
    }

    #[test]
    fn no_drop_without_a_build_up_or_too_soon_after_one() {
        let mut s = StructureTracker::new();
        let mut b = Vec::new();
        run(&mut s, 0.0, 20.0, groove, &mut b);
        // A cut and the beat coming back, with no riser: a jump, but nothing armed it.
        let cut = |_: f64| StructureInput { loudness: 0.5, centroid: 0.5, sub_bass: 0.7, ..Default::default() };
        run(&mut s, 20.0, 1.0, cut, &mut b);
        assert!(run(&mut s, 21.0, 10.0, groove, &mut b).is_empty());
        // Two risers eight seconds apart: the second return falls in the first's shadow.
        run(&mut s, 31.0, 8.0, riser(31.0), &mut b);
        assert_eq!(run(&mut s, 39.0, 0.5, groove, &mut b).len(), 1);
        run(&mut s, 39.5, 8.0, riser(39.5), &mut b);
        assert!(run(&mut s, 47.5, 5.0, groove, &mut b).is_empty());
        // A riser whose return is a quiet passage isn't a drop either.
        run(&mut s, 52.5, 10.0, groove, &mut b);
        run(&mut s, 62.5, 8.0, riser(62.5), &mut b);
        let quiet = |_: f64| StructureInput { loudness: 0.55, centroid: 0.5, sub_bass: 0.7, onset: 0.3, ..groove(0.0) };
        assert!(run(&mut s, 70.5, 5.0, quiet, &mut b).is_empty());
    }
}
