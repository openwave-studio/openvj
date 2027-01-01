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

pub fn wrap_angle(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}
