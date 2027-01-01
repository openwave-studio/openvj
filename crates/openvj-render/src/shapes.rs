//! Drawing the Shapes generator (see `openvj_core::shapes` and `shapes.wgsl`): one instanced
//! draw of every copy into a scratch target, premultiplied, then a pass that hands the
//! picture on with straight alpha like every other clip.

use openvj_core::shapes::{LINK_IMAGE, LINK_PICTURE, LINK_POOL, MAX_SHAPES, SHAPE_IMAGE, ShapesFrame};
use openvj_core::{ColourPool, ColourPools, Effect, Link};

use super::{Engine, HDR, LDR, Pass, Pipeline, TRANSPARENT, Target, Uniforms};
use crate::visual::{FrameCx, Visual, VisualIo};

/// Texels in the colour pool strip.
const STRIP: u32 = 256;

/// The colour pool as a texture, and the pool it was made from.
pub(super) struct PoolStrip {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    shown: Option<ColourPool>,
}

impl PoolStrip {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("colour pool strip"),
            size: wgpu::Extent3d { width: STRIP, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view, shown: None }
    }
}

/// The Shapes pipelines: the instanced draw (alpha blended, into HDR) and the pass that
/// turns its premultiplied picture into straight alpha.
pub(super) fn pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
) -> Vec<((Pipeline, wgpu::TextureFormat), wgpu::RenderPipeline)> {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("openvj shapes"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shapes.wgsl").into()),
    });
    let make = |vs: &str, fs: &str, format, blend| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
    vec![
        ((Pipeline::Shapes, HDR), make("vs_shapes", "fs_shapes", HDR, over)),
        ((Pipeline::Unpremultiply, HDR), make("vs_full", "fs_unpremultiply", HDR, None)),
        ((Pipeline::Unpremultiply, LDR), make("vs_full", "fs_unpremultiply", LDR, None)),
    ]
}

impl Engine {
    /// Keeps a strip for every pool of the composition. Called once a frame; only pools
    /// that changed are uploaded.
    pub(super) fn show_pools(&mut self, pools: &ColourPools) {
        self.pool_strips.truncate(pools.pools.len());
        while self.pool_strips.len() < pools.pools.len() {
            self.pool_strips.push(PoolStrip::new(&self.gpu.device));
        }
        for (strip, pool) in self.pool_strips.iter_mut().zip(&pools.pools) {
            if strip.shown.as_ref() == Some(pool) {
                continue;
            }
            let texels = pool.strip(STRIP as usize);
            self.gpu.queue.write_texture(
                strip.texture.as_image_copy(),
                bytemuck::cast_slice(&texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(STRIP * 4), rows_per_image: Some(1) },
                wgpu::Extent3d { width: STRIP, height: 1, depth_or_array_layers: 1 },
            );
            strip.shown = Some(pool.clone());
        }
        self.active_pool = pools.active.min(pools.pools.len().saturating_sub(1));
    }
}

/// The strip of the pool a Shapes clip picks from: the one it names, else the active one.
fn pool_view(strips: &[PoolStrip], active: usize, generator: &Effect) -> Option<wgpu::TextureView> {
    let named = match generator.links.get(LINK_POOL) {
        Some(Link::Pool { name }) => strips.iter().find(|s| s.shown.as_ref().is_some_and(|p| p.name == *name)),
        _ => None,
    };
    named.or_else(|| strips.get(active)).map(|s| s.view.clone())
}

/// A Shapes clip: one instanced draw of every copy into a leased picture, premultiplied,
/// then a pass that hands the result to `io.dst`. It keeps nothing between frames.
pub(crate) struct ShapesVisual;

impl Visual for ShapesVisual {
    /// `None` when there is nothing to draw: the Image shape with no file chosen yet.
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target> {
        let VisualIo { fx: generator, inputs, .. } = *io;
        let target = io.dst?;
        let frame = ShapesFrame::new(&generator.values(inputs), inputs);
        let size = (target.width, target.height);
        let scratch = cx.pool.lease(&cx.gpu.device, size.0, size.1, HDR);
        // Colours: a picture's pixels at each copy's place, or picks from a pool.
        let picture = match generator.links.get(LINK_PICTURE) {
            Some(Link::File { path }) => Some(cx.assets.imported_view(cx.gpu, path)),
            Some(Link::Router { input }) => cx.routes.get(input).map(|r| r.view.clone()),
            _ => None,
        };
        let from_picture = picture.is_some();
        let colours = picture.or_else(|| pool_view(cx.strips, cx.active_pool, generator));
        let image = match generator.links.get(LINK_IMAGE) {
            Some(Link::File { path }) if frame.shape == SHAPE_IMAGE => Some(cx.assets.imported_view(cx.gpu, path)),
            _ => None,
        };
        if frame.shape == SHAPE_IMAGE && image.is_none() {
            // The Image shape with no file chosen yet draws nothing.
            return None;
        }
        let count = frame.count.min(MAX_SHAPES);
        let uniforms = Uniforms {
            res: [size.0 as f32, size.1 as f32],
            params: [count as f32, frame.size, frame.spacing, frame.rotation],
            kind: frame.shape | frame.layout << 8 | frame.style << 16 | frame.wave << 24,
            mode: frame.spread | frame.cycle << 8,
            opacity: frame.phase,
            opaque_base: frame.waves,
            uv_scale: [from_picture as u8 as f32, frame.tint],
            crop: [frame.scale_depth, frame.spin_depth, frame.fade_depth, frame.push_depth],
            ..Default::default()
        };
        let mut draw = Pass::builtin(Some(Pipeline::Shapes), &scratch, TRANSPARENT, uniforms, colours, image);
        draw.vertices = 6;
        // Sphere draws its far half, then its near half.
        draw.instances = if frame.layout == 5 { count * 2 } else { count };
        cx.passes.push(draw);
        cx.passes.push(Pass::builtin(
            Some(Pipeline::Unpremultiply),
            target,
            TRANSPARENT,
            Uniforms::default(),
            Some(scratch.view.clone()),
            None,
        ));
        cx.pool.release(&scratch);
        Some(target.clone())
    }
}
