# Proposal

## Why

The maintainer's effects plan (2027-01-01, step 6, approved) ends with fosfora's **33 remaining pieces**: 25 particle simulations and the eight Lattice pieces. The fosfora host (add-fosfora-effect-host) reads `.pfx` files and draws their shader passes and finish, but refuses any file with a `particles` section, because openVJ has nothing that simulates particles on the GPU. These pieces are fosfora's showpieces: up to two million points moved by compute shaders, each with its own simulation file, drawn over the piece's background pass.

## What Changes

- openVJ gets a **GPU particle system** that runs fosfora's `particles` sections as written: the simulation shader the file names (with fosfora's particle library), emitters (point, line, disc, screen, picture), lifetime curves, colour gradients, ribbon trails, and both ways of drawing (sprites, and fosfora's compute rasteriser for sub-pixel points). The particles are drawn over the piece's passes and under its finish, as in fosfora.
- The simulation extras single pieces need: a curl-noise flow field (Flux), neighbour search (Genesis, Murmur, Symbiosis), the force table of Symbiosis, a reaction-diffusion grid (Turing), a trail field (Polycephalum), order-independent transparency (Genesis), a particle velocity picture for later passes (Flux, Murmur), pictures as particle sources (Etch, Pegboard, Raster, Reliquary) and shape morphing (Morph).
- The **3D pieces**: the eight Lattice cellular automata and Helix, which share fosfora's volume ray marcher.
- The Fosfora pack grows from 25 to 57 pieces (58 with Splat, see Open questions). A particle piece is a generator clip like the others, with its settings, the Resolution setting and audio values.
- A **Particles** quality setting (Low, Medium, High, Ultra as in fosfora: a multiplier on each piece's particle count), in Settings → Output, default High.

The simulation code is adapted from fosfora's own Rust (`crates/fosfora-app/src/gpu/particle`, MIT or Apache 2.0) into a new crate, rather than rewritten: the shaders are a contract with that code (buffer layouts, uniform block, bind groups), and staying close to it keeps the pieces looking as their author made them and lets later fosfora fixes be pulled in.

Out of scope: fosfora's obstacles, water and fluid around obstacles; video, camera and 3D-model particle sources (a picture only); its XR world renderer; editing a piece's particle section in the app; particles for openVJ's own generators or as an effect on a video (possible later on the same crate).

## Capabilities

### Modified Capabilities
- `effects`: fosfora particle pieces, the Particles quality setting, the larger Fosfora pack.

## Touches

- New crate `crates/openvj-particles` (particle system, compute rasteriser, neighbour grid, flow field, lattice, helix, volume marcher), with its own tests
- crates/openvj-core: `fosfora.rs` (keep the `particles` section and its shaders instead of refusing), `effect_folders.rs` (stamp the simulation shaders and pictures for hot reload), `library.rs` (starter picks), settings (Particles quality)
- crates/openvj-render: `fosfora.rs` (build and step a particle system per clip, draw it between passes and finish, `@particles.velocity`), `lib.rs` (quality setter), tests
- crates/openvj-app: Settings → Output row for Particles quality
- shaders/fosfora (32 more `.pfx`, their shaders, fosfora's particle builtins and library, four pictures), scripts/import-isf-packs.py, THIRD_PARTY_NOTICES.md, README.md, CHANGELOG.md
- Specs: effects
- Shared hot spots: `crates/openvj-render/src/lib.rs` (a setter), `crates/openvj-app/src/app.rs` and `ui/main.slint` (one settings row), README.md

## Conflicts

- "Add build-up and drop detection" (open, no OpenSpec change): edits openvj-audio `detail.rs`, core `AudioDetail` and the value block in render `fosfora.rs`. It is small: it merges first, and the particle uniform block then reads buildup, drop and zero-crossing rate from it.
- move-output-to-render-thread (draft PR 69): mostly openvj-app. The particle state is Send, records through `Draw::Custom`, and its one readback (the live particle count) is asynchronous. Either order; the Settings row may need a small rebase.

## Open questions

- **Splat** plays a 3D Gaussian-splat scene that fosfora downloads on first use (a file called `trooper.ply` from fosfora's GitHub release; its origin and licence are not stated). Proposed: leave Splat out for now, and add it later with "open your own .ply file".
- **Pictures**: Etch, Pegboard, Raster, Reliquary and Morph are made of four of fosfora's pictures (skull, phoenix, samurai mask, hand; 2048 px, 17 MB together). Proposed: bundle them scaled to 1024 px (about 4 MB), since the repository keeps every file for ever. Changing a piece's picture in the app can come later.
- **Particle counts**: nine pieces ask for two million particles, which fosfora's author runs on a desktop GPU. Proposed default High (the files' own counts), with the quality setting to go down; to be checked on the maintainer's Mac, where the frame-time recorder will show the cost.
- Which particle pieces start in My library? Proposed: Murmur, Flux, Cymatics, Tesla, Symbiosis and Lattice Clouds.
