# Proposal

## Why

Nine of the 25 bundled Fosfora pieces read three audio values openVJ doesn't measure, so they run calmer than their author wrote them. Astrolabe, Bezel, Fenestra, Reticle and Tessera tighten or speed up with **build-up** (the tension of a riser before a drop) and slam on **drop**; Intarsia and Limn flash on drop; Beam blurs and Frost sparkles with the **zero-crossing rate** (how hissy the sound is). The fosfora host sends zero for all three. fosfora measures them with code under the same licence as the kick model openVJ already ports, so the same detectors can run here.

## What Changes

- **Build-up**: a 0–1 tension value that rises over the seconds of a riser (getting louder, brighter, busier, with the sub bass pulled out) and falls back after it. Ported from fosfora's structure detector.
- **Drop**: a pulse on the frame a drop lands: a build-up held for a few seconds, then a loudness jump with the sub bass coming back. At most one every 16 seconds. Ported from the same detector.
- **Zero-crossing rate**: how often the waveform crosses zero, on the Brightness scale (low for bass and pure tones, high for hiss and cymbals).
- To feed the detector, openVJ measures **loudness** the broadcast way (BS.1770 momentary and short-term, ported from fosfora) and the sub bass level before auto-gain. Both are shifted so the loudest recent passage sits at a fixed level, because openVJ doesn't know the input's gain (the same reason the kick model's input is scaled).
- The fosfora host fills `zcr`, `buildup` and `drop` from these instead of zero.

- **Mapping sources** (added after the first draft): Build-up and Drop join the AUDIO DETAIL group of the map ▾ menu. Drop, as a source, is 1 when a drop lands and falls back over about a second.

Out of scope: lamps for build-up and drop, fosfora's section-change value (it needs MFCCs, and no bundled piece reads it), showing loudness anywhere, and the other values fosfora has that no bundled piece reads (pitch, stereo, harmonic/percussive split, timbre).

## Capabilities

### Modified Capabilities
- `audio-analysis`: build-up, drop and zero-crossing rate.
- `effects`: fosfora shaders read the three values.
- `parameter-modulation`: Build-up and Drop sources.

## Touches

- crates/openvj-audio: new `loudness.rs` (fosfora's loudness meter, mono) and `structure.rs` (fosfora's build-up and drop machine); `detail.rs` (three `Detail` fields, zero-crossing rate, the tracker's inputs); `lib.rs` (modules)
- crates/openvj-core: `modulation.rs` (`AudioDetail` gains `zcr`, `buildup`, `drop`)
- crates/openvj-render: `fosfora.rs` (three lines in `block()`), one test
- crates/openvj-app: `src/app.rs` (copy three values)
- THIRD_PARTY_NOTICES.md, README.md, CHANGELOG.md
- Specs: audio-analysis, effects
- Shared type: `AudioDetail` gains three fields; every `..Default::default()` user keeps compiling.

## Conflicts

- PR #68 (fosfora host) adds `crates/openvj-render/src/fosfora.rs`, which this change edits. This branch is built on #68's; merge #68 first.
- PR #69 (show thread) touches `app.rs` elsewhere and keeps `ModInputs` plain `Copy` data, which this does too. Either order.
- add-gated-envelopes, add-parameter-animation (not started): Build-up and Drop would be natural sources and triggers there. No file overlap yet.

## Open questions

- **How good is the drop?** fosfora's own notes say its drop trigger finds about a quarter of hand-labelled drops and is right about a quarter of the times it fires, and that tuning can't fix it; build-up is much better (it separates the 8 seconds before a drop from ordinary music well). This change ports both as they are, so the pieces behave as in fosfora. Worth listening for on the maintainer's music.
- **Mapping sources.** Build-up and Drop were added to the map ▾ menu on the coordinator's call, not the maintainer's; easy to take out if unwanted. Drop as a trigger for gated envelopes is left to that change.
- **One-frame drop.** fosfora hands its shaders the drop as a single-frame pulse, and the pieces are written for that, so openVJ does the same.
