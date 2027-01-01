# Design

## Vertex shaders

openVJ draws every ISF pass with one shared vertex shader and a single full-screen triangle. A file with a `.vs` gets its own vertex stage instead:

- The `.vs` text goes through naga's GLSL front end like the fragment shader, with the same generated preamble (globals block, inputs block, so `PASSINDEX`, `RENDERSIZE` and the inputs read the same in both stages) and `isf_vertShaderInit()`, which sets `gl_Position` and `isf_FragNormCoord` for the corner being drawn.
- Passes of such a file draw a two-triangle quad, not the oversized triangle, so a shader that moves corners moves the picture's real corners.
- Varyings are declared in both files (`varying`, or `in`/`out` behind `#if __VERSION__`). openVJ rewrites them to numbered locations in declaration order, which must match between the two files; a mismatch is a load error naming the varying.
- WGSL, naga's target, cannot pass arrays or matrices between stages. A varying such as `vec2 texOffsets[5]` or `mat2 rotmat` stays a plain global in each stage, and generated code copies it to and from flat vec varyings: the file's `main` is renamed and wrapped.

The bind group layout is reflected from both stages; a binding used by either is visible to both.

## Image inputs

An input's choice is saved in the effect's existing `links` map under the input's name (`Link::File` or `Link::Router`), so compositions and effect presets carry it with no format change. At record time the ISF Visual binds, in order: `inputImage`, pictures the caller handed in by name (the transitions change's `VisualIo.pictures`), the link, then blank. A linked layer shows what a Layer Router clip reading it would show, a frame late when the layer is above the reader.

## Audio inputs

Two 1-row textures, written where the spectrum texture is written today: the waveform (256 samples, 0.5 is silence) and the spectrum (256 log-spaced bins), grey in every channel so `.r` and `.rgb` reads agree. `MAX` in the header is ignored: ISF hosts hand over whatever size they have and files sample by normalised position.
