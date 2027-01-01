//! Drawing the X-Ray effect (see `openvj_core::xray` and `xray.wgsl`): in one render pass,
//! the input picture, a dark veil in the shape of the head, then each anatomy layer with
//! additive blending. Where no head is tracked the effect isn't drawn at all.
//!
//! The meshes are X-Ray Mirror's simplified BodyParts3D models, read once from
//! `assets/anatomy` (16-bit positions and indices; normals are worked out here).

// Small matrix maths reads best with indices.
#![allow(clippy::needless_range_loop)]

use std::path::Path;

use bytemuck::{Pod, Zeroable};
use openvj_core::ClipId;
use openvj_core::xray::{HEAD_CENTRE, HeadFit, JAW_PIVOT, JAW_SWING, XrayFrame};

use crate::visual::{FrameCx, Visual, VisualIo};
use wgpu::util::DeviceExt;

use super::{CustomStep, Draw, Engine, HDR, Pass, TRANSPARENT, Target, UNIFORM_STRIDE, Uniforms};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(super) struct XrayUniforms {
    head: [[f32; 4]; 3],
    local: [[f32; 4]; 3],
    colour: [f32; 4],
    look: [f32; 4],
    screen: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// The input picture, over the whole target.
    Copy,
    Veil,
    Glow,
}

/// One draw of an X-Ray pass.
struct XrayDraw {
    kind: Kind,
    /// Index into [`Xray::meshes`]; unused by [`Kind::Copy`].
    mesh: usize,
    uniforms: XrayUniforms,
}

#[derive(Clone)]
struct Mesh {
    name: String,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

/// The X-Ray effect's GPU state, made the first time the effect is drawn.
pub(super) struct Xray {
    meshes: Vec<Mesh>,
    layout: wgpu::BindGroupLayout,
    copy: wgpu::RenderPipeline,
    veil: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    /// Draws of this frame whose uniforms are already in `uniform_buf`.
    used: u64,
}

/// A mesh as read from the data files: positions, smooth normals, triangles.
#[derive(Debug, PartialEq)]
pub(super) struct MeshData {
    pub name: String,
    /// Position then normal, three floats each, per vertex.
    pub vertices: Vec<[f32; 6]>,
    pub indices: Vec<u16>,
}

/// Reads `head.json` and `head.bin`.
pub(super) fn read_meshes(dir: &Path) -> Result<Vec<MeshData>, String> {
    let text = std::fs::read_to_string(dir.join("head.json")).map_err(|e| format!("head.json: {e}"))?;
    let bin = std::fs::read(dir.join("head.bin")).map_err(|e| format!("head.bin: {e}"))?;
    parse_meshes(&text, &bin)
}

pub(super) fn parse_meshes(json: &str, bin: &[u8]) -> Result<Vec<MeshData>, String> {
    let meta: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("head.json: {e}"))?;
    let list = meta.get("meshes").and_then(|m| m.as_array()).ok_or("head.json has no meshes")?;
    let mut out = Vec::new();
    for m in list {
        let name = m.get("name").and_then(|v| v.as_str()).ok_or("a mesh has no name")?.to_owned();
        let num =
            |key: &str| m.get(key).and_then(|v| v.as_u64()).map(|v| v as usize).ok_or(format!("{name}: no {key}"));
        let vec3 = |key: &str| -> Result<[f32; 3], String> {
            let a =
                m.get(key).and_then(|v| v.as_array()).filter(|a| a.len() == 3).ok_or(format!("{name}: no {key}"))?;
            Ok([0, 1, 2].map(|i| a[i].as_f64().unwrap_or(0.0) as f32))
        };
        let (nv, ni) = (num("vertices")?, num("indices")?);
        let (min, size) = (vec3("min")?, vec3("size")?);
        let words = |offset: usize, count: usize| -> Result<Vec<u16>, String> {
            let bytes = bin.get(offset..offset + count * 2).ok_or(format!("{name}: head.bin is too short"))?;
            Ok(bytes.chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect())
        };
        let packed = words(num("vertex_offset")?, nv * 3)?;
        let indices = words(num("index_offset")?, ni)?;
        if ni % 3 != 0 || indices.iter().any(|i| *i as usize >= nv) {
            return Err(format!("{name}: bad triangles"));
        }
        let mut vertices: Vec<[f32; 6]> = packed
            .chunks(3)
            .map(|q| {
                let p = [0, 1, 2].map(|i| min[i] + q[i] as f32 / 65535.0 * size[i]);
                [p[0], p[1], p[2], 0.0, 0.0, 0.0]
            })
            .collect();
        // Smooth normals: each triangle's normal, weighted by its area, summed at its corners.
        for tri in indices.chunks(3) {
            let p = |i: usize| {
                let v = vertices[tri[i] as usize];
                [v[0], v[1], v[2]]
            };
            let (a, b, c) = (p(0), p(1), p(2));
            let (e1, e2) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            for i in tri {
                for k in 0..3 {
                    vertices[*i as usize][3 + k] += n[k];
                }
            }
        }
        for v in &mut vertices {
            let len = (v[3] * v[3] + v[4] * v[4] + v[5] * v[5]).sqrt();
            if len > 0.0 {
                for k in 3..6 {
                    v[k] /= len;
                }
            }
        }
        out.push(MeshData { name, vertices, indices });
    }
    Ok(out)
}

