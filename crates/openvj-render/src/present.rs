//! Draws a finished picture onto a window surface: scaled to fit with black bars, with the
//! output mapping outlines over it while the mapping window is open.
//!
//! The show thread presents the output windows with this, so they don't wait for the
//! interface to draw.

use std::collections::HashMap;

use wgpu::util::DeviceExt;

use crate::Target;

/// The outline colour: the interface's accent (`#4fe6da`).
const ACCENT: [f32; 4] = [0.31, 0.902, 0.855, 1.0];
/// Outline width and the size of the point marker, in window pixels.
const LINE_WIDTH: f32 = 2.0;
const POINT_RADIUS: f32 = 8.0;
const POINT_WIDTH: f32 = 3.0;

const SHADER: &str = r#"
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// One triangle that covers the viewport.
@vertex
fn vs_picture(@builtin(vertex_index) i: u32) -> Corner {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Corner;
    out.position = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs_picture(in: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(picture, picture_sampler, in.uv).rgb, 1.0);
}

@vertex
fn vs_line(@location(0) position: vec2<f32>) -> @builtin(position) vec4<f32> {
    return vec4<f32>(position, 0.0, 1.0);
}

@fragment
fn fs_line() -> @location(0) vec4<f32> {
    return vec4<f32>(ACCENT);
}
"#;

/// What to draw over the picture, in the picture's own pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlay {
    /// Closed outlines, each a list of corners.
    pub outlines: Vec<Vec<[f32; 2]>>,
    /// The point being edited, marked with a ring.
    pub point: Option<[f32; 2]>,
}

impl Overlay {
    pub fn is_empty(&self) -> bool {
        self.outlines.is_empty() && self.point.is_none()
    }
}

/// Where a picture of `source` pixels sits in a window of `window` pixels when it is scaled
/// to fit: `(x, y, width, height)`.
pub fn fit(source: (u32, u32), window: (u32, u32)) -> (f32, f32, f32, f32) {
    let (sw, sh) = (source.0.max(1) as f32, source.1.max(1) as f32);
    let (ww, wh) = (window.0.max(1) as f32, window.1.max(1) as f32);
    let scale = (ww / sw).min(wh / sh);
    let (w, h) = (sw * scale, sh * scale);
    ((ww - w) / 2.0, (wh - h) / 2.0, w, h)
}

/// Triangles (in clip space of the fitted picture) for the overlay's lines. `scale` is
/// window pixels per picture pixel.
fn overlay_vertices(overlay: &Overlay, source: (u32, u32), scale: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    let clip = |p: [f32; 2]| [p[0] / source.0.max(1) as f32 * 2.0 - 1.0, 1.0 - p[1] / source.1.max(1) as f32 * 2.0];
    let mut segment = |a: [f32; 2], b: [f32; 2], width: f32| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= f32::EPSILON {
            return;
        }
        // Half the width, in picture pixels, across the line.
        let half = width / scale.max(1e-6) / 2.0;
        let (nx, ny) = (-dy / len * half, dx / len * half);
        let corners = [[a[0] + nx, a[1] + ny], [a[0] - nx, a[1] - ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny]];
        for i in [0, 1, 2, 2, 1, 3] {
            out.push(clip(corners[i]));
        }
    };
    for outline in &overlay.outlines {
        for (i, a) in outline.iter().enumerate() {
            segment(*a, outline[(i + 1) % outline.len()], LINE_WIDTH);
        }
    }
    if let Some([x, y]) = overlay.point {
        const STEPS: usize = 24;
        let r = POINT_RADIUS / scale.max(1e-6);
        let at = |i: usize| {
            let a = i as f32 / STEPS as f32 * std::f32::consts::TAU;
            [x + a.cos() * r, y + a.sin() * r]
        };
        for i in 0..STEPS {
            segment(at(i), at(i + 1), POINT_WIDTH);
        }
    }
    out
}

/// A window surface's current frame: its view, format and size in pixels.
#[derive(Clone, Copy)]
pub struct Window<'a> {
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub size: (u32, u32),
}

