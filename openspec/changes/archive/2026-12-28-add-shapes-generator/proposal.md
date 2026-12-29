# Proposal

## Why

The HYPE Processing assessment (2026-12-28) ranked instanced shape generators first, and the maintainer approved building them now. openVJ's generators are all full-screen shaders. None of them draws the look Joshua Davis's HYPE is known for: hundreds of copies of a simple shape or a logo, placed by a layout, coloured from a palette, each one animated a little out of step so a wave travels through them. That look suits a beat, and it is the one way to put the VJ's own artwork into a generative clip.

config.yaml says hand-written generators wait for v0.4. The maintainer asked for this one now (2026-12-28), so this proposal pulls it forward and no other.

## What Changes

A new built-in generator, **Shapes**, in Sources next to Plasma and the others:

- **Shape**: Rectangle, Ellipse, Triangle, Hexagon, Ring, Cross, or an **image file** (PNG with transparency, for logos).
- **Layout**: Grid, Hex, Circle, Polar (rings), Spiral, Sphere (points on a turning sphere). **Count** from 1 to 4,096, plus Size, Spacing and a Rotation for the whole layout.
- **Wave**: one tempo shape (Sine, Triangle, Saw, Square, Pulse, Random, Noise loop) over ¼ to 64 beats, with a **Spread** that offsets each copy's phase: by order, by distance from the centre, left to right, or at random. Four depths say what the wave moves on each copy: **Scale**, **Spin**, **Fade** and **Push** (outwards from the centre).
- **Colours**: the active colour pool, a fixed pool, or the pixels of an image or of another layer (the picture is redrawn as a field of shapes), with fill, outline or both.
- Every number is a normal parameter, so it takes audio and tempo mappings, MIDI, OSC and macros. Mapping Scale depth to Bass makes the whole field breathe with the kick.
- All copies draw in one GPU instanced call. The target is 4,096 copies at 1080p60 on the maintainer's Mac at a cost near a built-in shader generator.

Out of scope: 3D solids (boxes, spheres) with lighting, SVG files (PNG only for now), particles and forces (attractors, swarms), packing layouts, and trails (use a feedback effect on the clip).

## Capabilities

### Modified Capabilities
- `media-sources`: a Shapes generator.

## Touches

- crates/openvj-core: new `shapes.rs` (settings, layouts, per-copy phase and colour), `composition.rs` (a new clip source), `library.rs` (listed in Sources)
- crates/openvj-render: new `shapes.rs` and `shapes.wgsl` (instanced pipeline), `lib.rs` (draw the new source, thumbnails)
- crates/openvj-app: `src/app.rs` and `ui/properties.slint` (Clip tab parameters, menus)
- Specs: media-sources
- README.md "What works", THIRD_PARTY_NOTICES.md if any HYPE maths is ported (BSD 3-clause)
- Shared hot spots: `composition.rs`, `src/app.rs`, `openvj-render/src/lib.rs`, README.md

## Conflicts

- add-noise-loop-shape (the wave reuses it) and add-colour-pools (the colours) merge first, in that order.
- add-layer-router-source: colours from another layer reuse its router inputs; it is already on main in part, so no ordering.
- add-parameter-animation (not started) changes how parameters are driven; Shapes uses ordinary parameters, so it follows whatever that change does.
- No open PR touches these files (PR #43 is blend pickers only).

## Open questions

- Shapes has about 16 settings, more than the four bars the built-in generators have. Proposed: describe them like an ISF generator's inputs (menus, sliders, colours), so the Clip tab, mappings, MIDI and presets work with no new UI. Good, or would you rather see a mockup of a custom panel first?
- Is PNG enough for logos in the first version, with SVG later?
- Should Sphere draw flat shapes on a turning sphere (proposed, cheap), or wait for real 3D boxes with lighting?
