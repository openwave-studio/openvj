# Tasks

## 1. Vertex shaders
- [x] 1.1 core: read the `.vs` beside a file into the effect definition; reload when it changes; drop the ".vs isn't supported" error
- [x] 1.2 render: compile the vertex stage (preamble, `isf_vertShaderInit`, varyings incl. arrays and matrices), quad draw, bindings visible to both stages
- [x] 1.3 Tests: a varying reaches the fragment stage; a corner-moving shader; every Vidvox `.vs` file renders

## 2. ISF audio inputs
- [x] 2.1 core: `audio` and `audioFFT` input types (no channels, no picker)
- [x] 2.2 render: waveform and spectrum textures, bound by input name; test

## 3. Image inputs (after the shader-transitions shared part is on main)
- [x] 3.1 core: drop the "image input isn't supported" error for non-transition files
- [x] 3.2 render: bind an input's link (file or routed picture); test
- [x] 3.3 app: picker rows on effect cards and generator clips; file dialog; undo

## 4. Packs and docs
- [x] 4.0 First re-import with groups 1 and 2: 241 Vidvox files (was 196)
- [x] 4.1 Fix what stops the six remaining files, where small (bool inputs named `r`, `g`, `b`; VDMX's `_inputImage_imgRect`; three files with GLSL errors stay out)
- [x] 4.2 Re-import both packs; `bundled_shaders_render`; NOTICE files
- [x] 4.3 README.md ("What works", the ISF support paragraph), CHANGELOG.md
- [x] 4.4 `openspec archive complete-isf-inputs -y`, `openspec validate --all --strict`
