//! Parameter modulation: audio bands and tempo-synced shapes driving normalised parameters.

use serde::{Deserialize, Serialize};

/// Number of audio bands a parameter can follow (bass, low mid, high mid, treble).
pub const BAND_COUNT: usize = 4;

/// Beat lengths a tempo-synced modulator can cycle over, in beats.
pub const MOD_RATES: [f32; 9] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];

/// Live inputs that modulators read, sampled once per frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ModInputs {
    /// Beat position from the tempo clock (or Ableton Link).
    pub beat: f64,
    /// Audio band levels, normalised 0..1.
    pub bands: [f32; BAND_COUNT],
    /// Hits, presence and clock of each band.
    pub band_signals: [AudioSignal; BAND_COUNT],
    /// The same for the whole signal.
    pub overall: AudioSignal,
    /// Beat the clip being drawn was launched on, for tempo shapes that restart on launch.
    /// Zero outside a clip.
    pub launch_beat: f64,
    /// Narrow bands, kick, onset, spectral shape, notes and key.
    pub detail: AudioDetail,
}

/// Number of narrow audio bands (sub bass, bass, low mid, mid, upper mid, presence,
/// brilliance).
pub const FINE_BAND_COUNT: usize = 7;

/// The finer view of the audio, for mapping sources and shaders. Bands, kick, onset and flux
/// are already scaled by the composition's Reactivity; the rest describes the sound's
/// colour and pitch and is not.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioDetail {
    /// Narrow band levels, 0..1: 20–60 Hz, 60–250, 250–500, 500–2k, 2–4k, 4–6k, 6–20k.
    pub bands: [f32; FINE_BAND_COUNT],
    /// 0..1 spike on kick drums (not on bass notes).
    pub kick: f32,
    /// 0..1 spike when any new sound starts, whatever its level.
    pub onset: f32,
    /// How fast the sound is changing, 0..1.
    pub flux: f32,
    /// Spectral centroid on a log scale from 40 Hz to 18 kHz, 0..1.
    pub brightness: f32,
    /// 0 for a pure tone, towards 1 for noise.
    pub noisiness: f32,
    /// Frequency below which 85% of the power lies, on the brightness scale.
    pub rolloff: f32,
    /// Spread around the centroid, 0..1.
    pub bandwidth: f32,
    /// Zero-crossing rate on the brightness scale: low for bass and tones, high for hiss.
    pub zcr: f32,
    /// 0..1, rising over the seconds of a riser before a drop.
    pub buildup: f32,
    /// 1 on the frame a drop lands, else 0.
    pub drop: f32,
    /// 1 when a drop lands, falling back over about a second: the drop as something to map.
    pub impact: f32,
    /// Strength of each pitch class from C, 0..1.
    pub chroma: [f32; 12],
    /// The strongest pitch class lately, 0 = C.
    pub note: u8,
    /// The detected key, once there is one.
    pub key: Option<MusicalKey>,
    /// 0..1: how well the music fits that key.
    pub key_confidence: f32,
}

/// A musical key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MusicalKey {
    /// Pitch class of the tonic, 0 = C.
    pub tonic: u8,
    pub minor: bool,
}

/// Camelot numbers of the major keys by tonic pitch class (C is 8B).
const CAMELOT_MAJOR: [u8; 12] = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];
const PITCH_NAMES: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];

/// A pitch class (0 = C) as a place on the circle of fifths, 0..1: the Camelot number of its
/// major key, so notes a fifth apart are a twelfth apart. The scale of
/// [`crate::opendj::key_value`].
pub fn fifths_value(pitch_class: u8) -> f32 {
    (CAMELOT_MAJOR[pitch_class as usize % 12] - 1) as f32 / 12.0
}

impl MusicalKey {
    /// Camelot number, 1–12. A minor key shares its relative major's number.
    pub fn camelot(self) -> u8 {
        CAMELOT_MAJOR[(self.tonic as usize + if self.minor { 3 } else { 0 }) % 12]
    }

