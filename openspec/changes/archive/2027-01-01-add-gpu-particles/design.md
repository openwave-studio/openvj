# Design

## Adapt fosfora's Rust, don't rewrite it

A fosfora simulation shader is compiled with `lib/particle_lib.wgsl` in front of it. That library fixes everything the host must provide: a 992-byte `ParticleUniforms` block, particles as four `vec4f` arrays in two copies (read one, write the other), counters, alive and dead index lists, an aux buffer of home positions, and bind groups 1 to 4 (flow field and obstacle pictures, trail ring, neighbour grid, reaction-diffusion or trail field). The host code that matches it is about 9,000 lines in fosfora (`gpu/particle/system.rs`, `compute_raster.rs`, `spatial_hash.rs`, `flow_field.rs`, `types.rs`, plus `lattice.rs`, `helix.rs`, `volumetric.rs`).

Choice: copy those files at the pinned commit into `crates/openvj-particles`, move them from wgpu 27 to wgpu 30, and cut what openVJ doesn't use (obstacle sources, water, fluid, XR world render, video, camera and model sources, the splat loader). Bindings the library declares unconditionally (obstacle, water and fluid pictures) stay as 1×1 placeholders. Each file keeps a header naming its origin and licence. Rejected: a fresh, smaller host. It would have to reproduce the same layouts byte for byte anyway, and every difference would be a piece that looks wrong with nobody able to say why.

The crate knows nothing of openVJ's composition: it takes a parsed particle section, shader sources, a frame's values, and records into a `wgpu::CommandEncoder`. openvj-render depends on it; openvj-core does not.

## Where the section is parsed

openvj-core keeps the `particles` section as the JSON it was read as (`Pfx::particles`), with the text of the shaders it names and the paths of its pictures. The typed `ParticleDef` lives in openvj-particles next to the uniform structs it fills. Core stays free of GPU types, and the library, presets and mapping keep seeing an ordinary effect.

## Where particles are drawn

As in fosfora's layer: each frame the simulation is stepped (compute), the piece's passes run, the particles are drawn onto the last pass's picture (sprites blend over it; the compute rasteriser resolves onto it), and then the finish runs. A pass that lists `@particles.velocity` reads the rasteriser's velocity picture. Lattice and Helix replace the particle draw with the volume ray marcher. All of it is one `Draw::Custom` step, like the shader pieces.

## Counts and quality

`max_count × quality`, capped by the file's `max_scaled_count` and the device's storage-buffer limit, as in fosfora's `build.rs`. Thumbnails and the preview monitor get their own small systems (each clip slot is its own Visual), so they use a fixed low count. Tests run at the lowest quality because CI draws on a CPU.

## Audio

The particle uniform block takes the same values as the fragment block, from `ModInputs.detail` and the tempo clock, scaled by Reactivity. Values openVJ lacks read fosfora's neutral values (zero; pan centred).

## Tests

fosfora's unit tests for this code were not carried over: most of them exercise the parts that were cut or reach into fosfora's app. Two tests stand in for them. `crates/openvj-particles/tests/pieces.rs` builds every bundled particle piece, steps it 45 frames and checks that nothing fails validation and that it draws; openvj-render's `fosfora_pack_renders` draws every piece of the pack through the host, finish included.