/// Draws pictures onto window surfaces.
pub struct Presenter {
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    line_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    /// Per surface format: the picture pipeline and the line pipeline.
    pipelines: HashMap<wgpu::TextureFormat, (wgpu::RenderPipeline, wgpu::RenderPipeline)>,
}

impl Presenter {
    pub fn new(device: &wgpu::Device) -> Self {
        let accent = format!("vec4<f32>({:?}, {:?}, {:?}, {:?})", ACCENT[0], ACCENT[1], ACCENT[2], ACCENT[3]);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("openvj present"),
            source: wgpu::ShaderSource::Wgsl(SHADER.replace("vec4<f32>(ACCENT)", &accent).into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("openvj present layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("openvj present pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let line_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("openvj present line layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("openvj present sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { shader, layout, pipeline_layout, line_layout, sampler, pipelines: HashMap::new() }
    }

    fn pipelines(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> &(wgpu::RenderPipeline, wgpu::RenderPipeline) {
        self.pipelines.entry(format).or_insert_with(|| {
            let targets = [Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })];
            let picture = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("openvj present picture"),
                layout: Some(&self.pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vs_picture"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some("fs_picture"),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            });
            let lines = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("openvj present lines"),
                layout: Some(&self.line_layout),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vs_line"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<[f32; 2]>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                    })],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some("fs_line"),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            });
            (picture, lines)
        })
    }

    /// Records the passes that clear `window` to black and draw `source` fitted into it, with
    /// `overlay` on top.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &Target,
        window: &Window<'_>,
        overlay: &Overlay,
    ) {
        let Window { view: window, format, size } = *window;
        let source_size = (source.width, source.height);
        let (x, y, w, h) = fit(source_size, size);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("openvj present"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source.view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let vertices = overlay_vertices(overlay, source_size, w / source_size.0.max(1) as f32);
        let line_buffer = (!vertices.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("openvj present lines"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
        let (picture, lines) = self.pipelines(device, format);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("openvj present"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: window,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if w < 1.0 || h < 1.0 {
            return;
        }
        pass.set_viewport(x, y, w, h, 0.0, 1.0);
        pass.set_pipeline(picture);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
        if let Some(buffer) = &line_buffer {
            pass.set_pipeline(lines);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_centres_the_picture_with_bars() {
        // A 16:9 picture in a 4:3 window: bars above and below.
        let (x, y, w, h) = fit((1920, 1080), (800, 600));
        assert_eq!((x, w), (0.0, 800.0));
        assert_eq!(h, 450.0);
        assert_eq!(y, 75.0);
        // And in a wider window: bars left and right.
        let (x, y, w, h) = fit((1920, 1080), (2000, 540));
        assert_eq!((y, h), (0.0, 540.0));
        assert_eq!(w, 960.0);
        assert_eq!(x, 520.0);
    }

    #[test]
    fn outlines_become_two_triangles_a_side() {
        let square = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        let overlay = Overlay { outlines: vec![square], point: None };
        let v = overlay_vertices(&overlay, (100, 100), 1.0);
        assert_eq!(v.len(), 4 * 6);
        // The top edge is LINE_WIDTH pixels thick around y = 0, which is 1.0 in clip space.
        let half = LINE_WIDTH / 2.0 / 100.0 * 2.0;
        assert!((v[0][1] - (1.0 - half)).abs() < 1e-5, "{:?}", v[0]);
        assert!((v[1][1] - (1.0 + half)).abs() < 1e-5, "{:?}", v[1]);
        assert!(Overlay::default().is_empty());
        assert!(overlay_vertices(&Overlay::default(), (100, 100), 1.0).is_empty());
    }

    #[test]
    fn the_point_marker_is_a_ring() {
        let overlay = Overlay { outlines: Vec::new(), point: Some([50.0, 50.0]) };
        assert_eq!(overlay_vertices(&overlay, (100, 100), 2.0).len(), 24 * 6);
    }
}