    /// Place on the Camelot wheel as 0..1 (1A and 1B at 0, 12A and 12B at 11/12).
    pub fn value(self) -> f32 {
        (self.camelot() - 1) as f32 / 12.0
    }

    /// "A minor · 8A".
    pub fn label(self) -> String {
        let (mode, letter) = if self.minor { ("minor", 'A') } else { ("major", 'B') };
        format!("{} {mode} · {}{letter}", PITCH_NAMES[self.tonic as usize % 12], self.camelot())
    }
}

/// What a band (or the whole signal) is doing, like Synesthesia's `syn_*Level`, `syn_*Hits`,
/// `syn_*Presence` and `syn_*Time`. Already scaled by the composition's Reactivity.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioSignal {
    /// 0..1.
    pub level: f32,
    /// 0..1 spike on transients.
    pub hits: f32,
    /// 0..1, slow: high while the band is strong in the song.
    pub presence: f32,
    /// Seconds that run faster while the band is loud.
    pub clock: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModSource {
    #[default]
    Off,
    Bass,
    LowMid,
    HighMid,
    Treble,
    Level,
    BassHits,
    LowMidHits,
    HighMidHits,
    TrebleHits,
    Hits,
    Kick,
    Onset,
    Buildup,
    Drop,
    SubBass,
    Air,
    Brightness,
    Note,
    Key,
    Sine,
    Saw,
    RampDown,
    Triangle,
    Square,
    Pulse,
    Random,
    SmoothRandom,
    NoiseLoop,
}

impl ModSource {
    /// In menu order: audio levels, audio hits, audio detail (from [`ModSource::FIRST_DETAIL`]),
    /// then tempo shapes (from [`ModSource::FIRST_TEMPO`]).
    pub const ALL: [ModSource; 29] = [
        ModSource::Off,
        ModSource::Bass,
        ModSource::LowMid,
        ModSource::HighMid,
        ModSource::Treble,
        ModSource::Level,
        ModSource::BassHits,
        ModSource::LowMidHits,
        ModSource::HighMidHits,
        ModSource::TrebleHits,
        ModSource::Hits,
        ModSource::Kick,
        ModSource::Onset,
        ModSource::Buildup,
        ModSource::Drop,
        ModSource::SubBass,
        ModSource::Air,
        ModSource::Brightness,
        ModSource::Note,
        ModSource::Key,
        ModSource::Sine,
        ModSource::Saw,
        ModSource::RampDown,
        ModSource::Triangle,
        ModSource::Square,
        ModSource::Pulse,
        ModSource::Random,
        ModSource::SmoothRandom,
        ModSource::NoiseLoop,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ModSource::Off => "Off",
            ModSource::Bass => "Bass",
            ModSource::LowMid => "Low mid",
            ModSource::HighMid => "High mid",
            ModSource::Treble => "Treble",
            ModSource::Level => "Level",
            ModSource::BassHits => "Bass hits",
            ModSource::LowMidHits => "Low mid hits",
            ModSource::HighMidHits => "High mid hits",
            ModSource::TrebleHits => "Treble hits",
            ModSource::Hits => "Hits",
            ModSource::Kick => "Kick",
            ModSource::Onset => "Onset",
            ModSource::Buildup => "Build-up",
            ModSource::Drop => "Drop",
            ModSource::SubBass => "Sub bass",
            ModSource::Air => "Air",
            ModSource::Brightness => "Brightness",
            ModSource::Note => "Note",
            ModSource::Key => "Key",
            ModSource::Sine => "Sine",
            ModSource::Saw => "Saw",
            ModSource::Square => "Square",
            ModSource::Pulse => "Pulse",
            ModSource::RampDown => "Ramp down",
            ModSource::Triangle => "Triangle",
            ModSource::Random => "Random",
            ModSource::SmoothRandom => "Smooth random",
            ModSource::NoiseLoop => "Noise loop",
        }
    }

    /// Index in [`ModSource::ALL`] of the first audio detail source (Kick, Onset, …).
    pub const FIRST_DETAIL: usize = 11;

    /// Index in [`ModSource::ALL`] of the first tempo shape; everything before it except Off
    /// follows the audio.
    pub const FIRST_TEMPO: usize = 20;

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap()
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }

    /// The audio band this source follows, if it is an audio source.
    pub fn band(self) -> Option<usize> {
        match self {
            ModSource::Bass => Some(0),
            ModSource::LowMid => Some(1),
            ModSource::HighMid => Some(2),
            ModSource::Treble => Some(3),
            _ => None,
        }
    }

    /// True for the shapes that cycle with the tempo.
    pub fn is_beat(self) -> bool {
        self.index() >= Self::FIRST_TEMPO
    }

    /// True for the shapes that pick random values, which need a seed.
    pub fn is_random(self) -> bool {
        matches!(self, ModSource::Random | ModSource::SmoothRandom | ModSource::NoiseLoop)
    }
}

