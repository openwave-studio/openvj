# Proposal

## Why

openVJ sends one Syphon picture: the whole mix, as "openVJ". The effects plan (2027-01-01) keeps large generative AI models outside the app: a model takes one layer's picture, and its result comes back as an ordinary Syphon source on another layer. That needs a Syphon output for a single layer. The same outputs let OBS record a clean layer, or MadMapper map a group on its own.

## What Changes

- Any **layer** or **group** can be sent as its own Syphon output, next to the mix. A **Send to Syphon** item in the layer and group right-click menus turns it on, and a small mark on the layer header shows it is sent (lit while an app receives).
- Other apps list each output as **openVJ - <layer or group name>** ("openVJ - Layer 2"). The mix stays plain **openVJ**. Renaming the layer renames the output; two outputs with the same name get " 2", " 3" added.
- A sent layer is the picture the Layer Router reads: its clip with clip effects, Transform, layer effects and look, **before the layer's fader and blend mode**, with transparency kept. So a layer can be sent while its fader is down, which is what an AI round trip wants: send layer 2 hidden, show the model's result on layer 3. A bypassed layer, or one with nothing playing, sends a transparent picture.
- Settings → Output lists the outputs under the existing **Syphon output** switch (the mix, then each sent layer and group, with who is receiving). The switch stays the master: off removes them all.
- Which layers and groups are sent is saved in the composition file. Outputs are off by default, and cost nothing until an app connects to one: then one extra GPU copy per received output, never a CPU copy.
- All outputs are the composition size.

Out of scope: Resolume's own route to this (an Advanced Output screen whose device is Syphon, fed by slices), which stays imported but not sent; sending a single clip or a deck; a smaller size per output; Spout and NDI; alpha or colour options per output.

## Capabilities

### Modified Capabilities
- `monitors-and-output`: Syphon outputs for layers and groups.

## Touches

- crates/openvj-core: `composition.rs` (a saved `syphon` flag on `Layer` and `LayerGroup`)
- crates/openvj-render: `src/lib.rs` (the single shared BGRA output becomes a set keyed by what is shared: the output, a layer or a group, written where the Layer Router routes are written)
- crates/openvj-app: `src/syphon_out.rs` (several servers, names), `src/app.rs`, `ui/grid_menu.slint`, `ui/main.slint` (header mark), `ui/settings.slint`
- Specs: monitors-and-output. README "What works".
- Shared hot spots: `composition.rs`, `crates/openvj-render/src/lib.rs`, `src/app.rs`, `ui/main.slint`

## Conflicts

- **Visual interface refactor** (effects plan step 1, not yet proposed) rewrites the render loop in `crates/openvj-render/src/lib.rs`. This change adds about ten lines there, at the two places routes are written. Either order works; whichever lands second rebases. Suggested: this first, since it is small and independent.
- **Output on its own thread** (design not yet proposed; recorder was PR #55): `syphon_out.rs` moves to the render thread with the engine. It already publishes on the thread that owns the wgpu queue and holds no UI types, and this change keeps it that way (names and flags come in with the composition snapshot; "receiving" goes back as plain data). Merge this first.
- **add-layer-router-source** (tasks 2.x open): shares the route code but not the same lines. Either order.
- PR #54 (X-Ray effect) touches `crates/openvj-render/src/lib.rs` draw kinds and `app.rs`; no shared lines expected. Either order.

## Open questions

- Before or after the fader? The default here is before (like the Layer Router), so a hidden layer can feed a model. The other choice is the layer exactly as it sits in the mix.
- Is the right-click menu plus the Settings list enough, or do you want Resolume's way too (a Syphon screen in Output mapping), so mapped or cropped pictures can be sent?
- Should outputs have a smaller size option (say 512 or 768 px) for models that want small pictures? The default is no: the receiving app scales.
