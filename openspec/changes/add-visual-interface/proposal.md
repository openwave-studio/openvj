# Proposal

## Why

The maintainer approved a plan (2027-01-01) to bring in shader transitions, fosfora's WGSL and particle effects, camera effects driven by motion, masks and depth, and AI workflows, and said big architectural changes are welcome now. Today every new kind of visual is a special case inside `crates/openvj-render/src/lib.rs` (3,283 lines): `Draw::Isf`, `Draw::Milk`, `Pipeline::Shapes`, and the X-ray mirror adds another. A render step can only be one full-screen draw into one colour target, scratch targets are a fixed set of full-size pictures, and effect state is `Rc`, so the engine can't move to its own thread.

## What Changes

- **One interface for everything that makes or changes a picture.** A `Visual` takes pictures, parameter values, the frame's clock and audio in, records the GPU work it needs, and gives one picture back. Sources (0 pictures in), effects (1) and, later, transitions (2) are all Visuals. ISF files, the built-in generators, media, the Layer Router, MilkDrop, Shapes and X-ray move behind it.
- **Steps that aren't full-screen draws.** A Visual can record a render pass of its own (with a depth buffer, for 3D) or a compute pass, in order with everyone else's, in the frame's one command buffer.
- **A picture pool** replaces the fixed scratch targets, the overlay targets and the HDR stand-ins. Pictures are leased by size and format for a frame; feedback buffers stay owned by their Visual.
- **The engine becomes `Send`** and takes plain data only, which the output-thread work needs. Every GPU readback outside tests is asynchronous.
- **`lib.rs` is split** into the engine core (mixing), the recorder, the pool and one module per kind of Visual.
- **Render resolution per clip** (the one thing a VJ sees): a generator clip gets a **Resolution** choice, Full, Half or Quarter, so a heavy generator can run smaller under full-size layers.

No file format changes except the new optional clip field. Pictures on screen stay the same: the existing render tests must pass unchanged, and the pass count per frame must not grow.

Out of scope, each its own change after this one: extra picture inputs and vertex shaders for ISF, shader transitions, the fosfora host, GPU particles, the signals layer (frame history, optical flow, analyzers), moving the engine to its own thread.

## Capabilities

### Modified Capabilities
- `effects`: render resolution per clip.

## Touches

- crates/openvj-render: `src/lib.rs` split into `engine.rs`, `mix.rs`, `recorder.rs`, `pool.rs`, `visual.rs`, `visuals/{isf,generator,media,router,milkdrop,shapes,xray}.rs`; `thumbnails.rs`, `mapping.rs` (uses of `Pass` and targets)
- crates/openvj-core: `composition.rs` (one optional clip field, `resolution`), `lib.rs`
- crates/openvj-app: `src/app.rs` and `ui/` (the Resolution choice in the Clip tab)
- README.md ("What works", the crate map), CHANGELOG.md
- Specs: effects
- Shared hot spots: `crates/openvj-render/src/lib.rs` (rewritten), `crates/openvj-core/src/composition.rs` (one field), `crates/openvj-app/src/app.rs` (small), `README.md`

## Conflicts

Everything that edits `openvj-render/src/lib.rs` conflicts with the split, so the order is agreed with those threads:

1. Merge first, all small: the X-ray mirror (`add-xray-mirror-effect`), PR #56 per-layer Syphon outputs (`add-layer-syphon-outputs`) and richer audio (`add-richer-audio-analysis`). PR #55 (frame-time recorder), #57 (Vidvox and Gnomalab packs) and #58 (analogue looks) are already in.
2. Then this change, in the four PRs listed in tasks.md. PR 1 only moves code, so other render work should pause for the day it is open.
3. Then the output thread (no proposal yet), which builds on the `Send` engine.

The points other changes read stay reachable in the new loop: a layer's picture after its effects and look and before its fader (the Layer Router and per-layer Syphon outputs read it), a group's picture, and the composition's.

## Open questions

- **Resolution on effects too?** This proposal puts the Resolution choice on generator clips only. An effect at half size softens the picture under it, so I'd leave effects at full size unless the maintainer wants the choice there as well.
