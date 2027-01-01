# Tasks

Each group is its own PR. Tell the render-touching threads before opening PR 1 and after each merge.

## 1. Split lib.rs (moves only)
- [x] 1.1 `mix.rs`, `effects.rs`, `media.rs`, `recorder.rs` (submit, readback) and `tests.rs`; the types and `Engine::new` stay in `lib.rs`; no behaviour or signature change
- [x] 1.2 All tests pass untouched; `last_pass_count` unchanged

## 2. Recorder steps and Send
- [x] 2.1 Custom steps in the recorder; `Draw::Milk` and `Draw::Xray` become Custom steps
- [x] 2.2 `Arc` for compiled effects; `Engine: Send` check

## 3. Visual interface
- [ ] 3.1 `Visual`, `VisualIo`, `FrameCx`, the registry and the instance store
- [ ] 3.1b `Pool`; effect chains, overlays and HDR stand-ins lease from it
- [ ] 3.2 Port ISF effects and generators, built-in generators, media and the Layer Router
- [ ] 3.3 Port MilkDrop, Shapes and X-ray; remove their hooks from the mixer

## 4. Resolution per clip
- [ ] 4.1 `Clip::resolution` (Full, Half, Quarter), saved only when not Full; the Clip tab choice for generator clips
- [ ] 4.2 Render test: a Half clip leases a half-size picture and fills the layer
- [ ] 4.3 README.md ("What works", crate map), CHANGELOG.md; archive this change
