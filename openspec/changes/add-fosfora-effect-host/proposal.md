# Proposal

## Why

The maintainer's effects plan (2027-01-01, step 5, approved) brings in **fosfora** (github.com/kevinraymond/fosfora, MIT or Apache 2.0): 58 audio-reactive pieces written for its own Rust + wgpu engine. They are not ISF: each is a `.pfx` file (JSON: settings, a graph of passes, a finish) plus WGSL shaders that read one fixed block of values (time, 7 bands, kick, onset, beat and bar clocks, chroma, key) and fosfora's shared shader libraries. Porting them by hand to ISF would mean rewriting 60 files and keeping them in step with the author. The plan's recommendation, which the maintainer agreed to, is to **host the format**: openVJ reads `.pfx` files as written. The Visual interface (add-visual-interface) makes that one more kind of Visual, and the richer audio analysis (add-richer-audio-analysis) already measures most of what the shaders read.

## What Changes

- openVJ loads **fosfora effect files** (`.pfx` with their `.wgsl` shaders) from the bundled shaders and the effect folders, with hot reload and error reporting as for ISF files. A file's Float, Bool, Color and Point2D inputs become ordinary mappable settings; its passes (sizes, inputs from earlier passes, last frame's pictures, repeated passes, feedback), its speed settings (`rates`) and its finish (bloom, colour fringe, vignette, grain, tone mapping) run as in fosfora.
- A file that draws on its own is a **generator** and plays as a clip, with the Resolution setting. A file that reads the picture under it (fosfora's `@backdrop`) is an **effect** and goes in effect chains. Pieces made as overlays keep their transparency, so they sit over the layers below.
- The shaders' audio values come from openVJ's analysis and tempo clock, scaled by the composition's Reactivity like every other source. Values openVJ does not measure yet read zero (see design.md), so a piece still runs and only that reaction is missing.
- **Bundled: the Fosfora pack**, the 25 pieces that need no particles (22 generators, 3 effects), unchanged, with licence and author credit in THIRD_PARTY_NOTICES.md and Settings → About. A few start in My library; the rest wait in Discover.

### Where the line to GPU particles falls

| | Pieces | In this change |
|---|---|---|
| Shader pieces | Astrolabe, Aurora, Beam, Bezel, Chromatica, Drift, Fenestra, Fluvid, Frost, Intarsia, Iris, Limn, Lumen, Plateau, Prism, Protea, Pulse, Reticle, Shards, Storm, Strand, Strata, Sumi, Tessera, Tunnel (25) | Yes |
| Particle simulations | Accretion, Array, Ascend, Cascade, Chaos, Cleave, Cymatics, Etch, Flux, Genesis, Helix, Morph, Murmur, Mycelium, Panorama, Pegboard, Polycephalum, Raster, Reliquary, Splat, Symbiosis, Tesla, Tide, Turing, Vessel (25) | No: next change (GPU particles) |
| 3D cellular automata | the eight Lattice pieces | No: they run on the particle base too |

A `.pfx` file with a `particles` section is reported as "needs GPU particles" until that change lands. The loader, the value block, the pass graph and the finish built here are what the particle pieces will also use.

Out of scope: GPU particles and the 33 pieces above; fosfora's presets, bindings, scenes and loop export; its photosensitivity flash limiter; measuring the audio values openVJ lacks (pitch, loudness, stereo position, build-up and drop, harmonic/percussive split, MFCC, spectral contrast); editing `.pfx` settings' ranges in the app.

## Capabilities

### Modified Capabilities
- `effects`: fosfora effect files, their audio values, the bundled Fosfora pack.

## Touches

- crates/openvj-core: new `fosfora.rs` (the `.pfx` reader), `isf.rs` (EffectDef carries the fosfora part), `effect_folders.rs` (find and load `.pfx`, reload when a shader changes), `library.rs` (pack name, starter picks, audio-reactive flag)
- crates/openvj-render: new `fosfora.rs` (FosforaVisual, value block, pass graph, finish, audio pictures), `visual.rs` (one line in `make`), `lib.rs` (`check_effect`, a module line), tests
- shaders/fosfora (the pack), scripts/import-isf-packs.py, packaging (the pack is copied with the other shaders), THIRD_PARTY_NOTICES.md, README.md, CHANGELOG.md, the About credits
- Specs: effects
- Shared hot spots: `crates/openvj-render/src/lib.rs` (two lines), README.md

## Conflicts

- move-output-to-render-thread (stage 1 in progress): changes how the engine is driven, not the Visual interface. FosforaVisual holds only Send state and records through FrameCx, so either order.
- The GPU particles change (not started) builds on this one: merge this first.
- No other open change edits `effect_folders.rs` or `visual.rs` now that add-shader-transitions and complete-isf-inputs are merged.

## Open questions

- Finish: each piece comes with its author's bloom, vignette, grain and tone mapping. Proposed: apply it as written, with no switch, so pieces look as they do in fosfora; a VJ who wants it plain can ask for a switch later.
- Which pieces start in My library? Proposed: Aurora, Tunnel, Storm, Chromatica, Lumen, Sumi and the Fluvid effect; the maintainer can change the list after trying a build.
- The audio values openVJ lacks (pitch, loudness trend, stereo position, build-up and drop): worth a follow-up to measure them, since about half the pieces use at least one? Proposed: yes, after particles.
