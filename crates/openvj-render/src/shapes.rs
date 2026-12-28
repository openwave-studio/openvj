//! Drawing the Shapes generator (see `openvj_core::shapes` and `shapes.wgsl`): one instanced
//! draw of every copy into a scratch target, premultiplied, then a pass that hands the
//! picture on with straight alpha like every other clip.

use openvj_core::shapes::{MAX_SHAPES, ShapesFrame};
use openvj_core::{ColourPool, Effect, ModInputs};

use super::{Engine, HDR, LDR, Pass, Pipeline, TRANSPARENT, Target, Uniforms};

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
    /// Keeps the pool strip showing `pool`. Called once a frame with the active pool.
    pub(super) fn show_pool(&mut self, pool: &ColourPool) {
        if self.pool_strip.shown.as_ref() == Some(pool) {
            return;
        }
        let texels = pool.strip(STRIP as usize);
        self.queue.write_texture(
            self.pool_strip.texture.as_image_copy(),
            bytemuck::cast_slice(&texels),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(STRIP * 4), rows_per_image: Some(1) },
            wgpu::Extent3d { width: STRIP, height: 1, depth_or_array_layers: 1 },
        );
        self.pool_strip.shown = Some(pool.clone());
    }

    /// The passes that draw a Shapes clip into `target`.
    pub(super) fn shapes_passes(
        &mut self,
        passes: &mut Vec<Pass>,
        generator: &Effect,
        inputs: &ModInputs,
        target: &Target,
    ) {
        let frame = ShapesFrame::new(&generator.values(inputs), inputs);
        let size = (target.width, target.height);
        let device = &self.device;
        let scratch = self
            .hdr_stand_ins
            .entry(size)
            .or_insert_with(|| Target::new(device, "isf stand-in", size.0, size.1, HDR))
            .clone();
        let count = frame.count.min(MAX_SHAPES);
        let uniforms = Uniforms {
            res: [size.0 as f32, size.1 as f32],
            params: [count as f32, frame.size, frame.spacing, frame.rotation],
            kind: frame.shape | frame.layout << 8 | frame.style << 16 | frame.wave << 24,
            mode: frame.spread | frame.cycle << 8,
            opacity: frame.phase,
            opaque_base: frame.waves,
            crop: [frame.scale_depth, frame.spin_depth, frame.fade_depth, frame.push_depth],
            ..Default::default()
        };
        let mut draw = Pass::builtin(
            Some(Pipeline::Shapes),
            &scratch,
            TRANSPARENT,
            uniforms,
            Some(self.pool_strip.view.clone()),
            None,
        );
        draw.vertices = 6;
        // Sphere draws its far half, then its near half.
        draw.instances = if frame.layout == 5 { count * 2 } else { count };
        passes.push(draw);
        passes.push(Pass::builtin(
            Some(Pipeline::Unpremultiply),
            target,
            TRANSPARENT,
            Uniforms::default(),
            Some(scratch.view.clone()),
            None,
        ));
    }
}
