# Proposal

## Why

The maintainer saw [X-Ray Mirror](https://github.com/Hashem-Al-Ghaili/xray-mirror) (a web page that draws a skull, brain and muscles over your own face from a webcam) and asked for it inside openVJ (2027-01-01). As an effect on a camera clip it gives a VJ a live, beat-reactive X-ray of whoever is in front of the camera, and it brings face tracking into openVJ, which other effects can use later.

## What Changes

- A built-in **X-Ray** effect. On a clip that shows a face (camera, Syphon, video or image) it finds one face, follows the head, and draws anatomy layers over it: **Skull**, **Brain**, **Muscles**, **Eyes** and a **Head outline**, in X-Ray Mirror's glowing look.
- Settings, all mappable like any effect parameter: the five layer switches, **Brightness**, **Real me** (how much of the real face shows through), **Feather**, **Size**, and three beat settings: **Beat glow** and **Bass glow** (the layers flash with the beat and the bass) and **Throb** (the layers swell on the beat).
- **Face tracking built in**: Google's MediaPipe face detector and face landmark models (Apache-2.0) run inside openVJ with a pure-Rust runtime, on their own thread, so the output never waits for the tracker. They ship with the app; nothing is downloaded and no video leaves the computer. Tracking only runs while an X-Ray effect is on screen.
- **Anatomy models** ship with the app: X-Ray Mirror's simplified head meshes, made from BodyParts3D. They stay data files under their own licence, with credit in THIRD_PARTY_NOTICES.md and Settings → About.
- With no face in the picture, the clip passes through unchanged.

Out of scope for this prototype: hand bones, more than one face, X-Ray Mirror's Solid look, labels, cut-away reveals and the fingertip lens, tracking GPU-decoded clips (DXV, HAP), and other effects that use the tracked face.

## Capabilities

### Modified Capabilities
- `effects`: the X-Ray effect and its face tracking.

## Touches

- crates/openvj-core: `xray.rs` (new: settings, head fit maths), `effect.rs` (register the built-in), `lib.rs`
- crates/openvj-track (new crate: face detector, landmarks, tracker thread; depends on `tract-tflite`)
- crates/openvj-render: `xray.rs`, `xray.wgsl` (new), `src/lib.rs` (a draw kind and the hook in effect chains)
- crates/openvj-app: `xray.rs` (new: feeds frames to the tracker), `src/app.rs` (two calls), `Cargo.toml`
- `assets/anatomy/`, `assets/face-tracking/` (new data files, about 4.7 MB), `scripts/bundle-macos.sh`, `THIRD_PARTY_NOTICES.md`, `README.md`
- Specs: effects
- Shared hot spots: `crates/openvj-render/src/lib.rs`, `crates/openvj-app/src/app.rs`, `README.md` (small additions in each)

## Conflicts

- PR #43 (blend mode labels) touches the UI only. None known with it; either order works.
- The in-flight changes (add-gated-envelopes, add-midi-learn, add-opendj-sync, add-parameter-animation, add-clip-autopilot-and-piano, add-layer-router-source) don't touch effect chains' drawing. None known.

## Open questions

- **Licence of the anatomy models.** X-Ray Mirror credits them as CC Attribution-Share Alike 2.1 Japan. BodyParts3D itself is now CC Attribution 4.0. We ship them as separate data files with credit, as we do the AGPL Ghost Arcade shaders. Share-alike can be read as reaching pictures rendered from the models, so a VJ publishing a recording might owe a credit. Is that acceptable, or should we rebuild the meshes from BodyParts3D's own CC BY 4.0 files?
- **Mirror**: X-Ray Mirror flips the picture like a mirror. Here the effect leaves the picture as the clip shows it, and the VJ adds Mirror if wanted. OK?
- Hands come next. Should they be part of this effect (a Hand bones switch) or their own effect?
