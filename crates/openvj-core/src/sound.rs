//! Clip sound: which clips should be heard now, where they are and how loud.
//!
//! Follows Resolume's Audio Tracks: a clip's sound has its own volume and pan, each layer
//! and the composition a volume, and the sound fades with the layer's transitions. Bypass,
//! solo and the A/B crossfader apply to sound as they do to the picture; the layer's
//! opacity fader doesn't.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Clip, ClipId, ClipSource, Composition, ModInputs, PlayMode, Playing};

/// Range of the volume controls in dB, as on Resolume's Audio Track faders. The bottom of
/// the range is silence.
pub const MIN_DB: f32 = -48.0;
pub const MAX_DB: f32 = 12.0;

/// A clip's sound settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClipAudio {
    /// Volume in dB, [`MIN_DB`]..[`MAX_DB`].
    #[serde(default)]
    pub volume_db: f32,
    /// −1 (left) … +1 (right).
    #[serde(default)]
    pub pan: f32,
    /// A separate file to take the sound from instead of the video's own track, as in
    /// Resolume's AV clips (a .wav next to the .mov).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
}

/// Decibels to a linear gain; [`MIN_DB`] and below is silence.
pub fn db_gain(db: f32) -> f32 {
    if db <= MIN_DB { 0.0 } else { 10f32.powf(db / 20.0) }
}

/// One clip that should be heard now.
#[derive(Debug, Clone, PartialEq)]
pub struct Sounding {
    pub clip_id: ClipId,
    pub layer: usize,
    /// Where the sound comes from: the clip's audio file, else its video.
    pub path: PathBuf,
    /// Position in seconds into the file.
    pub secs: f64,
    /// Seconds of file per second of wall time (negative when playing backwards).
    pub rate: f64,
    /// Linear gain: clip and layer volume, transition weight, Piano velocity, crossfader.
    pub gain: f32,
    pub pan: f32,
    /// The clip loops, so its position wraps round the end.
    pub looping: bool,
}

/// Time step used to measure how fast a clip's position moves.
const RATE_STEP: f64 = 0.01;

impl Composition {
    /// Every video clip that should be heard at `now` / `beat`, with its position, speed and
    /// gain. The composition's own volume isn't included; see [`Composition::volume_db`].
    pub fn sounding(&self, now: f64, beat: f64, inputs: &ModInputs) -> Vec<Sounding> {
        let beats_per_sec = self.bpm.max(1.0) as f64 / 60.0;
        let mut out = Vec::new();
        for (li, layer) in self.visible_layers() {
            let Some(frame) = layer.frame(now, beat) else { continue };
            let layer_gain = db_gain(layer.volume_db) * self.crossfader.gain(layer.crossfade, inputs);
            if layer_gain <= 0.0 {
                continue;
            }
            // The transition's weights, so sound fades the way the picture does.
            let incoming = layer.active.map(|p| (p, frame.weights.1));
            let outgoing = layer.fade.and_then(|f| f.from).map(|p| (p, frame.weights.0));
            for (p, weight) in incoming.into_iter().chain(outgoing) {
                let Some(clip) = layer.clip_by_id(p.clip_id) else { continue };
                let ClipSource::Video { path } = &clip.source else { continue };
                let gain = db_gain(clip.audio.volume_db) * layer_gain * weight * p.gain;
                if gain <= 0.0 {
                    continue;
                }
                let (secs, rate) = position_and_rate(&p, clip, now, beat, beats_per_sec);
                out.push(Sounding {
                    clip_id: clip.id,
                    layer: li,
                    path: clip.audio.file.clone().unwrap_or_else(|| path.clone()),
                    secs,
                    rate,
                    gain,
                    pan: clip.audio.pan,
                    // With In or Out points the loop jumps inside the file instead of wrapping.
                    looping: clip.play_mode == PlayMode::Loop && clip.in_secs.is_none() && clip.out_secs.is_none(),
                });
            }
        }
        out
    }
}

