# Tasks

## 1. Read fosfora files
- [ ] 1.1 core `fosfora.rs`: parse `.pfx` into an EffectDef with its fosfora part; refuse particles and too many inputs
- [ ] 1.2 `effect_folders.rs`: find `.pfx`, load the shaders, stamp them for hot reload
- [ ] 1.3 library: pack name, audio-reactive flag, starter picks

## 2. Draw them
- [ ] 2.1 render `fosfora.rs`: preamble, libraries, `check_effect` for WGSL
- [ ] 2.2 FosforaVisual: value block, pass graph with feedback, repeats and scaled passes, rates
- [ ] 2.3 Audio pictures: waveform, spectrum, spectrum history
- [ ] 2.4 Finish: bloom, fringe, tone map, vignette, grain; alpha for overlays
- [ ] 2.5 `@backdrop` pieces as effects

## 3. Ship the pack
- [ ] 3.1 `scripts/import-isf-packs.py --only fosfora` at a pinned commit; shaders/fosfora with the 25 shader pieces
- [ ] 3.2 Test: every bundled piece loads and renders a non-blank picture
- [ ] 3.3 THIRD_PARTY_NOTICES.md, About credits, README "What works", CHANGELOG
- [ ] 3.4 Archive the change