impl Xray {
    fn new(device: &wgpu::Device, data: &[MeshData]) -> Self {
        let meshes = data
            .iter()
            .map(|m| Mesh {
                name: m.name.clone(),
                vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("xray vertices"),
                    contents: bytemuck::cast_slice(&m.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("xray indices"),
                    contents: bytemuck::cast_slice(&m.indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                count: m.indices.len() as u32,
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("xray layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(size_of::<XrayUniforms>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("xray pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("openvj xray"),
            source: wgpu::ShaderSource::Wgsl(include_str!("xray.wgsl").into()),
        });
        let vertex_layout = Some(wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        });
        // The target's alpha is never touched: the layers only add light to the picture.
        let keep_alpha = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: keep_alpha,
        };
        let over = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: keep_alpha,
        };
        let make = |vs: &str, fs: &str, blend: Option<wgpu::BlendState>, mesh: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: if mesh { std::slice::from_ref(&vertex_layout) } else { &[] },
                },
                // Both sides of every surface glow, as in the original.
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: HDR, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            meshes,
            copy: make("vs_full", "fs_copy", None, false),
            veil: make("vs_mesh", "fs_veil", Some(over), true),
            glow: make("vs_mesh", "fs_glow", Some(add), true),
            layout,
            uniform_buf: Engine::create_uniform_buffer(device, 64 * UNIFORM_STRIDE),
            used: 0,
        }
    }

    fn mesh(&self, name: &str) -> Option<usize> {
        self.meshes.iter().position(|m| m.name == name)
    }

    /// Starts the next frame's draws at the top of the uniform buffer again.
    pub(super) fn end_frame(&mut self) {
        self.used = 0;
    }

    /// The step that draws `draws` over the picture `src` into `target`. Their uniforms are
    /// uploaded now, each at its own aligned offset after the frame's earlier X-Ray draws.
    fn step(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sampler: &wgpu::Sampler,
        src: &wgpu::TextureView,
        target: &wgpu::TextureView,
        draws: Vec<XrayDraw>,
    ) -> CustomStep {
        let stride = UNIFORM_STRIDE as usize;
        let mut data = vec![0u8; draws.len() * stride];
        for (i, d) in draws.iter().enumerate() {
            data[i * stride..i * stride + size_of::<XrayUniforms>()].copy_from_slice(bytemuck::bytes_of(&d.uniforms));
        }
        if self.used * UNIFORM_STRIDE + data.len() as u64 > self.uniform_buf.size() {
            // Steps recorded earlier this frame keep the buffer they were given.
            let size = (data.len() as u64).max(self.uniform_buf.size() * 2);
            self.uniform_buf = Engine::create_uniform_buffer(device, size);
            self.used = 0;
        }
        let first = self.used;
        queue.write_buffer(&self.uniform_buf, first * UNIFORM_STRIDE, &data);
        self.used += draws.len() as u64;

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buf,
                        offset: 0,
                        size: wgpu::BufferSize::new(size_of::<XrayUniforms>() as u64),
                    }),
                },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(src) },
            ],
        });
        let (copy, veil, glow) = (self.copy.clone(), self.veil.clone(), self.glow.clone());
        let draws: Vec<(Kind, Option<Mesh>)> =
            draws.iter().map(|d| (d.kind, self.meshes.get(d.mesh).cloned())).collect();
        let target = target.clone();
        Box::new(move |encoder| {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("xray"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for (i, (kind, mesh)) in draws.iter().enumerate() {
                let offset = ((first + i as u64) * UNIFORM_STRIDE) as u32;
                rp.set_bind_group(0, &bind_group, &[offset]);
                match (kind, mesh) {
                    (Kind::Copy, _) => {
                        rp.set_pipeline(&copy);
                        rp.draw(0..3, 0..1);
                    }
                    (_, Some(mesh)) => {
                        rp.set_pipeline(if *kind == Kind::Veil { &veil } else { &glow });
                        rp.set_vertex_buffer(0, mesh.vertices.slice(..));
                        rp.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint16);
                        rp.draw_indexed(0..mesh.count, 0, 0..1);
                    }
                    (_, None) => {}
                }
            }
        })
    }
}

