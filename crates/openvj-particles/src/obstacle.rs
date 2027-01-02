// Adapted from fosfora (crates/fosfora-app/src/gpu/particle/obstacle.rs at 96497a6), © 2025-2026 Kevin Raymond,
// MIT OR Apache-2.0. See the crate documentation for what was changed.

use wgpu::{Device, Queue};

/// 2D obstacle texture for particle collision.
/// Stores alpha-channel shape data. Particles test alpha against a threshold
/// and respond with bounce/stick/flow-around behavior.
pub struct ObstacleTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub width: u32,
    pub height: u32,
}

impl ObstacleTexture {
    /// Create a 1x1 transparent placeholder (no collision).
    pub fn placeholder(device: &Device, queue: &Queue) -> Self {
        let size = wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 };

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("obstacle-placeholder"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("obstacle-placeholder-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // Transparent black
        let data = [0u8; 4];
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
            size,
        );

        Self { texture, view, sampler, width: 1, height: 1 }
    }
}
