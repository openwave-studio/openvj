# Proposal

## Why

Resolume 7.25 added **individual clip transitions**: a Transition tab in the clip panel where one clip can come in with its own time and blend, while the layer keeps its usual transition. openVJ has one crossfade time per layer, so a special clip (a drop, a logo sting, a slow ambient wash) can only enter differently by changing the layer every time. The Resolume 7.29 gap analysis (2026-11-26) lists this as a medium gap, and the maintainer asked for it on 2026-12-24.

## What Changes

- Each clip gets a **Transition** setting in the Clip panel: **Layer** (the default: use the layer's transition, as today), **Cut**, **Crossfade** or **Fade out, then in** (the old clip fades out, then the new one fades in, so the layers below show in between).
- Crossfade and Fade out, then in have a **Length** in seconds (0.5, 1, 2, 4, 8 s) or bars at the current tempo (1/4, 1/2, 1, 2, 4 bars). A length in bars follows tempo changes during the transition.
- When a clip with its own transition is launched, that transition is used to bring it in, whatever the layer's transition is. Clearing the layer and launching a clip set to Layer use the layer's transition, as today.
- The setting is saved with the clip, moves with it when it is dragged, copied or added to a playlist, and is undoable. Compositions saved before this load with every clip on Layer.
- The layer's own transition stays a crossfade in seconds.

Out of scope: Resolume's shaped transition blends (wipes, push, zoom and the other transition-only mixers), a transition style on the layer, MIDI/OSC mapping of the clip's transition (the MIDI mapping thread can add it), and importing clip transitions from .avc (see Open questions).

## Capabilities

### Modified Capabilities
- `clip-playback`: per-clip transitions that override the layer's transition when the clip is launched.

## Touches

- crates/openvj-core: `composition.rs` (Clip::transition, Fade with style and beat length, Layer::launch_playing, Layer::frame weights)
- crates/openvj-render: `lib.rs` (draw the outgoing and incoming clips with the transition's weights)
- crates/openvj-app: `src/app.rs` (Clip panel rows), `ui/properties.slint`, `ui/main.slint` (two pickers in the Clip tab)
- Specs: clip-playback
- Shared hot spots: `composition.rs`, `src/app.rs`, `ui/main.slint`, `render/src/lib.rs`

## Conflicts

- The clip in/out and cue points work (started 2026-12-24, in parallel) changes the same Clip struct and the Clip tab. Suggested order: merge it first; this change rebases on it (a few added fields and one added row each).
- The MIDI/keyboard mapping and effect copy/paste and presets work (also started 2026-12-24) touch app.rs and main.slint. Either order works.
- add-clip-autopilot-and-piano: Autopilot launches use the next clip's transition through the same launch path. No file conflict expected.
- Open PR #43 (blend picker labels) touches the BlendPicker used here. Merge it first.

## Open questions

- Should clearing a layer (or Autopilot stopping) use the playing clip's own transition to go out, rather than the layer's? Proposed: no, a clip's transition is how it comes in, as Resolume describes it.
- Is a later change with Resolume's shaped transitions (wipe, push, zoom) wanted, for clips and layers?
- .avc import: Seba's sample files have no clip set to its own transition, so the XML name is unknown. A small 7.25+ .avc with one clip set to a 2 s transition would let the importer bring it over.
