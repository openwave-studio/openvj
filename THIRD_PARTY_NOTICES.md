# Third-party notices

openVJ is licensed under the GPL-3.0-or-later (see [LICENSE](LICENSE)). It includes or ships
with the following third-party software and assets, each under its own licence. The macOS app
carries this file and the licence texts below in `openVJ.app/Contents/Resources/ThirdParty/`.

## Syphon.framework (macOS app)

Syphon, © 2010 bangnoise (Tom Butterworth) & vade (Anton Marini). BSD licence, reproduced in
full in [packaging/licenses/Syphon-LICENSE.txt](packaging/licenses/Syphon-LICENSE.txt) and in
Settings → About in the app. Bundled in `Contents/Frameworks` through the
[syphon-core](https://github.com/BlueJayLouche/syphon-rs) crate (MIT).
<https://syphon.github.io>

## FFmpeg and libvpx (macOS app)

The app includes `ffmpeg` and `ffprobe` from [FFmpeg](https://ffmpeg.org) 7.1.1, built by
[scripts/build-ffmpeg-macos.sh](scripts/build-ffmpeg-macos.sh) as a decode-only build under the
GNU Lesser General Public License version 2.1 or later (no GPL or non-free parts), statically
linked with [libvpx](https://chromium.googlesource.com/webm/libvpx) 1.15.0 (BSD licence and patent
grant). openVJ runs them as separate programs. The licence texts, the exact configure flags and
the source offer are in `Contents/Resources/ThirdParty/FFmpeg/`. FFmpeg is a trademark of Fabrice
Bellard.

## Ghost Arcade ISF shaders

The 364 shaders in [shaders/ghost-arcade](shaders/ghost-arcade) come from
[Ghost Arcade](https://github.com/riskcapital/ghost-arcade), © Risk Capital Media LLC and the
Ghost Arcade contributors, under the GNU Affero General Public License v3.0. Their licence and a
NOTICE crediting the author of every file are in that folder, and in
`Contents/Resources/shaders/ghost-arcade/` in the app. openVJ loads them at runtime as data files
and doesn't change them. Shaders derived from Shadertoy or other non-commercial sources are left
out.

## fosfora audio analysis, kick model and build-up and drop detector

openVJ's finer audio analysis (`crates/openvj-audio/src/detail.rs`, `kick.rs`, `loudness.rs` and
`structure.rs`) includes code
ported from [fosfora](https://github.com/kevinraymond/fosfora), © 2025-2026 Kevin Raymond: the
kick detector and its trained model (`kick_model.json`, included unchanged), the key detector,
the loudness meter, the build-up and drop detector, the zero-crossing rate, and the band and
brightness scales. fosfora is dual-licensed MIT or Apache-2.0; openVJ uses it
under the MIT licence, reproduced in
[packaging/licenses/fosfora-LICENSE-MIT.txt](packaging/licenses/fosfora-LICENSE-MIT.txt). The
Creative Commons tracks the kick model was trained on are credited in
[crates/openvj-audio/KICK_MODEL.md](crates/openvj-audio/KICK_MODEL.md). The key profiles are
those of Faraldo et al. (2016), derived from annotated electronic music.

## GL Transitions

The 495 transitions in [shaders/gl-transitions](shaders/gl-transitions) come from
[gl-transitions](https://github.com/gl-transitions/gl-transitions), © 2017-present gl-transitions
contributors, under the MIT licence. Each file names its author in its header. Two files carry
their own licence and notice in their header: `InvertedPageCurl.glsl` (BSD 3 Clause,
© 2010 Hewlett-Packard Development Company, L.P.) and, left out because it doesn't load yet,
`StereoViewer.glsl` (BSD 2 Clause, © 2016 Theodore K Schundler). The folder holds the licence and
a NOTICE listing every file, also in `Contents/Resources/shaders/` in the app. openVJ loads them
at runtime as data files and doesn't change them.

## Vidvox and Gnomalab ISF shaders

The 319 shaders in [shaders/vidvox](shaders/vidvox) come from Vidvox's
[ISF-Files](https://github.com/Vidvox/ISF-Files) collection, © Vidvox and the ISF contributors.
The 24 effects in [shaders/gnomalab](shaders/gnomalab) come from the
[VDMX ISF Effects Suite](https://github.com/Gnomalab/VDMX-ISF-Effects-Suite), © 2026 Juan José
Fernández Rivero (Gnomalab). Both are under the MIT licence. Each folder holds its licence and a
NOTICE listing every file, also in `Contents/Resources/shaders/` in the app. openVJ loads them at
runtime as data files and doesn't change them. 65 of the Vidvox files are transitions, several
of them ISF ports of gl-transitions.

## fosfora effects

The 57 pieces in [shaders/fosfora](shaders/fosfora) (`.pfx` files and the WGSL shaders they name),
the shared shader libraries in `shaders/fosfora/shaders/lib` and the bloom, composite and particle
shaders in `shaders/fosfora/shaders/builtin` come unchanged from
[fosfora](https://github.com/kevinraymond/fosfora), © 2025-2026 Kevin Raymond, under the MIT
licence or the Apache licence 2.0, at your choice. The folder holds both licence texts and a NOTICE
listing every piece, also in `Contents/Resources/shaders/` in the app. openVJ loads the pieces at
runtime as data files and compiles the libraries, the finish and fosfora's shader preamble
(`crates/openvj-render/src/fosfora_preamble.wgsl`, copied from fosfora's effect loader) into the
app. The host that draws them (`crates/openvj-render/src/fosfora.rs`) follows fosfora's pass
executor and post-processing. The four pictures in `shaders/fosfora/images`, which some particle
pieces are made of, are fosfora's scaled from 2048 to 1024 pixels.

The GPU particle system that runs the particle pieces, `crates/openvj-particles`, is fosfora's own
(`crates/fosfora-app/src/gpu/particle`, `lattice.rs`, `helix.rs` and `volumetric.rs`), adapted:
moved to wgpu 30, with obstacles, the XR renderer, video, camera and 3D-model sources and
Gaussian-splat playback left out. Each file names its origin, and the crate's documentation lists
the changes.

## Analogue looks from vhs-productions

The VHS Tape, CRT, Weak Signal, Static, Vertical Roll, Sync Tear, Digital Glitch, Ordered Dither,
Halftone, Thermal Camera, Colourizer and Lens Finish effects (in
[crates/openvj-core/effects](crates/openvj-core/effects)) are ported from the shaders of
[vhs-productions](https://github.com/dmitrykurash/vhs-productions), © 2026 Dmitry Kurash, under the
MIT licence, reproduced in
[packaging/licenses/vhs-productions-LICENSE.txt](packaging/licenses/vhs-productions-LICENSE.txt).
The editor they come from runs at <https://www.vhs.productions>. Their noise functions are Dave
Hoskins' "Hash without Sine" (MIT, © 2014 David Hoskins).

## X-Ray effect: anatomy models and face tracking models

The X-Ray effect is rebuilt from [X-Ray Mirror](https://github.com/Hashem-Al-Ghaili/xray-mirror),
© 2026 Hashem Al-Ghaili, under the MIT licence: its glow shader and the way it fits the models
to a face.

- **Anatomy models** ([assets/anatomy](assets/anatomy)): X-Ray Mirror's simplified head meshes,
  made from BodyParts3D, © The Database Center for Life Science, licensed under CC
  Attribution-Share Alike 2.1 Japan (<https://creativecommons.org/licenses/by-sa/2.1/jp/>).
  openVJ loads them at runtime as data files. See the NOTICE in that folder.
- **Face tracking models** ([assets/face-tracking](assets/face-tracking)): the BlazeFace
  short-range detector and Face Mesh V2 from Google's MediaPipe Face Landmarker, under the
  Apache License 2.0, unchanged. They run through [tract](https://github.com/sonos/tract) (MIT or
  Apache-2.0).

Both folders are in `Contents/Resources/assets/` in the app.

## Fonts

- **Inter Tabular**: [Inter](https://github.com/rsms/inter) by Rasmus Andersson, with tabular
  digits made the default, under the SIL Open Font License 1.1
  ([OFL.txt](crates/openvj-app/ui/fonts/OFL.txt)).

## Libraries

- [lactea](https://github.com/M0Rf30/lactea) plays MilkDrop presets, under the MIT licence (or
  Apache-2.0, at your option). It includes code derived from MilkDrop 2 by Ryan Geiss, released
  under a BSD-3-Clause licence; see lactea's THIRD_PARTY_NOTICES.md in its source package.
- [Slint](https://slint.dev) is used under its GPL-3.0 licence.
- [Ableton Link](https://github.com/Ableton/link), through the
  [rusty_link](https://crates.io/crates/rusty_link) crate, under the GPL-2.0-or-later.
- [wgpu](https://wgpu.rs), naga, cpal, rustfft, nokhwa, midir, roxmltree, image and the other Rust
  crates listed in [Cargo.lock](Cargo.lock) are compiled into openVJ under their own licences
  (mostly MIT and/or Apache-2.0). Each crate's licence is in its source package on
  [crates.io](https://crates.io).

## Acknowledgements

- **Import from Shadertoy** uses the [Shadertoy.com API](https://www.shadertoy.com/howto) with the
  user's own key. No Shadertoy shaders are bundled: imported shaders keep their author's credit,
  link and licence (CC BY-NC-SA 3.0 unless the author states otherwise) in their file header.

- [Varda](https://github.com/im-knots/varda) (MIT) is the reference for openVJ's projection
  mapping, its camera input design and the ISF binding style it accepts.
- [Resolume](https://resolume.com) is the model for openVJ's workflow and file formats. openVJ is
  not affiliated with or endorsed by Resolume.
