# Proposal

## Why

Item 5 of the Resolume 7.29 gap analysis (2026-11-26): openVJ can't be played from the computer keyboard, controllers get no light feedback, and clip settings, clip effects and groups can't be mapped at all. Seba also asked (2026-12-24) for a ready-made mapping for the DJ TechTools **MIDI Fighter Twister**, whose LED rings and colours should follow openVJ's values.

## What Changes

- **New mapping targets** (MIDI, keyboard and OSC learn all use them):
  - Clip: speed, generator parameters (built-in and ISF), Transform parameters, clip effect parameters, mix and bypass. A target names its clip either by **slot** (layer, column), which map mode learns, or as **the clip playing on a layer** (a layer, or the selected one), which presets use.
  - Group: opacity, bypass, solo, and group effect parameters, mix and bypass.
  - Layer Transform parameters.
- **Keyboard mapping**, as in Resolume's Shortcuts > Edit Keyboard: **Cmd+K** (Ctrl+K) turns on keyboard map mode, which looks like MIDI map mode but tags controls with their key. Click a control, press a key. Plain keys and Shift+key can be learned (never Cmd/Ctrl, which stay app shortcuts). Keys are buttons: they toggle, press or hold, with the same min/max as MIDI. Mapped keys win over the built-in number keys and type-to-search; unmapped keys keep working as now. Saved with the composition.
- **MIDI feedback**, as in Resolume: openVJ opens the MIDI output with the same name as each controller and sends each mapped control its target's state, only when it changes and once when the controller connects. Faders and knobs get their CC value (motor faders and LED rings follow, knobs don't jump). Switches send 127 or 0. Clip pads send empty / loaded / playing. Generic values are used unless the controller has a built-in profile.
- **MIDI Fighter Twister**: when a Twister is connected and the composition has no mappings for it, openVJ loads a built-in Twister mapping (Composition tab > MIDI > Load Twister mapping also does it). It drives the LED ring values, the knob colour by kind of target, and dims knobs whose target doesn't exist (an empty effect slot). Default layout, one Twister bank each:
  1. **Mix**: rows 1-2 layer 1-8 opacity (push: bypass); row 3 composition effect 1-4 mix (push: bypass); row 4 master, crossfader, selected layer's transition, group 1 opacity (push: clear all, -, tap, group 1 bypass).
  2. **Layer FX**: the selected layer's effects 1-4, one per row: parameters 1-3 and mix (push on mix: bypass).
  3. **Clip**: the clip playing on the selected layer: row 1 generator parameters 1-4; row 2 Transform scale, position X, position Y, rotation; row 3 speed and clip effects 1-3 mix (push: bypass); row 4 clip effect 1 parameters 1-4.
  4. **Clip FX**: that clip's effects 1-4, one per row, like bank 2.
  Colours: cyan layers and mix, magenta effects, amber clip, white composition.

Out of scope: importing Resolume keyboard presets, per-controller profiles beyond the Twister (APC, Circuit Tracks pad colours), Twister shift encoders and sequencer, 14-bit CC, relative encoders, Resolume preset export (still blocked in add-midi-learn).

## Capabilities

### Modified Capabilities
- `midi-control`: new targets, keyboard mapping, MIDI feedback, the Twister mapping.

## Touches

- crates/openvj-core: `midi.rs` (targets, `ClipRef`, key mappings, feedback values, Twister preset; new `midi_feedback.rs` / `twister.rs`), `osc.rs` (only if OSC needs the new targets: not planned)
- crates/openvj-app: `src/midi.rs` (MIDI outputs), `src/app.rs` (learn_target scopes, key handling, feedback each frame), `ui/main.slint` (Cmd+K, key release), `ui/state.slint` (MidiLearn keyboard flag), `ui/properties.slint` (Load Twister mapping button)
- Specs: midi-control
- Shared hot spots: `src/app.rs`, `ui/main.slint`. Not composition.rs.

## Conflicts

- PR #44 (per-clip transitions) and the sibling changes for clip in/out and cue points, video clip sound, and effect copy/paste and presets also touch `app.rs`. New `MidiTarget` variants are additive; those threads can add their own targets after this merges. Effect copy/paste keeps chain-index effect addressing (agreed with that thread). Suggested order: whichever is green first; this PR rebases.
- add-midi-learn stays open (export blocked); this change builds on its map mode and doesn't archive it.

## Open questions

1. Is the Twister layout above what you want, or should a bank do something else (for example the selected layer's opacity and effects on one bank)?
2. Map mode learns clip controls by slot (layer 2, column 3), like Resolume. Should it instead follow the clip playing on that layer?
3. Mapped keys take over from type-to-search and number keys 1-9. OK, or should keyboard mappings only work while a toggle is on?
