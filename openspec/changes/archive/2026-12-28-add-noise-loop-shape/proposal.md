# Proposal

## Why

The HYPE Processing assessment (2026-12-28) ranked a looping noise shape third, and the maintainer approved it. Smooth random glides somewhere new on every cycle, so it never repeats. A VJ often wants the opposite: an organic wobble that comes back to where it started on the phrase, so a look loops cleanly. HYPE's HNoiseLoop does this by walking a circle through smooth noise.

## What Changes

- One more tempo shape in the map ▾ menu: **Noise loop**. It wanders smoothly like noise but repeats exactly every cycle (¼ to 64 beats), with no jump where the cycle wraps.
- Phase and Restart on launch work as for the other tempo shapes. Each new mapping gets its own seed, as Random and Smooth random do, so two mappings don't move together.

Out of scope: a control for how busy the noise is (one fixed amount of detail for now), and noise that never loops (Smooth random covers it).

## Capabilities

### Modified Capabilities
- `parameter-modulation`: a Noise loop tempo shape.

## Touches

- crates/openvj-core: `modulation.rs` (the shape and its maths)
- crates/openvj-app: `src/app.rs` (seed a new Noise loop mapping), `ui/theme.slint` only if the shape needs its own colour entry
- Specs: parameter-modulation
- README.md "What works"
- Shared hot spots: `src/app.rs` (one line), README.md

## Conflicts

- add-gated-envelopes and add-parameter-animation (neither started) also edit `modulation.rs`. This change is small and should merge first; add-parameter-animation then treats Noise loop as one more envelope preset.
- add-shapes-generator (proposed alongside) offers the same shape as its wave, so this one merges before it.
- No open PR touches these files (PR #43 is blend pickers only).

## Open questions

None.
