# Tasks

## 1. Model

- [x] 1.1 `shapes.rs` in openvj-core: settings as an ISF-style input list, layouts, spread and wave maths, unit tests
- [x] 1.2 Shapes plays as a generator clip, saved with the composition, listed in Sources with a thumbnail

## 2. Renderer

- [x] 2.1 Instanced pipeline and `shapes.wgsl`: shapes as distance functions, layouts and wave in the vertex shader
- [x] 2.2 Fill, outline or both
- [x] 2.3 Colours from the active pool (lookup texture)
- [x] 2.4 Render tests: every shape in every layout draws, the wave, the pool and a count of 4,096

## 3. UI

- [x] 3.1 Clip tab parameters and menus, mappings, MIDI and OSC through the existing parameter paths
- [x] 3.2 Screenshot for the maintainer

## 4. Docs

- [x] 4.1 README "What works"

## 5. Second PR

- [x] 5.1 A setting that holds a file, a router input or a pool (`Effect::links`, see design.md)
- [x] 5.2 Image shape (PNG), with a tint towards the copy's colour
- [x] 5.3 Colours from a chosen pool, from an image and from a router input
- [x] 5.4 Pickers on the Clip tab
- [x] 5.5 Archive the change

Not done here: a cost check against Plasma on the maintainer's Mac (4,096 copies at 1080p60). No HYPE code was ported, so THIRD_PARTY_NOTICES.md is unchanged.