/// How a parameter follows a live input: `value = base + amount × signal`, clamped to 0..1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modulation {
    pub source: ModSource,
    /// −1..1. Negative amounts push the value down as the signal rises.
    pub amount: f32,
    /// Cycle length in beats for tempo-synced shapes.
    pub beats: f32,
    /// Offset into the cycle for tempo shapes, 0..1.
    pub phase: f32,
    /// Tempo shapes on a clip start their cycle when the clip is launched, not on the
    /// global beat.
    pub restart: bool,
    /// Varies Random and Smooth random, so two mappings don't move together.
    pub seed: u32,
}

impl Default for Modulation {
    fn default() -> Self {
        Self { source: ModSource::Off, amount: 1.0, beats: 1.0, phase: 0.0, restart: false, seed: 0 }
    }
}

impl Modulation {
    pub fn is_active(&self) -> bool {
        self.source != ModSource::Off
    }

    /// The raw 0..1 signal of the source.
    pub fn signal(&self, inputs: &ModInputs) -> f32 {
        if let Some(band) = self.source.band() {
            return inputs.bands[band].clamp(0.0, 1.0);
        }
        let hits = |b: usize| inputs.band_signals[b].hits.clamp(0.0, 1.0);
        match self.source {
            ModSource::Level => return inputs.overall.level.clamp(0.0, 1.0),
            ModSource::BassHits => return hits(0),
            ModSource::LowMidHits => return hits(1),
            ModSource::HighMidHits => return hits(2),
            ModSource::TrebleHits => return hits(3),
            ModSource::Hits => return inputs.overall.hits.clamp(0.0, 1.0),
            ModSource::Kick => return inputs.detail.kick.clamp(0.0, 1.0),
            ModSource::Onset => return inputs.detail.onset.clamp(0.0, 1.0),
            ModSource::Buildup => return inputs.detail.buildup.clamp(0.0, 1.0),
            ModSource::Drop => return inputs.detail.impact.clamp(0.0, 1.0),
            ModSource::SubBass => return inputs.detail.bands[0].clamp(0.0, 1.0),
            ModSource::Air => return inputs.detail.bands[FINE_BAND_COUNT - 1].clamp(0.0, 1.0),
            ModSource::Brightness => return inputs.detail.brightness.clamp(0.0, 1.0),
            ModSource::Note => return fifths_value(inputs.detail.note),
            // No key yet reads as the note, so a hue has somewhere to start.
            ModSource::Key => return inputs.detail.key.map_or(fifths_value(inputs.detail.note), MusicalKey::value),
            _ => {}
        }
        let beat = if self.restart { inputs.beat - inputs.launch_beat } else { inputs.beat };
        let x = beat / self.beats.max(0.0625) as f64 + self.phase as f64;
        let cycle = x.floor();
        let phase = (x - cycle) as f32;
        let random = |c: f64| random_unit(self.seed, c as i64);
        match self.source {
            ModSource::Sine => 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos(),
            ModSource::Saw => phase,
            ModSource::RampDown => 1.0 - phase,
            ModSource::Triangle => 1.0 - (2.0 * phase - 1.0).abs(),
            ModSource::Square => (phase < 0.5) as u8 as f32,
            ModSource::Pulse => (1.0 - phase).powi(4),
            ModSource::Random => random(cycle),
            ModSource::SmoothRandom => {
                let t = phase * phase * (3.0 - 2.0 * phase);
                random(cycle - 1.0) + (random(cycle) - random(cycle - 1.0)) * t
            }
            ModSource::NoiseLoop => noise_loop(self.seed, phase),
            _ => 0.0,
        }
    }

