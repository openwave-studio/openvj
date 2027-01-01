# Proposal

## Why

A clip can come in with a cut, a crossfade or a fade out, then in (add-clip-transitions). Resolume's shaped transitions (wipes, pushes, zooms) were left out of that change and asked about. The maintainer's effects plan (2027-01-01, step 3) brings in **gl-transitions**, an MIT collection of about 500 shader transitions, and the Visual interface (add-visual-interface) makes a transition one more kind of Visual: two pictures and a progress in, one picture out. The Vidvox pack also holds 68 ISF wipes and dissolves that openVJ skips today because they read two pictures.

## What Changes

- A clip's **Transition** picker gains shader transitions after Layer, Cut, Crossfade and Fade out, then in: a short list of picks first, then every transition openVJ found, with a search box. Length works as for a crossfade (seconds or bars).
- During a shader transition the outgoing and incoming clips are both drawn, each through its own effects, and the transition's shader mixes them; the layer's effects, opacity and blend apply to the result. Sound crossfades over the same time. A clip coming in on an empty layer transitions from a transparent picture.
- A transition's own settings (direction, colours, counts) show under Length in the Clip tab and are saved with the clip.
- **Transition files**: an ISF file with image inputs `startImage` and `endImage` and a float `progress` (the ISF convention), or a gl-transitions `.glsl` file (`vec4 transition(vec2 uv)`), read as written: its `uniform` lines with `// = default` and `@range` / `@color` comments become the settings. They load from the bundled shaders and the effect folders, hot reload like effects, and are listed only in the Transition picker, not with effects or sources.
- Bundled: the gl-transitions pack (`shaders/gl-transitions`, every file that compiles and needs no extra picture) and the Vidvox wipes and dissolves, with licence and credits.
- The shared way to hand a Visual extra input pictures (agreed with the "Load the remaining ISF effect files" work): every ISF image input is bound by name, the mixer hands named pictures in, unbound ones read transparent.

Out of scope: a shader transition on the layer's own transition or in Player playlists (see Open questions), transitions that need a third picture (displacement or luma maps), transitions in Discover with animated previews, MIDI/OSC mapping of transition settings, .avc import of Resolume's transition mixers.

## Capabilities

### Modified Capabilities
- `clip-playback`: shader transitions as a clip's transition.
- `effects`: transition files (ISF and gl-transitions), bundled transition packs.

## Touches

- crates/openvj-core: `composition.rs` (ClipTransition::Shader, LayerFrame), new `gl_transition.rs`, `isf.rs` (is_transition), `effect.rs` (transitions list), `effect_folders.rs` (load transitions, .glsl detection), `library.rs` (keep transitions out of items)
- crates/openvj-render: `visual.rs` (VisualIo.pictures, progress), `mix.rs` (layer mix), `effects.rs` and `isf.rs` (image inputs bound by name), tests
- crates/openvj-app: `src/app.rs`, `ui/properties.slint`, `ui/main.slint`, `ui/controls.slint` (picker with search, settings rows)
- shaders/gl-transitions, shaders/vidvox, scripts/import-isf-packs.py, THIRD_PARTY_NOTICES.md, README.md, CHANGELOG.md
- Specs: clip-playback, effects
- Shared hot spots: `composition.rs`, `src/app.rs`, `ui/main.slint`, README.md

## Conflicts

- "Load the remaining ISF effect files" (in progress, no PR yet) builds on the image-input binding here and edits the same lines of `effect_folders.rs`, render `isf.rs` and `effects.rs`. Order agreed: this change merges first; that work takes the other extra image inputs, `.vs` files and audio inputs, and leaves the start/end image files to this change.
- move-output-to-render-thread (proposal merged, code in progress) changes how `Engine::render` is driven. No shared lines expected: this change adds nothing to the engine's inputs beyond the Composition. Either order.
- PR #65 (browser rebuild) and PR #43 (blend picker labels, touches `controls.slint`'s BlendPicker): small, either order.

## Open questions

- Should the layer's own transition, and the Player's playlist transition, also take shader transitions? Proposed: a later small change, once these have been tried on clips.
- Which transitions belong in the short list of picks? A first list of about 20 is proposed in the PR; the maintainer can change it after trying a build.
- Should transitions also be browsable in Discover with animated previews? Proposed: later.
