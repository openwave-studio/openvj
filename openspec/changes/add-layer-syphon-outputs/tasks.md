# Tasks

## 1. Model and engine
- [ ] 1.1 `syphon` flag on `Layer` and `LayerGroup`, saved only when on, an undo step; tests for save/load and for the flag following a moved or duplicated layer
- [ ] 1.2 Engine: replace the single shared output with shared pictures keyed by output, layer or group; write each where its route is written; transparent when the layer didn't draw; tests (layer picture is before the fader, BGRA, gone when not asked for)

## 2. Syphon servers
- [ ] 2.1 `syphon_out.rs`: one server per sent layer or group, created and removed with the flags, renamed with the layer, unique names; ask the engine for a picture only while that server has a client
- [ ] 2.2 Keep it free of UI types, so it can move to a render thread with the engine

## 3. UI
- [ ] 3.1 Send to Syphon in the layer and group menus; header mark, lit while received
- [ ] 3.2 Settings → Output: list of outputs under the switch, with who is receiving
- [ ] 3.3 Hide or disable these where Syphon isn't available (Linux builds)

## 4. Docs and check
- [ ] 4.1 README "What works"; `openspec archive add-layer-syphon-outputs -y`
- [ ] 4.2 The maintainer checks a downloaded build: a layer received in OBS or Synesthesia is the right way up, keeps its transparency, and a round trip back into openVJ as a Syphon source works