type Rows = [[f32; 4]; 3];

const IDENTITY: Rows = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

/// `a` after `b`.
fn then(a: Rows, b: Rows) -> Rows {
    let mut out = [[0.0; 4]; 3];
    for i in 0..3 {
        for j in 0..4 {
            out[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum::<f32>() + if j == 3 { a[i][3] } else { 0.0 };
        }
    }
    out
}

/// Scaling by `s` around `centre`.
fn scale_around(s: f32, centre: [f32; 3]) -> Rows {
    let mut m = IDENTITY;
    for i in 0..3 {
        m[i][i] = s;
        m[i][3] = centre[i] * (1.0 - s);
    }
    m
}

/// The jaw swung open by `angle` around its hinge.
fn jaw_swing(angle: f32) -> Rows {
    let (s, c) = angle.sin_cos();
    let [_, py, pz] = JAW_PIVOT;
    [[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, py - c * py + s * pz], [0.0, s, c, pz - s * py - c * pz]]
}

/// X-Ray Mirror's colours.
const VEIL: [f32; 3] = [0.016, 0.027, 0.051];
const OUTLINE: [f32; 3] = [0.435, 0.714, 1.0];
const MUSCLE: [f32; 3] = [1.0, 0.42, 0.369];
const BONE: [f32; 3] = [0.749, 0.89, 1.0];
const EYE: [f32; 3] = [1.0, 0.953, 0.659];
const CEREBRUM: [f32; 3] = [1.0, 0.624, 0.753];
const HINDBRAIN: [f32; 3] = [1.0, 0.765, 0.478];

impl Engine {
    /// Tells the renderer where the head is in a clip's picture, or that there is none.
    /// X-Ray effects on that clip (or on the layer playing it) draw there.
    pub fn set_head(&mut self, clip: ClipId, head: Option<HeadFit>) {
        match head {
            Some(h) => self.heads.insert(clip, h),
            None => self.heads.remove(&clip),
        };
    }

    /// Whether a head is known for a clip (see [`Engine::set_head`]).
    pub fn has_head(&self, clip: ClipId) -> bool {
        self.heads.contains_key(&clip)
    }

    /// Why X-Ray can't draw (its data files didn't load), once it has been tried.
    pub fn xray_error(&self) -> Option<&str> {
        self.assets.xray.as_ref()?.as_ref().err().map(String::as_str)
    }

    /// Names the clip whose picture the effects drawn next work on, so X-Ray finds its head.
    pub(super) fn heads_of(&mut self, clip: Option<ClipId>, target: &Target) {
        self.head_now = clip.and_then(|id| {
            let head = *self.heads.get(&id)?;
            // The clip's picture covers the target, cropped on its long side.
            let m = self.media.get(&id)?;
            Some((head, super::cover_scale(m.width, m.height, target.width, target.height)))
        });
    }
}

/// The X-Ray effect on one picture. It keeps nothing between frames; its meshes and
/// pipelines are shared ([`Assets::xray`]).
pub(crate) struct XrayVisual;

impl Visual for XrayVisual {
    /// Draws the anatomy over `io.src` into a leased picture. `None` (the effect is
    /// skipped) without a head, or when the data files are missing.
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target> {
        let VisualIo { src, inputs, .. } = *io;
        let fx = io.fx()?;
        let (head, cover) = io.head?;
        if src.format != HDR {
            return None;
        }
        if cx.assets.xray.is_none() {
            let loaded = openvj_core::xray::assets_dir()
                .ok_or_else(|| "openVJ's assets folder is missing".to_owned())
                .and_then(|dir| read_meshes(&dir.join("anatomy")))
                .map(|data| Xray::new(&cx.gpu.device, &data));
            if let Err(e) = &loaded {
                eprintln!("openVJ: X-Ray can't load its anatomy models: {e}");
            }
            cx.assets.xray = Some(loaded);
        }
        let xray = cx.assets.xray.as_mut()?.as_mut().ok()?;
        let frame = XrayFrame::new(&fx.values(inputs), inputs);
        let target = cx.pool.lease(&cx.gpu.device, src.width, src.height, HDR);

        let fitted = scale_around(frame.size, [0.0; 3]);
        let swollen = then(fitted, scale_around(frame.swell, HEAD_CENTRE));
        let jaw = then(swollen, jaw_swing(head.jaw.clamp(0.0, 1.0) * JAW_SWING));
        let screen = [cover[0], cover[1], head.aspect, 0.0];
        let feather = frame.feather * 0.75;
        let base = XrayUniforms { head: head.rows, local: IDENTITY, screen, ..Default::default() };
        let mut draws = vec![XrayDraw { kind: Kind::Copy, mesh: 0, uniforms: base }];
        let mut layer = |kind: Kind, mesh: &str, local: Rows, colour: [f32; 3], opacity: f32, gain: f32, fade: bool| {
            if let Some(mesh) = xray.mesh(mesh) {
                let uniforms = XrayUniforms {
                    local,
                    colour: [colour[0], colour[1], colour[2], opacity],
                    look: [gain, feather, fade as u8 as f32, 0.0],
                    ..base
                };
                draws.push(XrayDraw { kind, mesh, uniforms });
            }
        };
        // Light adds up, so layers with many overlapping surfaces get a lower share, and
        // several heavy layers at once share the brightness instead of washing out to white.
        let heavy = frame.skull as u32 + frame.brain as u32 + frame.muscles as u32;
        let share = frame.gain / (0.4 + 0.6 * heavy.max(1) as f32);
        layer(Kind::Veil, "skin", fitted, VEIL, 1.0 - frame.real, 1.0, true);
        if frame.outline {
            layer(Kind::Glow, "skin", fitted, OUTLINE, 1.0, frame.gain * 0.55, true);
        }
        if frame.muscles {
            layer(Kind::Glow, "muscles", swollen, MUSCLE, 1.0, share * 0.5, false);
        }
        if frame.skull {
            layer(Kind::Glow, "cranium", swollen, BONE, 1.0, share * 0.7, false);
            layer(Kind::Glow, "jaw", jaw, BONE, 1.0, share * 0.7, false);
        }
        if frame.eyes {
            layer(Kind::Glow, "eyes", swollen, EYE, 1.0, share * 0.9, false);
        }
        if frame.brain {
            layer(Kind::Glow, "cerebrum", swollen, CEREBRUM, 1.0, share * 0.36, false);
            layer(Kind::Glow, "hindbrain", swollen, HINDBRAIN, 1.0, share * 0.6, false);
        }
        let step = xray.step(&cx.gpu.device, &cx.gpu.queue, &cx.gpu.sampler, &src.view, &target.view, draws);
        cx.passes.push(Pass {
            draw: Draw::Custom(step),
            target: target.view.clone(),
            format: target.format,
            clear: TRANSPARENT,
            uniforms: Uniforms::default(),
            a: None,
            b: None,
            vertices: 3,
            instances: 1,
        });
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_meshes_load_with_unit_normals() {
        let dir = openvj_core::xray::assets_dir().unwrap().join("anatomy");
        let meshes = read_meshes(&dir).unwrap();
        let names: Vec<&str> = meshes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["eyes", "cerebrum", "hindbrain", "muscles", "cranium", "jaw", "skin"]);
        for m in &meshes {
            assert!(m.vertices.len() > 1000 && m.indices.len() % 3 == 0, "{}", m.name);
            let unit =
                m.vertices.iter().filter(|v| ((v[3] * v[3] + v[4] * v[4] + v[5] * v[5]).sqrt() - 1.0).abs() < 1e-3);
            // A few vertices of the simplified meshes belong to no triangle with an area.
            let unit = unit.count();
            assert!(
                unit * 100 >= m.vertices.len() * 90,
                "{}: {unit} of {} vertices have a normal",
                m.name,
                m.vertices.len()
            );
        }
        // The skull is a head's size, in centimetres, and sits where the fit points expect it.
        let cranium = &meshes[4];
        let top = cranium.vertices.iter().map(|v| v[1]).fold(f32::MIN, f32::max);
        let front = cranium.vertices.iter().map(|v| v[2]).fold(f32::MIN, f32::max);
        assert!(top > 12.0 && top < 16.0 && front > 4.0 && front < 8.0, "{top} {front}");
    }

    #[test]
    fn broken_data_files_are_reported() {
        assert!(parse_meshes("{}", &[]).is_err());
        let json = r#"{"meshes":[{"name":"m","vertices":3,"indices":3,"min":[0,0,0],"size":[1,1,1],"vertex_offset":0,"index_offset":18}]}"#;
        assert!(parse_meshes(json, &[0; 10]).unwrap_err().contains("too short"));
        let mut bin = vec![0u8; 24];
        bin[18] = 9;
        assert!(parse_meshes(json, &bin).unwrap_err().contains("bad triangles"));
    }

    #[test]
    fn a_triangle_gets_its_face_normal() {
        let json = r#"{"meshes":[{"name":"m","vertices":3,"indices":3,"min":[0,0,0],"size":[1,1,1],"vertex_offset":0,"index_offset":18}]}"#;
        let mut bin = Vec::new();
        for q in [[0u16, 0, 0], [65535, 0, 0], [0, 65535, 0]] {
            bin.extend(q.iter().flat_map(|v| v.to_le_bytes()));
        }
        bin.extend([0u16, 1, 2].iter().flat_map(|v| v.to_le_bytes()));
        let m = &parse_meshes(json, &bin).unwrap()[0];
        assert_eq!(m.vertices[1], [1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn the_jaw_swings_down_and_back_around_its_hinge() {
        let m = jaw_swing(0.3);
        let at = |p: [f32; 3]| [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3]);
        let hinge = at(JAW_PIVOT);
        for i in 0..3 {
            assert!((hinge[i] - JAW_PIVOT[i]).abs() < 1e-5);
        }
        // The chin is in front of and below the hinge; opening takes it down.
        let chin = [0.0, -9.4, 4.3];
        assert!(at(chin)[1] < chin[1] - 1.0, "{:?}", at(chin));
        // Scaling around a point leaves it where it is.
        let s = then(scale_around(2.0, HEAD_CENTRE), IDENTITY);
        assert_eq!([s[0][3], s[1][3], s[2][3]], [0.0, -3.2, 4.8]);
    }
}