    /// Applies the modulation to a normalised base value.
    pub fn apply(&self, base: f32, inputs: &ModInputs) -> f32 {
        if !self.is_active() {
            return base;
        }
        (base + self.amount * self.signal(inputs)).clamp(0.0, 1.0)
    }

    /// Like [`Modulation::apply`], but wraps around 0..1 instead of clamping (angles, hues).
    pub fn apply_wrapped(&self, base: f32, inputs: &ModInputs) -> f32 {
        if !self.is_active() {
            return base;
        }
        (base + self.amount * self.signal(inputs)).rem_euclid(1.0)
    }

    /// Index into [`MOD_RATES`] closest to this modulation's cycle length.
    pub fn rate_index(&self) -> usize {
        MOD_RATES
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - self.beats).abs().total_cmp(&(b.1 - self.beats).abs()))
            .map(|(i, _)| i)
            .unwrap_or(2)
    }
}

/// A normalised 0..1 parameter with an optional modulator.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Param {
    pub value: f32,
    #[serde(default)]
    pub modulation: Modulation,
}

impl Param {
    pub fn new(value: f32) -> Self {
        Self { value, modulation: Modulation::default() }
    }

    pub fn eval(&self, inputs: &ModInputs) -> f32 {
        self.modulation.apply(self.value, inputs)
    }

    /// Evaluates a parameter that wraps around (angles, hues).
    pub fn eval_wrapped(&self, inputs: &ModInputs) -> f32 {
        self.modulation.apply_wrapped(self.value, inputs)
    }
}

