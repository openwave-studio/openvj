//! GPU particles for openVJ's fosfora effect host.
//!
//! A fosfora particle piece is a `.pfx` file with a `particles` section and a compute
//! shader written against fosfora's particle library (`lib/particle_lib.wgsl`). That
//! library fixes what the host must provide byte for byte: the uniform block, particles as
//! four arrays in two copies, the counters and index lists, and the bind groups for the
//! flow field, trails, the neighbour grid and the reaction-diffusion or trail field.
//!
//! So this crate is fosfora's own host code, adapted rather than rewritten: the modules
//! below (all but [`build`] and [`audio`]) come from `crates/fosfora-app/src/gpu` of
//! [fosfora](https://github.com/kevinraymond/fosfora) at commit `96497a6`, © 2025-2026
//! Kevin Raymond, MIT OR Apache-2.0 (see `shaders/fosfora/LICENSE-*`). Changes: moved from
//! wgpu 27 to wgpu 30; obstacles (image, video, camera and 3D-model sources, water, fluid),
//! the XR world renderer, video, camera and model particle sources and Gaussian-splat
//! playback are cut, with 1×1 placeholders where the particle library still declares their
//! bindings; upstream's tests, which lean on its app, are replaced by `tests/pieces.rs`.
//! The code is otherwise kept as upstream has it, so its fixes can be carried over.
//!
//! [`build::build`] makes a [`system::ParticleSystem`] from a particle section. Each frame
//! the host calls [`system::ParticleSystem::prepare`], then records `dispatch` (the
//! simulation), its own passes, `render` (onto the last pass's picture) and `flip`.

// Adapted code keeps upstream's shape; these are style lints on it.
#![allow(
    clippy::too_many_arguments,
    clippy::collapsible_if,
    clippy::needless_range_loop,
    clippy::unnecessary_cast,
    clippy::new_without_default,
    clippy::type_complexity
)]

pub mod audio;
pub mod build;
pub mod compute_raster;
pub mod emitter;
pub mod flow_field;
pub mod half;
pub mod helix;
pub mod image_source;
pub mod lattice;
pub mod morph;
pub mod obstacle;
pub mod spatial_hash;
pub mod sprite;
pub mod symbiosis;
pub mod system;
pub mod text_source;
pub mod types;
pub mod volumetric;

/// An angle brought into -π..π.
pub fn wrap_angle(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}
