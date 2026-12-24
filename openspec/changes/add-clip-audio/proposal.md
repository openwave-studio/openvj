# Proposal

## Why

openVJ drops the sound of every video clip (FFmpeg runs with `-an`). The Resolume 7.29 gap analysis (2026-11-26) lists "play the video's audio track" as a medium gap, and the maintainer asked for it on 2026-12-24. Resolume plays a clip's sound by default, with volume on the clip, the layer and the composition, and AV clips (music videos, stingers, countdowns with a sound) only work with it.

## What Changes

- **Clip sound plays.** A video clip with a sound track plays it through an audio output while the clip plays, like Resolume. The sound follows the clip's position exactly: speed changes pitch it up or down (as Resolume does), Bounce and reverse play it backwards, beat sync stretches it with the tempo, Random jumps and retriggers cut to the new spot with a short fade so they don't click, and a paused clip is silent.
- **Transitions fade the sound too.** When a clip comes in on a layer, its sound fades in with the picture's transition weights and the old clip's sound fades out.
- **Volume and pan** (Resolume's Audio Track): Volume in dB (−48 to +12, default 0) and Pan on the clip, Volume on each layer, and a master Volume on the composition. Bypass and solo mute a layer's sound, and the A/B crossfader fades it.
- **Settings → Audio → Output**: the output device (system default to start) and a Clip sound switch, on by default.
- **Resolume import**: clip, layer and composition Audio Track volumes import, and an AV clip whose audio file differs from its video file (Resolume's `Beat 001.wav` next to `Beat 001.mov`) plays that audio file.

Out of scope: audio-only clips (WAV/MP3 on the grid), audio effects (Resolume's Low-Pass, Flanger…), keeping pitch while changing speed (time-stretch), feeding clip sound into the audio analysis, sound from media overlays and from Discover or Player previews, and MIDI/OSC mapping of the volumes (a follow-up once the MIDI mapping work lands).

## Capabilities

### New Capabilities
- `clip-audio`: playing a video clip's sound in step with its position, volumes and pan, output device.

### Modified Capabilities
- `resolume-import`: Audio Track volumes and separate AV audio files import.

## Design in brief

A clip's whole sound track is decoded once to 16-bit stereo in memory (FFmpeg subprocess, `-vn -f s16le`) when it first plays, on a worker thread, and kept within a memory budget (least recently played dropped first). The frame loop publishes, for every playing clip, its position, rate and gain; the audio callback (cpal output stream) plays from that position at that rate with linear interpolation, and treats a jump larger than ~40 ms as a cut with a 5 ms fade. Holding the sound in memory is what makes reverse, bounce, random and cue jumps instant; a 1-minute clip costs about 11 MB.

## Touches

- crates/openvj-audio: new `output.rs` (cpal output stream, voice mixer), Cargo features
- crates/openvj-media: `lib.rs` (probe reports a sound track, decode sound to PCM)
- crates/openvj-core: `composition.rs` (`audio` volume/pan on Clip and Layer, master volume on Composition, a pure function listing what should sound now)
- crates/openvj-app: `src/app.rs` (sound voices from the frame loop, decode cache), `src/prefs.rs` (output device, switch), `ui/properties.slint` (Volume/Pan rows), `ui/settings.slint` (Output section)
- crates/openvj-resolume: `src/lib.rs` (Audio Track volumes, AudioFile)
- Specs: clip-audio (new), resolume-import
- Shared hot spots: composition.rs, app.rs, properties.slint (via main.slint wiring), openvj-resolume/src/lib.rs, README.md

## Conflicts

- **Clip in/out and cue points** (sibling thread, PR to come): changes how clip position is worked out. Sound reads the same position the video does, so it follows in/out and cue jumps without extra work. Merge it first; this change rebases onto it.
- **Per-clip transitions** (sibling thread): adds `LayerFrame::weights` for transition styles; sound fades use those weights. Merge it first.
- **MIDI/keyboard mapping** and **effect copy/paste and presets** (sibling threads): may touch properties.slint and app.rs; no shared model. Any order.
- add-midi-learn, add-gated-envelopes, add-opendj-sync, add-parameter-animation, add-layer-router-source, add-clip-autopilot-and-piano: proposals only, none touch sound.

Suggested order: in/out and cue points, per-clip transitions, then this.

## Open questions

1. Should the layer's opacity fader also turn its sound down? Proposed: no. In Resolume the layer's Master fader moves both, but Opacity only moves the picture, and openVJ folds the two into one fader (on import, Opacity × Master). An audio-mapped opacity would otherwise chop the sound. The layer gets its own Volume instead; bypass, solo and the crossfader still apply.
2. Should clip sound also feed the audio analysis (so clips can drive audio-reactive parameters without a loopback device)? Proposed: not in this change.
3. Clip sound on by default? Proposed: yes, as in Resolume, with the switch in Settings → Audio.