/// A repeatable random value in 0..1 for cycle `n` (SplitMix64).
fn random_unit(seed: u32, n: i64) -> f32 {
    let mut z = ((seed as u64) << 32 ^ n as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

/// Smooth noise that repeats exactly as `phase` goes 0..1: a walk once around a circle in a
/// 2D noise field, as HYPE Processing's HNoiseLoop does. The seed picks the circle's place.
fn noise_loop(seed: u32, phase: f32) -> f32 {
    /// Larger circles cross more of the field, so the loop wobbles more often.
    const RADIUS: f32 = 1.25;
    let angle = phase * std::f32::consts::TAU;
    let (x, y) = (RADIUS * angle.cos(), RADIUS * angle.sin());
    // Two octaves; the centre sits away from the lattice origin so no seed is symmetric.
    let n = (value_noise(seed, x + 7.3, y + 3.1) * 2.0 + value_noise(seed ^ 0x5bd1_e995, x * 2.0 + 1.7, y * 2.0 + 9.2))
        / 3.0;
    // Value noise bunches around the middle; stretch it to use the range.
    (0.5 + (n - 0.5) * 2.2).clamp(0.0, 1.0)
}

/// 2D value noise in 0..1, smooth across lattice cells.
fn value_noise(seed: u32, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (tx, ty) = (fade(x - x0), fade(y - y0));
    let corner = |dx: i64, dy: i64| random_unit(seed, (x0 as i64 + dx) * 0x1_0001 + (y0 as i64 + dy) * 0x9e37);
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * tx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * tx;
    top + (bottom - top) * ty
}

/// Keeps the beat position continuous when the tempo changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeatClock {
    bpm: f32,
    anchor_time: f64,
    anchor_beat: f64,
}

impl BeatClock {
    pub fn new(bpm: f32) -> Self {
        Self { bpm, anchor_time: 0.0, anchor_beat: 0.0 }
    }

    pub fn bpm(&self) -> f32 {
        self.bpm
    }

    pub fn beat_at(&self, now: f64) -> f64 {
        self.anchor_beat + crate::beats(now - self.anchor_time, self.bpm)
    }

    /// Changes tempo at `now` without jumping the beat position.
    pub fn set_bpm(&mut self, now: f64, bpm: f32) {
        if bpm != self.bpm {
            self.anchor_beat = self.beat_at(now);
            self.anchor_time = now;
            self.bpm = bpm;
        }
    }

    /// Adopts an external beat position and tempo (e.g. from Ableton Link).
    pub fn sync(&mut self, now: f64, beat: f64, bpm: f32) {
        self.anchor_time = now;
        self.anchor_beat = beat;
        self.bpm = bpm;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(beat: f64, bands: [f32; BAND_COUNT]) -> ModInputs {
        ModInputs { beat, bands, ..Default::default() }
    }

    #[test]
    fn hits_and_level_sources() {
        let mut i = inputs(0.0, [0.0; 4]);
        i.band_signals[2].hits = 0.7;
        i.overall = AudioSignal { level: 0.4, hits: 0.9, ..Default::default() };
        let m = |source| Modulation { source, amount: 1.0, beats: 1.0, ..Default::default() };
        assert!((m(ModSource::HighMidHits).signal(&i) - 0.7).abs() < 1e-6);
        assert_eq!(m(ModSource::BassHits).signal(&i), 0.0);
        assert!((m(ModSource::Hits).signal(&i) - 0.9).abs() < 1e-6);
        assert!((m(ModSource::Level).signal(&i) - 0.4).abs() < 1e-6);
        assert_eq!(ModSource::ALL[ModSource::FIRST_TEMPO], ModSource::Sine);
        assert!(ModSource::ALL[..ModSource::FIRST_TEMPO].iter().all(|s| !s.is_beat()));
        let json = serde_json::to_string(&m(ModSource::BassHits)).unwrap();
        assert!(json.contains("\"bass_hits\""), "{json}");
    }

    #[test]
    fn detail_sources() {
        let mut i = inputs(0.0, [0.0; 4]);
        i.detail = AudioDetail {
            bands: [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7],
            kick: 0.9,
            onset: 0.8,
            brightness: 0.35,
            note: 9,
            ..Default::default()
        };
        let at = |source, i: &ModInputs| Modulation { source, ..Default::default() }.signal(i);
        assert_eq!(at(ModSource::Kick, &i), 0.9);
        assert_eq!(at(ModSource::Onset, &i), 0.8);
        i.detail.buildup = 0.6;
        i.detail.impact = 0.4;
        assert_eq!(at(ModSource::Buildup, &i), 0.6);
        assert_eq!(at(ModSource::Drop, &i), 0.4);
        assert!(serde_json::to_string(&ModSource::Buildup).unwrap().contains("buildup"));
        assert_eq!(at(ModSource::SubBass, &i), 0.1);
        assert_eq!(at(ModSource::Air, &i), 0.7);
        assert_eq!(at(ModSource::Brightness, &i), 0.35);
        // A is 11B: ten twelfths round the wheel. With no key yet, Key follows the note.
        assert!((at(ModSource::Note, &i) - 10.0 / 12.0).abs() < 1e-6);
        assert_eq!(at(ModSource::Key, &i), at(ModSource::Note, &i));
        // A minor is 8A, as openDJ reports it; its relative major reads the same.
        i.detail.key = Some(MusicalKey { tonic: 9, minor: true });
        assert!((at(ModSource::Key, &i) - 7.0 / 12.0).abs() < 1e-6);
        assert_eq!(Some(at(ModSource::Key, &i)), crate::opendj::key_value("Am"));
        i.detail.key = Some(MusicalKey { tonic: 0, minor: false });
        assert_eq!(Some(at(ModSource::Key, &i)), crate::opendj::key_value("8B"));
        // Every key agrees with the openDJ scale, and a fifth up is one step round.
        for tonic in 0..12u8 {
            for minor in [false, true] {
                let key = MusicalKey { tonic, minor };
                let name = format!(
                    "{}{}",
                    ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"][tonic as usize],
                    if minor { "m" } else { "" }
                );
                assert_eq!(crate::opendj::camelot(&name), Some((key.camelot(), minor)), "{name}");
                let fifth = MusicalKey { tonic: (tonic + 7) % 12, minor };
                assert_eq!(fifth.camelot(), key.camelot() % 12 + 1);
            }
        }
        assert_eq!(MusicalKey { tonic: 9, minor: true }.label(), "A minor · 8A");
        assert_eq!(MusicalKey { tonic: 3, minor: false }.label(), "E♭ major · 5B");

        assert_eq!(ModSource::ALL[ModSource::FIRST_DETAIL], ModSource::Kick);
        assert_eq!(ModSource::ALL[ModSource::FIRST_TEMPO], ModSource::Sine);
        for (i, s) in ModSource::ALL.iter().enumerate() {
            assert_eq!(s.index(), i);
            assert_eq!(s.is_beat(), i >= ModSource::FIRST_TEMPO);
        }
        let json = serde_json::to_string(&Modulation { source: ModSource::SubBass, ..Default::default() }).unwrap();
        assert!(json.contains("\"sub_bass\""), "{json}");
    }

    #[test]
    fn off_leaves_the_value_alone() {
        let m = Modulation::default();
        assert_eq!(m.apply(0.3, &inputs(0.7, [1.0; 4])), 0.3);
    }

    #[test]
    fn audio_band_adds_scaled_level_and_clamps() {
        let m = Modulation { source: ModSource::HighMid, amount: 0.5, beats: 1.0, ..Default::default() };
        let i = inputs(0.0, [0.0, 0.0, 0.8, 0.0]);
        assert!((m.apply(0.2, &i) - 0.6).abs() < 1e-6);
        assert_eq!(m.apply(0.9, &i), 1.0);
        let neg = Modulation { amount: -1.0, ..m };
        assert_eq!(neg.apply(0.5, &i), 0.0);
    }

    #[test]
    fn beat_shapes_follow_the_phase() {
        let saw = Modulation { source: ModSource::Saw, amount: 1.0, beats: 2.0, ..Default::default() };
        assert!((saw.signal(&inputs(1.0, [0.0; 4])) - 0.5).abs() < 1e-6);
        assert!((saw.signal(&inputs(3.0, [0.0; 4])) - 0.5).abs() < 1e-6);
        let sine = Modulation { source: ModSource::Sine, ..saw };
        assert!(sine.signal(&inputs(0.0, [0.0; 4])).abs() < 1e-6);
        assert!((sine.signal(&inputs(1.0, [0.0; 4])) - 1.0).abs() < 1e-6);
        let square = Modulation { source: ModSource::Square, beats: 1.0, ..saw };
        assert_eq!(square.signal(&inputs(0.25, [0.0; 4])), 1.0);
        assert_eq!(square.signal(&inputs(0.75, [0.0; 4])), 0.0);
        let pulse = Modulation { source: ModSource::Pulse, beats: 1.0, ..saw };
        assert_eq!(pulse.signal(&inputs(4.0, [0.0; 4])), 1.0);
        assert!(pulse.signal(&inputs(4.5, [0.0; 4])) < 0.1);
    }

    #[test]
    fn new_tempo_shapes() {
        let at =
            |source, beat: f64| Modulation { source, beats: 1.0, ..Default::default() }.signal(&inputs(beat, [0.0; 4]));
        assert!((at(ModSource::RampDown, 0.25) - 0.75).abs() < 1e-6);
        assert!((at(ModSource::Triangle, 0.5) - 1.0).abs() < 1e-6);
        assert!((at(ModSource::Triangle, 0.25) - 0.5).abs() < 1e-6);
        assert!(at(ModSource::Triangle, 0.0).abs() < 1e-6);
        // Random holds through a cycle and changes between cycles.
        let r = |beat| at(ModSource::Random, beat);
        assert_eq!(r(3.1), r(3.9));
        assert_ne!(r(3.5), r(4.5));
        assert!((0.0..1.0).contains(&r(7.5)));
        // Smooth random starts each cycle where the last one ended.
        let s = |beat| at(ModSource::SmoothRandom, beat);
        assert!((s(5.0) - s(4.999_999)).abs() < 1e-3);
        assert!((s(5.0) - r(4.5)).abs() < 1e-6);
        // Seeds differ.
        let seeded = Modulation { source: ModSource::Random, seed: 7, ..Default::default() };
        assert_ne!(seeded.signal(&inputs(2.5, [0.0; 4])), r(2.5));
        assert!(ModSource::ALL[ModSource::FIRST_TEMPO..].iter().all(|s| s.is_beat()));
    }

    #[test]
    fn noise_loop_repeats_and_never_jumps() {
        let m = |seed| Modulation { source: ModSource::NoiseLoop, beats: 4.0, seed, ..Default::default() };
        let at = |seed, beat: f64| m(seed).signal(&inputs(beat, [0.0; 4]));
        let (mut lo, mut hi, mut max_step) = (1.0f32, 0.0f32, 0.0f32);
        for seed in [1, 7, 12345] {
            let mut prev = at(seed, 0.0);
            // Two cycles in steps of 1/240 beat (a frame at 60 fps and 15 BPM).
            for i in 1..=1920 {
                let beat = i as f64 / 240.0;
                let v = at(seed, beat);
                assert!((0.0..=1.0).contains(&v));
                max_step = max_step.max((v - prev).abs());
                assert!((v - at(seed, beat + 4.0)).abs() < 1e-4, "repeats every cycle");
                (lo, hi, prev) = (lo.min(v), hi.max(v), v);
            }
        }
        assert!(max_step < 0.03, "no jump, also where the cycle wraps: {max_step}");
        assert!(hi - lo > 0.6, "uses most of the range: {lo}..{hi}");
        assert!((at(1, 1.0) - at(7, 1.0)).abs() > 1e-3, "seeds differ");
        assert!(ModSource::NoiseLoop.is_beat() && ModSource::NoiseLoop.is_random());
        let json = serde_json::to_string(&m(3)).unwrap();
        assert!(json.contains("\"noise_loop\""), "{json}");
        assert_eq!(serde_json::from_str::<Modulation>(&json).unwrap(), m(3));
    }

    #[test]
    fn phase_offsets_the_cycle() {
        let a = Modulation { source: ModSource::Sine, beats: 2.0, ..Default::default() };
        let b = Modulation { phase: 0.5, ..a };
        let i = inputs(1.0, [0.0; 4]);
        assert!((a.signal(&i) - 1.0).abs() < 1e-6);
        assert!(b.signal(&i).abs() < 1e-6);
    }

    #[test]
    fn restart_counts_from_the_launch() {
        let m = Modulation { source: ModSource::Saw, beats: 4.0, restart: true, ..Default::default() };
        let i = ModInputs { beat: 10.0, launch_beat: 9.0, ..Default::default() };
        assert!((m.signal(&i) - 0.25).abs() < 1e-6);
        let global = Modulation { restart: false, ..m };
        assert!((global.signal(&i) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn rate_index_snaps_to_nearest() {
        assert_eq!(Modulation { beats: 1.0, ..Default::default() }.rate_index(), 2);
        assert_eq!(Modulation { beats: 3.5, ..Default::default() }.rate_index(), 4);
    }

    #[test]
    fn beat_clock_is_continuous_across_tempo_changes() {
        let mut c = BeatClock::new(120.0);
        assert_eq!(c.beat_at(1.0), 2.0);
        c.set_bpm(1.0, 60.0);
        assert_eq!(c.beat_at(1.0), 2.0);
        assert_eq!(c.beat_at(2.0), 3.0);
        c.sync(5.0, 100.0, 120.0);
        assert_eq!(c.beat_at(5.5), 101.0);
    }

    #[test]
    fn modulation_defaults_when_missing_from_json() {
        let p: Param = serde_json::from_str(r#"{"value":0.25}"#).unwrap();
        assert_eq!(p, Param::new(0.25));
        let m: Modulation = serde_json::from_str(r#"{"source":"bass"}"#).unwrap();
        assert_eq!(m.amount, 1.0);
    }
}