/// Where `p` is in `clip` now, and how fast that moves. The rate is measured over a short
/// step ahead, or behind when the step ahead jumps (the loop wraps round, or out point
/// back to in point) while the step behind doesn't. Right after a launch there is no step
/// behind, and right after a jump the step behind spans it, so the step ahead is used.
fn position_and_rate(p: &Playing, clip: &Clip, now: f64, beat: f64, beats_per_sec: f64) -> (f64, f64) {
    let at = |dt: f64| p.time(clip, now + dt, beat + dt * beats_per_sec).secs;
    let secs = at(0.0);
    let ahead = (at(RATE_STEP) - secs) / RATE_STEP;
    if now - p.started_at < RATE_STEP {
        return (secs, ahead);
    }
    let behind = (secs - at(-RATE_STEP)) / RATE_STEP;
    let jumps_ahead = ahead.abs() > 4.0 * behind.abs() + 0.5;
    (secs, if jumps_ahead { behind } else { ahead })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CrossfadeSide;
    use std::path::Path;

    fn comp_with_video() -> Composition {
        let mut c = Composition::new(64, 64, 2, 2);
        for li in 0..2 {
            video(&mut c, li, 0, &format!("/v{li}.mov"));
        }
        c
    }

    fn video(c: &mut Composition, layer: usize, col: usize, path: &str) {
        c.set_clip(layer, col, ClipSource::Video { path: path.into() });
        c.clip_mut(layer, col).unwrap().media_secs = Some(10.0);
    }

    fn launch(c: &mut Composition, layer: usize, col: usize, now: f64) {
        c.tick(now, now * 2.0);
        c.trigger(layer, col, now);
    }

    #[test]
    fn playing_video_sounds_at_its_position_and_speed() {
        let mut c = comp_with_video();
        c.clip_mut(0, 0).unwrap().speed = 2.0;
        launch(&mut c, 0, 0, 1.0);
        let s = c.sounding(2.0, 4.0, &ModInputs::default());
        assert_eq!(s.len(), 1);
        assert!((s[0].secs - 2.0).abs() < 1e-6);
        assert!((s[0].rate - 2.0).abs() < 1e-6);
        assert_eq!(s[0].path, PathBuf::from("/v0.mov"));
        assert!(s[0].looping);
    }

    #[test]
    fn rate_is_continuous_across_the_loop_point() {
        let mut c = comp_with_video();
        launch(&mut c, 0, 0, 0.0);
        let s = c.sounding(9.995, 19.99, &ModInputs::default());
        assert!((s[0].rate - 1.0).abs() < 1e-6, "got {}", s[0].rate);
        assert!(c.sounding(0.0, 0.0, &ModInputs::default())[0].rate > 0.5, "moving right from launch");
    }

    #[test]
    fn in_and_out_points_move_the_sound_with_the_picture() {
        let mut c = comp_with_video();
        let clip = c.clip_mut(0, 0).unwrap();
        (clip.in_secs, clip.out_secs) = (Some(2.0), Some(6.0));
        launch(&mut c, 0, 0, 0.0);
        let s = c.sounding(1.0, 2.0, &ModInputs::default());
        assert!((s[0].secs - 3.0).abs() < 1e-6, "starts at the In point, got {}", s[0].secs);
        assert!(!s[0].looping, "the loop jumps from Out to In, it doesn't wrap the file");
        // Just before the Out point the step ahead jumps back to In; the speed stays 1.
        let s = c.sounding(3.995, 7.99, &ModInputs::default());
        assert!((s[0].rate - 1.0).abs() < 1e-6, "got {}", s[0].rate);
    }

    #[test]
    fn bounce_plays_backwards_on_the_way_back() {
        let mut c = comp_with_video();
        c.clip_mut(0, 0).unwrap().play_mode = PlayMode::Bounce;
        launch(&mut c, 0, 0, 0.0);
        let s = c.sounding(12.0, 24.0, &ModInputs::default());
        assert!((s[0].secs - 8.0).abs() < 1e-6);
        assert!((s[0].rate + 1.0).abs() < 1e-6);
        assert!(!s[0].looping);
    }

    #[test]
    fn volumes_bypass_solo_and_crossfader() {
        let mut c = comp_with_video();
        launch(&mut c, 0, 0, 0.0);
        launch(&mut c, 1, 0, 0.0);
        let inputs = ModInputs::default();
        assert_eq!(c.sounding(1.0, 2.0, &inputs).len(), 2);

        c.layers[1].volume_db = -6.0;
        c.clip_mut(1, 0).unwrap().audio.volume_db = -6.0;
        let s = c.sounding(1.0, 2.0, &inputs);
        assert!((s[1].gain - db_gain(-12.0)).abs() < 1e-4);

        c.layers[1].opacity = 0.0;
        assert_eq!(c.sounding(1.0, 2.0, &inputs).len(), 2, "opacity doesn't mute the sound");

        c.layers[1].volume_db = MIN_DB;
        assert_eq!(c.sounding(1.0, 2.0, &inputs).len(), 1, "bottom of the fader is silent");
        c.layers[1].volume_db = 0.0;

        c.layers[0].bypass = true;
        assert_eq!(c.sounding(1.0, 2.0, &inputs).iter().map(|s| s.layer).collect::<Vec<_>>(), vec![1]);
        c.layers[0].bypass = false;
        c.layers[0].solo = true;
        assert_eq!(c.sounding(1.0, 2.0, &inputs).iter().map(|s| s.layer).collect::<Vec<_>>(), vec![0]);
        c.layers[0].solo = false;

        c.layers[0].crossfade = CrossfadeSide::A;
        c.crossfader.position = 1.0;
        let s = c.sounding(1.0, 2.0, &inputs);
        assert!(s.iter().all(|s| s.layer == 1), "the crossfader all the way to B silences A");
    }

    #[test]
    fn transitions_fade_the_sound() {
        let mut c = comp_with_video();
        video(&mut c, 0, 1, "/b.mov");
        c.layers[0].transition_secs = 2.0;
        launch(&mut c, 0, 0, 0.0);
        launch(&mut c, 0, 1, 1.0);
        let s = c.sounding(1.5, 3.0, &ModInputs::default());
        assert_eq!(s.len(), 2);
        let b = s.iter().find(|s| s.path == Path::new("/b.mov")).unwrap();
        let a = s.iter().find(|s| s.path == Path::new("/v0.mov")).unwrap();
        assert!((b.gain - 0.25).abs() < 1e-4 && (a.gain - 0.75).abs() < 1e-4);
    }

    #[test]
    fn separate_audio_file_and_generators() {
        let mut c = comp_with_video();
        c.clip_mut(0, 0).unwrap().audio.file = Some("/beat.wav".into());
        c.set_clip(1, 1, ClipSource::Generator { kind: crate::GeneratorKind::Plasma });
        launch(&mut c, 0, 0, 0.0);
        launch(&mut c, 1, 1, 0.0);
        let s = c.sounding(1.0, 2.0, &ModInputs::default());
        assert_eq!(s.len(), 1, "generators make no sound");
        assert_eq!(s[0].path, PathBuf::from("/beat.wav"));
    }

    #[test]
    fn copies_keep_their_sound_settings() {
        let mut c = comp_with_video();
        c.clip_mut(0, 0).unwrap().audio = ClipAudio { volume_db: -9.0, pan: 0.25, file: Some("/beat.wav".into()) };
        c.layers[0].volume_db = -3.0;
        let clip = c.clip(0, 0).unwrap().clone();
        c.paste_clip(1, 1, &clip);
        assert_eq!(c.clip(1, 1).unwrap().audio, clip.audio);
        let copy = c.duplicate_layer(0).unwrap();
        assert_eq!(c.layers[copy].volume_db, -3.0);
        assert_eq!(c.clip(copy, 0).unwrap().audio, clip.audio);
    }

    #[test]
    fn clip_audio_defaults_are_not_saved() {
        let c = comp_with_video();
        let json = serde_json::to_string(&c).unwrap();
        assert!(!json.contains("volume_db") && !json.contains("\"audio\""));
    }
}
