# Proposal

## Why

The maintainer approved (2027-01-01) bringing in every file of the Vidvox and Gnomalab ISF packs. 214 are bundled; 137 were left out because openVJ's ISF support has three gaps: image inputs other than `inputImage`, a vertex shader file (`.vs`) beside the `.fs`, and ISF's `audio` and `audioFFT` inputs. The same gaps reject files a VJ drops into the effects folder.

## What Changes

- **Extra image inputs.** Every ISF input of type `image` other than `inputImage` gets a picker in the effect's card: None, an image file, or the picture of a layer, a group or the composition (the Layer Router's list). A video, a camera or a Syphon source feeds an input by playing on a layer and picking that layer. An input left at None reads transparent black.
- **Vertex shaders.** A `.vs` file beside an ISF file is compiled with it: its varyings reach the fragment shader and it may move the picture's corners (3d Rotate, Vertex Manipulator).
- **ISF audio inputs.** An input of type `audio` reads the incoming waveform and one of type `audioFFT` the spectrum, with no picker. Both are silent while AUDIO is off.
- **Bundle the rest of both packs** that then load: the files with a `.vs` (37), an ISF audio input (7) and a mask, map or lookup image input (about 13 Vidvox and 6 Gnomalab), plus the six that fail for other reasons today if a small fix makes them load.

Out of scope: files with `startImage` + `endImage` inputs (68 Vidvox wipes and dissolves). They are transitions and belong to the shader-transitions change, which also adds the shared plumbing for handing a visual extra pictures. Picking a video file or camera directly in an image picker, without a layer. ISF `cube` inputs. Per-channel (stereo) audio pictures.

## Capabilities

### Modified Capabilities
- `effects`: image inputs, vertex shaders, ISF audio inputs; the effect-folder rules no longer reject them.
- `media-sources`: more files of the two packs are bundled.

## Touches

- crates/openvj-core: `isf.rs` (audio input types), `effect_folders.rs` (read the `.vs`, drop the two rejections), `effect.rs` (an effect's image links; already has `Effect.links`)
- crates/openvj-render: `isf.rs` (vertex stage, varyings, audio textures), `effects.rs` (bind linked pictures, audio textures), `recorder.rs` (vertex count of an ISF pass), `lib.rs` (two small audio textures on the engine), tests, `examples/check_isf.rs`
- crates/openvj-app: `app/links.rs`, `ui/links.slint`, `ui/properties.slint` (picker rows on effect cards), `main.rs` (file dialog)
- `shaders/vidvox/`, `shaders/gnomalab/`, `scripts/import-isf-packs.py`, `README.md`, `CHANGELOG.md`
- Specs: effects, media-sources
- Shared hot spots: `crates/openvj-render/src/lib.rs` (two fields), `README.md`, `ui/properties.slint`

## Conflicts

- **Shader transitions** (thread "Add shader transitions between clips", no PR yet): adds `VisualIo.pictures`, binds every image input by name in render `isf.rs` and `effects.rs`, and marks `startImage`/`endImage` files as transitions. Agreed with that thread on 2027-01-01: it merges first and owns those lines; this change builds on them and resolves an effect's other image inputs from `Effect.links`. Both edit `effect_folders.rs` (the extra-image rejection) and re-run `scripts/import-isf-packs.py`, so the pack folders and NOTICE files will need a re-import after whichever merges second.
- `move-output-to-render-thread`: changes how `Engine` is driven, not what a Visual records. The new audio textures are written in `Engine::set_spectrum`, which already exists. Any order.
- PR #65 (browser rebuild) and PR #43 (blend labels): no shared files.

## Open questions

1. Are a file, a layer, a group and the composition the right choices for an image input? The alternative is to let an input read a video file or camera directly, which needs its own decoder per effect; the recommendation is to go through a layer.
2. Files with a mask input draw nothing useful until a picture is picked. Should such effects start with the composition's picture picked, or with None (the proposal)?
