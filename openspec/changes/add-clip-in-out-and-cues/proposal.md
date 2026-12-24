# Proposal

## Why

A VJ often wants only part of a video: skip a slow intro, loop the best eight seconds, or jump to the drop when the music does. Resolume does this with **In and Out points** on the clip timeline and **Cue Points** next to it. openVJ has neither, so a clip always plays its whole file from the start. It came second in the Resolume 7.29 gap analysis (2026-11-26).

## What Changes

- **Timeline in the Clip tab** for video clips: a bar that shows the playhead, the In and Out handles, and cue markers. As in Resolume:
  - Drag the handles at either end to set **In** and **Out**. Shift-drag the range between them to move it without changing its length.
  - Drag the playhead to **scrub** the playing clip.
  - Double-click a handle to reset it to the file's start or end.
- **In/Out trim playback**: every play mode (Loop, Bounce, Random, Play once) and beat sync use only the In..Out range. In beat sync, the In..Out range lasts the set number of beats.
- **8 cue points** per video clip, shown as numbered buttons under the timeline, as in Resolume's Cue Points section:
  - Click the small left part of a button to **set** the cue at the playhead.
  - Click the main part to **jump** there. If the clip isn't playing, it launches from the cue. If the cue isn't set yet, it is set at the playhead (Resolume does the same).
  - Right-click a cue to clear it (Resolume can't, which its manual calls a gap).
- **MIDI**: a "Jump to cue N" target on a layer, acting on the clip it plays (so 8 pads can drive cues on whatever is playing). Learnable in MIDI map mode, the same as other layer buttons.
- In/out and cues are saved with the composition. Old compositions load unchanged.

Out of scope: In/Out and cues for generators, stills and live inputs; Resolume's Beatloopr; clip direction and pause buttons; keyboard shortcuts for cues (the keyboard mapping change can add them); importing In/Out and cues from .avc (none of the sample files set them, so the format is unconfirmed; see Open questions); OSC addresses for cues.

## Capabilities

### Modified Capabilities
- `clip-playback`: In/Out points, cue points, scrubbing.
- `midi-control`: the cue jump target.

## Touches

- crates/openvj-core: `composition.rs` (Clip `in_secs`, `out_secs`, `cues`; `Playing` start offset; jump/scrub), `playback.rs` (position within the In..Out range), `midi.rs` (`MidiTarget::LayerCue`)
- crates/openvj-app: `src/app.rs` (Clip tab timeline model, callbacks, MIDI dispatch), `ui/properties.slint` (timeline and cue buttons), maybe a new `ui/timeline.slint`
- Specs: clip-playback, midi-control
- Shared hot spots: `composition.rs`, `src/app.rs`

## Conflicts

Four sibling threads started on 2026-12-24 and touch the same clip model and Clip tab:
- **Clip audio**: plays the sound at `Playing::time(..).secs`. This change keeps `secs` as seconds into the file (In at 2 s gives 2.0 first) and makes cue jumps show as a jump in that value. Merge this first.
- **Keyboard and MIDI mapping** (Circuit Tracks, MIDI Fighter Twister, LED feedback): adds MIDI targets for clip settings. This change adds only `MidiTarget::LayerCue`. Merge this first; that change can give cues LED feedback and keys.
- **Per-clip transitions** and **effect copy/paste and presets**: add Clip fields and Clip tab controls next to these. Merge after this.
- add-midi-learn (open change, built): the new target joins its learnable layer buttons.

Suggested order: this change, then clip audio, then MIDI/keyboard mapping, then per-clip transitions, then effect presets.

## Open questions

- Resolume has a fixed row of cue buttons. 8 matches a row of pads on the Circuit Tracks and two rows of knobs on the Twister. Is 8 right, or do you want more?
- To import In/Out and cues from .avc we need a file that has them. Could you save a small .avc in Resolume with In/Out and two cues set on one clip? It wouldn't be added to the repo.
