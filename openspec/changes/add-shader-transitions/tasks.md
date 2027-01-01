# Tasks

## 1. Two-picture Visuals
- [ ] 1.1 Render: bind every ISF image input by name; `VisualIo.pictures` and `progress`; unbound image inputs read blank
- [ ] 1.2 Core: `EffectDef::is_transition`, transitions list in the effect library, kept out of effects, sources and library items; folder scan loads them
- [ ] 1.3 Core: gl-transitions parser (`gl_transition.rs`): uniforms, defaults, `@range` / `@color` / `@param`, wrapper GLSL; tests

## 2. Clip transitions
- [ ] 2.1 Core: `ClipTransition::Shader`, `LayerFrame` carries the transition; save/load, undo; tests
- [ ] 2.2 Render: layer mix through the transition Visual, crossfade fallback; render tests (wipe halves, missing file)
- [ ] 2.3 App: Transition picker with picks, all and search; settings rows under Length

## 3. Packs and docs
- [ ] 3.1 `scripts/import-isf-packs.py`: gl-transitions pack (pinned commit, LICENSE, NOTICE.md), re-import Vidvox for the start/end image files; `bundled_shaders_render`
- [ ] 3.2 THIRD_PARTY_NOTICES.md, Settings → About, README.md ("What works"), CHANGELOG.md
- [ ] 3.3 `openspec archive add-shader-transitions -y`; `openspec validate --all --strict`
