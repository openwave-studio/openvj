//! Hosts [fosfora](https://github.com/kevinraymond/fosfora)'s effect files: draws a `.pfx`
//! file's passes and finish the way fosfora's own engine does, fed by openVJ's audio
//! analysis and tempo clock. See `openvj_core::fosfora` for the file format.
//!
//! Each pass is a fullscreen triangle with fosfora's bind group: the value block
//! ([`PREAMBLE`]'s `PhosphorUniforms`, 448 bytes), the pass's own last frame, three audio
//! pictures and the pass's inputs. The WGSL handed to wgpu is fosfora's preamble, its shared
//! libraries and the file's shader, all unchanged. The finish (bloom, colour fringe, tone
//! map, vignette, grain) is fosfora's bloom and composite shaders.

use openvj_core::fosfora::{PARAM_SLOTS, ParticleQuality, Particles, PassInput, Pfx};
use openvj_core::isf::{EffectDef, InputType};
use openvj_particles::audio::features::AudioFeatures;
use openvj_particles::system::ParticleSystem;
use openvj_particles::types::ParticleDef;

use super::*;
use crate::visual::{FrameCx, Visual, VisualIo};

/// The value block and accessors every effect shader is compiled with.
const PREAMBLE: &str = include_str!("fosfora_preamble.wgsl");

/// fosfora's shared shader libraries, in the order it prepends them.
const LIBS: [&str; 6] = [
    include_str!("../../../shaders/fosfora/shaders/lib/noise.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/palette.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/sdf.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/tonemap.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/chronoflow.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/overlay_lib.wgsl"),
];

const BLOOM_EXTRACT: &str = include_str!("../../../shaders/fosfora/shaders/builtin/bloom_extract.wgsl");
const BLOOM_BLUR: &str = include_str!("../../../shaders/fosfora/shaders/builtin/bloom_blur.wgsl");
const POST_COMPOSITE: &str = include_str!("../../../shaders/fosfora/shaders/builtin/post_composite.wgsl");

/// fosfora's fullscreen triangle for effect passes (they read `@builtin(position)`).
const VS: &str = "
@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    let x = f32(i32(vi & 1u) * 4) - 1.0;
    let y = f32(i32(vi & 2u) * 2) - 1.0;
    return vec4f(x, y, 0.0, 1.0);
}
";

/// The same with texture coordinates, for the finish.
const VS_UV: &str = "
struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOutput {
    let x = f32(i32(vi & 1u) * 4) - 1.0;
    let y = f32(i32(vi & 2u) * 2) - 1.0;
    var out: VertexOutput;
    out.position = vec4f(x, y, 0.0, 1.0);
    out.uv = vec2f((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}
";

/// openVJ's end of the finish: fosfora's `post_color` (its composite without the flash
/// limiter), then the alpha openVJ's mixer expects. fosfora's pictures are premultiplied
/// light; openVJ mixes straight alpha.
const FINISH_OUT: &str = "
struct OvjOut {
    // 0 opaque, 1 overlay (keep transparency), 2 overlay drawn over the picture underneath.
    mode: f32,
    _pad: vec3f,
}
@group(0) @binding(6) var ovj_under: texture_2d<f32>;
@group(0) @binding(7) var<uniform> ovj: OvjOut;

@fragment
fn ovj_main(@location(0) uv: vec2f) -> @location(0) vec4f {
    let px = post_color(uv);
    if ovj.mode < 0.5 {
        return vec4f(px.rgb, 1.0);
    }
    let a = clamp(px.a, 0.0, 1.0);
    if ovj.mode < 1.5 {
        // Bloom spills light past the drawn shapes: give it coverage so it isn't lost.
        let cover = max(a, min(max(px.r, max(px.g, px.b)), 1.0));
        return vec4f(px.rgb / max(cover, 1e-4), cover);
    }
    let under = textureSampleLevel(ovj_under, scene_sampler, uv, 0.0);
    let rgb = px.rgb + under.rgb * under.a * (1.0 - a);
    let cover = a + under.a * (1.0 - a);
    return vec4f(rgb / max(cover, 1e-4), cover);
}
";

/// Size of the value block in floats (448 bytes).
const BLOCK: usize = 112;
// Where things sit in the block, in floats (see `PhosphorUniforms`).
const PARAMS: usize = 24;
const CHROMA: usize = 60;
const BAND_PAN: usize = 100;

/// The waveform picture: min and max of each pair of samples.
const WAVE_TEXELS: usize = 1024;
/// Samples looked through for a rising zero crossing, so the wave stands still.
const WAVE_SEARCH: usize = 512;
/// The spectrum history: columns of time (newest last) by rows of pitch.
const HISTORY: usize = 512;
const HISTORY_ROWS: usize = 64;
/// History columns a second, whatever the frame rate.
const HISTORY_RATE: f64 = 60.0;
const ROW_SMOOTHING: f32 = 0.4;

/// The complete WGSL of one pass, as fosfora assembles it.
fn pass_source(wgsl: &str, inputs: usize) -> String {
    let mut s = String::from(VS);
    for i in 0..inputs {
        let (tex, smp) = (7 + 2 * i, 8 + 2 * i);
        s += &format!(
            "@group(0) @binding({tex}) var input{i}_tex: texture_2d<f32>;\n\
             @group(0) @binding({smp}) var input{i}_sampler: sampler;\n\
             fn input{i}(uv: vec2f) -> vec4f {{ return textureSampleLevel(input{i}_tex, input{i}_sampler, uv, 0.0); }}\n"
        );
    }
    // A shader that declares the block itself is taken as written, as in fosfora.
    if !wgsl.contains("struct PhosphorUniforms") {
        s += PREAMBLE;
    }
    for lib in LIBS {
        s += lib;
        s.push('\n');
    }
    s += wgsl;
    s
}

fn validate(src: &str) -> Result<naga::Module, String> {
    let module = naga::front::wgsl::parse_str(src).map_err(|e| e.emit_to_string(src))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .map_err(|e| e.emit_to_string(src))?;
    Ok(module)
}

/// Checks that every pass of a fosfora file compiles, without a GPU.
pub(crate) fn check(def: &EffectDef, pfx: &Pfx) -> Result<(), String> {
    for pass in &pfx.passes {
        let module = validate(&pass_source(&pass.wgsl, pass.inputs.len()))
            .map_err(|e| format!("{} ({}): {e}", def.name, pass.shader))?;
        if !module.entry_points.iter().any(|e| e.name == "fs_main" && e.stage == naga::ShaderStage::Fragment) {
            return Err(format!("{} has no fs_main fragment function", pass.shader));
        }
    }
    if let Some(particles) = &pfx.particles {
        let section = particle_def(particles).map_err(|e| format!("{}: {e}", def.name))?;
        if let Some(what) = openvj_particles::build::unsupported(&section) {
            return Err(format!("{} needs {what}, which openVJ doesn't have yet", def.name));
        }
        if let Some(sim) = &particles.sim {
            let module = validate(&openvj_particles::build::compute_source(sim))
                .map_err(|e| format!("{} ({}): {e}", def.name, section.compute_shader))?;
            if !module.entry_points.iter().any(|e| e.name == "cs_main" && e.stage == naga::ShaderStage::Compute) {
                return Err(format!("{} has no cs_main compute function", section.compute_shader));
            }
        }
    }
    Ok(())
}

/// A file's particle section, read the way fosfora reads it.
fn particle_def(particles: &Particles) -> Result<ParticleDef, String> {
    serde_json::from_value(particles.section.clone()).map_err(|e| format!("particles section: {e}"))
}

/// Particles a piece gets when it is drawn small: a thumbnail or the preview.
const SMALL_PARTICLES: u32 = 200_000;
/// How long a thumbnail or preview emits at the file's own rate, so the picture fills in.
const FILL_SECONDS: f32 = 0.5;

/// The audio values of a frame's value block, under the names the particle simulation
/// reads them by.
fn features(u: &[f32; BLOCK]) -> AudioFeatures {
    let mut f = AudioFeatures {
        sub_bass: u[4],
        bass: u[5],
        low_mid: u[6],
        mid: u[7],
        upper_mid: u[8],
        presence: u[9],
        brilliance: u[10],
        rms: u[11],
        kick: u[12],
        centroid: u[13],
        flux: u[14],
        flatness: u[15],
        rolloff: u[16],
        bandwidth: u[17],
        zcr: u[18],
        onset: u[19],
        beat: u[20],
        beat_phase: u[21],
        bpm: u[22],
        beat_strength: u[23],
        dominant_chroma: u[42],
        bar_phase: u[79],
        pan: u[81],
        stereo_width: u[82],
        stereo_corr: u[83],
        buildup: u[85],
        drop: u[86],
        percussive_energy: u[87],
        harmonic_energy: u[88],
        harmonic_ratio: u[89],
        band_pan_sub_bass: u[BAND_PAN],
        band_pan_bass: u[BAND_PAN + 1],
        band_pan_low_mid: u[BAND_PAN + 2],
        band_pan_mid: u[BAND_PAN + 3],
        band_pan_upper_mid: u[BAND_PAN + 4],
        band_pan_presence: u[BAND_PAN + 5],
        band_pan_brilliance: u[BAND_PAN + 6],
        ..Default::default()
    };
    f.mfcc.copy_from_slice(&u[44..57]);
    f.chroma.copy_from_slice(&u[CHROMA..CHROMA + 12]);
    f
}

/// A piece's particle system, as the frame's recorded step and the visual share it.
type SharedParticles = Arc<std::sync::Mutex<ParticleSystem>>;

/// One compiled pass.
struct PassPipe {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

pub(crate) struct Compiled {
    passes: Vec<PassPipe>,
}

/// What every fosfora visual shares: compiled files, the finish and the audio pictures.
pub(crate) struct Shared {
    /// By effect id: the [`EffectType::version`] compiled and the result.
    compiled: HashMap<String, (u64, Result<Arc<Compiled>, String>)>,
    finish: Finish,
    audio: Audio,
}

struct Finish {
    extract: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    /// Layout of the extract and blur passes: picture, sampler, values.
    small: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// A fullscreen pipeline over `layout`. `src` must already be known to validate.
fn pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    src: &str,
    entry: &str,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl Finish {
    fn new(device: &wgpu::Device) -> Self {
        let small = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fosfora bloom"),
            entries: &[texture_entry(0), sampler_entry(1), uniform_entry(2)],
        });
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fosfora finish"),
            entries: &[
                texture_entry(0),
                sampler_entry(1),
                texture_entry(2),
                sampler_entry(3),
                uniform_entry(4),
                texture_entry(6),
                uniform_entry(7),
            ],
        });
        let tonemap = LIBS[3];
        Self {
            extract: pipeline(device, "fosfora bloom extract", &small, &format!("{VS_UV}{BLOOM_EXTRACT}"), "fs_main"),
            blur: pipeline(device, "fosfora bloom blur", &small, &format!("{VS_UV}{BLOOM_BLUR}"), "fs_main"),
            composite: pipeline(
                device,
                "fosfora finish",
                &composite_layout,
                &format!("{VS_UV}{tonemap}\n{POST_COMPOSITE}\n{FINISH_OUT}"),
                "ovj_main",
            ),
            small,
            composite_layout,
        }
    }
}

/// The audio pictures fosfora shaders read, written once a frame.
struct Audio {
    wave: wgpu::Texture,
    wave_view: wgpu::TextureView,
    history: wgpu::Texture,
    history_view: wgpu::TextureView,
    /// Recent samples, newest last.
    samples: Vec<f32>,
    /// `HISTORY_ROWS` rows of `HISTORY` levels.
    rows: Vec<f32>,
    smoothed: [f32; HISTORY_ROWS],
    /// The frame and clock the pictures were last written for.
    frame: Option<u64>,
    clock: Option<f64>,
    /// Columns owed, as a fraction: how far the newest column is through its turn.
    phase: f64,
}

/// An `f32` as the bits of a 16-bit float. Values too large become the largest one; ones
/// too small to hold become zero.
fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let frac = bits & 0x007f_ffff;
    if v.is_nan() || exp <= 0 {
        return sign;
    }
    if exp >= 31 {
        return sign | 0x7bff;
    }
    sign | ((exp as u16) << 10) | (frac >> 13) as u16
}

impl Audio {
    fn new(device: &wgpu::Device) -> Self {
        let make = |label, width, height, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let wave = make("fosfora waveform", WAVE_TEXELS as u32, 1, wgpu::TextureFormat::Rg16Float);
        let history =
            make("fosfora spectrum history", HISTORY as u32, HISTORY_ROWS as u32, wgpu::TextureFormat::R16Float);
        Self {
            wave_view: wave.create_view(&Default::default()),
            wave,
            history_view: history.create_view(&Default::default()),
            history,
            samples: Vec::new(),
            rows: vec![0.0; HISTORY * HISTORY_ROWS],
            smoothed: [0.0; HISTORY_ROWS],
            frame: None,
            clock: None,
            phase: 0.0,
        }
    }

    /// Writes this frame's waveform and adds to the spectrum history. Does nothing when
    /// another visual already did this frame.
    fn update(&mut self, cx: &FrameCx<'_>) {
        if self.frame == Some(cx.frame_no) {
            return;
        }
        self.frame = Some(cx.frame_no);
        let queue = &cx.gpu.queue;

        // Waveform: the newest samples, started on a rising zero crossing.
        let window = WAVE_TEXELS * 2;
        self.samples.extend(cx.pcm.iter().map(|s| s * cx.pcm_gain));
        if cx.pcm.is_empty() {
            // No sound arrived this frame: let the wave run out into silence.
            self.samples.extend(std::iter::repeat_n(0.0, 800));
        }
        let keep = window + WAVE_SEARCH;
        if self.samples.len() > keep {
            self.samples.drain(..self.samples.len() - keep);
        }
        let s = &self.samples;
        let search = WAVE_SEARCH.min(s.len().saturating_sub(window));
        let start = (0..search).find(|&i| s[i] <= 0.0 && s[i + 1] > 0.0).unwrap_or(0);
        let mut texels = Vec::with_capacity(WAVE_TEXELS * 2);
        for t in 0..WAVE_TEXELS {
            let a = s.get(start + 2 * t).copied().unwrap_or(0.0);
            let b = s.get(start + 2 * t + 1).copied().unwrap_or(0.0);
            texels.extend([half(a.min(b)), half(a.max(b))]);
        }
        queue.write_texture(
            self.wave.as_image_copy(),
            bytemuck::cast_slice(&texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WAVE_TEXELS as u32 * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d { width: WAVE_TEXELS as u32, height: 1, depth_or_array_layers: 1 },
        );

        // Spectrum history: a new column every 60th of a second of composition time.
        let dt = self.clock.map_or(0.0, |t| (cx.now - t).clamp(0.0, 0.25));
        self.clock = Some(cx.now);
        self.phase += dt * HISTORY_RATE;
        let columns = self.phase.floor() as usize;
        self.phase -= columns as f64;
        if columns == 0 {
            return;
        }
        let levels = &cx.isf_audio.levels;
        let per_row = (levels.len() / HISTORY_ROWS).max(1);
        for _ in 0..columns {
            for (m, smooth) in self.smoothed.iter_mut().enumerate() {
                let bins = levels.iter().skip(m * per_row).take(per_row);
                let raw = bins.sum::<f32>() / per_row as f32;
                *smooth += ROW_SMOOTHING * (raw.clamp(0.0, 1.0) - *smooth);
                let row = &mut self.rows[m * HISTORY..(m + 1) * HISTORY];
                row.copy_within(1.., 0);
                row[HISTORY - 1] = *smooth;
            }
        }
        let texels: Vec<u16> = self.rows.iter().map(|v| half(*v)).collect();
        queue.write_texture(
            self.history.as_image_copy(),
            bytemuck::cast_slice(&texels),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(HISTORY as u32 * 2), rows_per_image: None },
            wgpu::Extent3d { width: HISTORY as u32, height: HISTORY_ROWS as u32, depth_or_array_layers: 1 },
        );
    }
}

impl Shared {
    fn new(device: &wgpu::Device) -> Self {
        Self { compiled: HashMap::new(), finish: Finish::new(device), audio: Audio::new(device) }
    }

    /// The pipelines of a file's passes, compiled on first use and again when it changed.
    fn compiled(&mut self, gpu: &Gpu, ty: &EffectType, pfx: &Pfx) -> Option<Arc<Compiled>> {
        if self.compiled.get(ty.id()).is_none_or(|(v, _)| *v != ty.version) {
            let result = compile(&gpu.device, &ty.def, pfx).map(Arc::new);
            if let Err(e) = &result {
                eprintln!("effect {} failed to compile:\n{e}", ty.id());
            }
            self.compiled.insert(ty.id().to_owned(), (ty.version, result));
        }
        self.compiled[ty.id()].1.as_ref().ok().cloned()
    }

    pub fn error(&self, kind: &str) -> Option<&str> {
        self.compiled.get(kind)?.1.as_ref().err().map(String::as_str)
    }
}

fn compile(device: &wgpu::Device, def: &EffectDef, pfx: &Pfx) -> Result<Compiled, String> {
    // Checked first, so wgpu is only handed shaders that validate.
    check(def, pfx)?;
    let passes = pfx
        .passes
        .iter()
        .map(|pass| {
            let mut entries = vec![
                uniform_entry(0),
                texture_entry(1),
                sampler_entry(2),
                texture_entry(3),
                texture_entry(4),
                texture_entry(5),
                sampler_entry(6),
            ];
            for i in 0..pass.inputs.len() as u32 {
                entries.extend([texture_entry(7 + 2 * i), sampler_entry(8 + 2 * i)]);
            }
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(&pass.name),
                entries: &entries,
            });
            let src = pass_source(&pass.wgsl, pass.inputs.len());
            PassPipe { pipeline: pipeline(device, &pass.shader, &layout, &src, "fs_main"), layout }
        })
        .collect();
    Ok(Compiled { passes })
}

/// One use of a fosfora file: its passes' pictures, its clock and its speed totals.
#[derive(Default)]
pub(crate) struct FosforaVisual {
    version: u64,
    size: (u32, u32),
    /// Each pass's pictures: two for a feedback pass (this frame's and the last), else one.
    targets: Vec<Vec<Target>>,
    /// Which of a feedback pass's pictures this frame writes.
    parity: usize,
    frame: u64,
    last_time: Option<f64>,
    /// The beat and the composition clock it was read at, for the tempo.
    last_beat: Option<(f64, f64)>,
    bpm: f32,
    beat_strength: f32,
    /// Running totals of the speed settings.
    totals: Vec<f64>,
    buffers: Option<Buffers>,
    error: Option<String>,
    /// The particle system of a particle piece, with what it was built for: the file's
    /// version, the quality and the most particles it may have.
    particles: Option<(SharedParticles, (u64, ParticleQuality, u32))>,
    /// A frame's particle count has been copied out and not asked for yet.
    count_due: bool,
    /// For a thumbnail or the preview: the emit rate the file asks for, the one that fits
    /// the smaller count, and how long the system has run. It starts on the first, since a
    /// thumbnail has well under a second to fill in.
    fill: (f32, f32, f32),
}

/// The uniform buffers of one use. Written while recording; every write lands before the
/// frame's passes run.
struct Buffers {
    block: wgpu::Buffer,
    extract: wgpu::Buffer,
    blur_h: wgpu::Buffer,
    blur_v: wgpu::Buffer,
    post: wgpu::Buffer,
    out: wgpu::Buffer,
}

impl Buffers {
    fn new(device: &wgpu::Device) -> Self {
        let make = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            block: make("fosfora values", BLOCK as u64 * 4),
            extract: make("fosfora bloom extract", 16),
            blur_h: make("fosfora blur h", 16),
            blur_v: make("fosfora blur v", 16),
            post: make("fosfora finish", 48),
            out: make("fosfora out", 32),
        }
    }
}

/// One fullscreen draw of a recorded frame.
struct Step {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    view: wgpu::TextureView,
}

impl FosforaVisual {
    /// The value block for this frame.
    fn block(
        &mut self,
        ty: &EffectType,
        io: &VisualIo<'_>,
        norm: &[f32],
        size: (u32, u32),
        dt: f32,
        clock: f64,
    ) -> [f32; BLOCK] {
        let def = &ty.def;
        let Some(pfx) = &def.fosfora else { return [0.0; BLOCK] };
        let mut u = [0.0f32; BLOCK];
        let inputs = io.inputs;
        let d = &inputs.detail;
        u[0] = (io.time.rem_euclid(3600.0)) as f32;
        u[1] = dt;
        u[2] = size.0 as f32;
        u[3] = size.1 as f32;
        u[4..11].copy_from_slice(&d.bands);
        u[11] = inputs.overall.level;
        u[12] = d.kick;
        u[13] = d.brightness;
        u[14] = d.flux;
        u[15] = d.noisiness;
        u[16] = d.rolloff;
        u[17] = d.bandwidth;
        u[18] = d.zcr;
        u[19] = d.onset;
        u[85] = d.buildup;
        u[86] = d.drop;

        // The beat and bar clocks, four beats to the bar.
        let beat = inputs.beat.max(0.0);
        let whole = beat.floor();
        let stepped = self.last_beat.is_some_and(|(b, _)| b.floor() != whole);
        if let Some((last, at)) = self.last_beat
            && clock > at
            && beat >= last
        {
            let now = ((beat - last) / (clock - at) * 60.0).min(999.0) as f32;
            self.bpm = if self.bpm > 0.0 { self.bpm + 0.1 * (now - self.bpm) } else { now };
        }
        self.last_beat = Some((beat, clock));
        if stepped {
            self.beat_strength = d.kick.max(inputs.overall.hits).clamp(0.0, 1.0);
        }
        let bar = (beat / 4.0).floor();
        u[20] = stepped as u8 as f32;
        u[21] = (beat - whole) as f32;
        u[22] = self.bpm / 300.0;
        u[23] = self.beat_strength;
        u[78] = (stepped && whole.rem_euclid(4.0) == 0.0) as u8 as f32;
        u[79] = (beat / 4.0 - bar) as f32;
        u[80] = whole.rem_euclid(4.0) as f32 / 4.0;
        // Kept small enough to stay exact as floats.
        u[108] = bar.rem_euclid(1_048_576.0) as f32;
        u[109] = whole.rem_euclid(4_194_304.0) as f32;
        let running = self.bpm > 1.0;
        u[110] = running as u8 as f32;
        u[111] = running as u8 as f32;

        // Settings in their own units, then the running totals of the speed settings.
        let mut params = [0.0f32; PARAM_SLOTS];
        let mut channel = 0;
        for (index, input) in def.inputs.iter().enumerate() {
            let width = match input.ty {
                InputType::Image | InputType::Audio { .. } => 0,
                InputType::Point2D { .. } => 2,
                InputType::Color { .. } => 4,
                _ => 1,
            };
            if let Some((_, slot)) = pfx.slots.iter().find(|(i, _)| *i == index) {
                for c in 0..width {
                    if let Some(v) = norm.get(channel + c) {
                        params[slot + c] = input.real(c, *v);
                    }
                }
            }
            channel += width;
        }
        self.totals.resize(pfx.rates.iter().map(|r| r.width).sum(), 0.0);
        let mut k = 0;
        for rate in &pfx.rates {
            for c in 0..rate.width {
                let v = params[rate.src + c] as f64;
                self.totals[k] += if !rate.period {
                    v * dt as f64
                } else if v > 0.0 {
                    dt as f64 / v
                } else {
                    0.0
                };
                params[rate.dst + c] = self.totals[k] as f32;
                k += 1;
            }
        }
        u[PARAMS..PARAMS + PARAM_SLOTS].copy_from_slice(&params);
        u[40] = 0.88;
        u[41] = self.frame as f32;
        u[42] = d.note as f32 / 11.0;
        u[CHROMA..CHROMA + 12].copy_from_slice(&d.chroma);
        // Loudness: the level stands in for it.
        u[72] = inputs.overall.level;
        u[73] = inputs.overall.presence;
        if let Some(key) = d.key {
            u[75] = key.tonic as f32 / 11.0;
            u[76] = key.minor as u8 as f32;
            u[77] = d.key_confidence;
        }
        // Stereo position isn't measured: everything sits in the middle.
        u[81] = 0.5;
        u[83] = 1.0;
        u[BAND_PAN..BAND_PAN + 7].fill(0.5);
        u
    }
}

impl Visual for FosforaVisual {
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target> {
        // Taken out while this visual records, so the rest of `cx` stays free to use.
        let mut shared = cx.assets.fosfora.take().unwrap_or_else(|| Box::new(Shared::new(&cx.gpu.device)));
        let out = self.record_with(cx, io, &mut shared);
        cx.assets.fosfora = Some(shared);
        out
    }

    fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

impl FosforaVisual {
    fn record_with(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>, shared: &mut Shared) -> Option<Target> {
        let fx = io.fx()?;
        let ty = fx.ty()?;
        let pfx = ty.def.fosfora.as_ref()?;
        let gpu = cx.gpu;
        let device = &gpu.device;
        let Some(compiled) = shared.compiled(gpu, &ty, pfx) else {
            self.error = shared.error(ty.id()).map(str::to_owned);
            return None;
        };
        self.error = None;

        let size = match io.dst {
            Some(d) => (d.width, d.height),
            None if io.src.width > 1 => (io.src.width, io.src.height),
            None => cx.size,
        };
        if self.version != ty.version || self.size != size || self.targets.len() != pfx.passes.len() {
            // New, its file changed or the picture changed size: start from black.
            let buffers = self.buffers.take();
            let particles = self.particles.take();
            *self = Self { version: ty.version, size, buffers, particles, ..Default::default() };
            self.targets = pfx
                .passes
                .iter()
                .map(|p| {
                    let w = ((size.0 as f32 * p.scale) as u32).max(1);
                    let h = ((size.1 as f32 * p.scale) as u32).max(1);
                    (0..if p.feedback { 2 } else { 1 }).map(|_| Target::new(device, &p.name, w, h, HDR)).collect()
                })
                .collect();
        }
        let dt = self.last_time.map_or(0.0, |t| (io.time - t).clamp(0.0, 0.05)) as f32;
        self.last_time = Some(io.time);
        let norm = fx.values(io.inputs);
        let block = self.block(&ty, io, &norm, size, dt, cx.now);
        self.frame = self.frame.wrapping_add(1);

        // The particles: built on first use and again when the file or the quality changes,
        // then given this frame's clock, settings and audio.
        let mut particles = None;
        let mut velocity = None;
        if let Some(section) = &pfx.particles {
            let cap = match (io.full, cx.assets.particle_cap) {
                (true, cap) => cap,
                (false, 0) => SMALL_PARTICLES,
                (false, cap) => cap.min(SMALL_PARTICLES),
            };
            let key = (ty.version, cx.assets.particle_quality, cap);
            if self.particles.as_ref().is_none_or(|(_, built)| *built != key) {
                self.particles = None;
                self.count_due = false;
                let built = particle_def(section).and_then(|def| {
                    let asked = def.emit_rate * key.1.multiplier();
                    let def = openvj_particles::build::scaled(&def, key.1.multiplier(), cap, device);
                    self.fill = (asked, def.emit_rate, 0.0);
                    openvj_particles::build::build(
                        device,
                        &gpu.queue,
                        &def,
                        section.sim.as_deref(),
                        section.field.as_deref(),
                        &section.assets,
                    )
                });
                match built {
                    Ok(mut ps) => {
                        ps.resize_compute_raster(device, size.0, size.1);
                        ps.resize_wboit(device, size.0, size.1);
                        self.particles = Some((Arc::new(std::sync::Mutex::new(ps)), key));
                    }
                    Err(e) => {
                        self.error = Some(format!("{}: {e}", ty.def.name));
                        return None;
                    }
                }
            }
            if let Some((shared_ps, _)) = &self.particles {
                let mut ps = shared_ps.lock().unwrap_or_else(|e| e.into_inner());
                if ps.raster_size().is_some_and(|s| s != size) || ps.wboit_size().is_some_and(|s| s != size) {
                    ps.resize_compute_raster(device, size.0, size.1);
                    ps.resize_wboit(device, size.0, size.1);
                }
                // Last frame's count was copied out when that frame ran; ask for it now.
                if self.count_due {
                    ps.request_counter_readback();
                }
                self.count_due = !self.count_due;
                let mut values = [0.0; PARAM_SLOTS];
                values.copy_from_slice(&block[PARAMS..PARAMS + PARAM_SLOTS]);
                let (asked, fits, age) = self.fill;
                ps.emit_rate = if !io.full && age < FILL_SECONDS { asked } else { fits };
                self.fill.2 = age + dt;
                ps.prepare(dt, block[0], [size.0 as f32, size.1 as f32], &values, &features(&block));
                velocity = ps.particle_velocity().map(|(view, _)| view.clone());
                particles = Some(shared_ps.clone());
            }
        }
        let buffers = self.buffers.get_or_insert_with(|| Buffers::new(device));
        let queue = &gpu.queue;
        queue.write_buffer(&buffers.block, 0, bytemuck::cast_slice(&block));
        shared.audio.update(cx);

        // The passes, as fosfora's executor runs them. `g` picks which of a feedback pass's
        // two pictures is written; its bind group then reads the other as the last frame.
        let sampler = &gpu.sampler;
        let parity = self.parity;
        let targets = &self.targets;
        let pick = |pass: usize, index: usize| &targets[pass][index.min(targets[pass].len() - 1)];
        let bind = |i: usize, g: usize| {
            let pass = &pfx.passes[i];
            let prev = if pass.feedback { &pick(i, 1 - g).view } else { &gpu.blank.view };
            let mut entries = vec![
                wgpu::BindGroupEntry { binding: 0, resource: buffers.block.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(prev) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&shared.audio.wave_view),
                },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(cx.spectrum) },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&shared.audio.history_view),
                },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(sampler) },
            ];
            for (n, input) in pass.inputs.iter().enumerate() {
                let view = match *input {
                    PassInput::Backdrop => &io.src.view,
                    PassInput::ParticleVelocity => velocity.as_ref().unwrap_or(&gpu.blank.view),
                    PassInput::Pass { index, prev: true } => &pick(index, 1 - g).view,
                    PassInput::Pass { index, prev: false } => &pick(index, g).view,
                };
                let n = n as u32;
                entries.push(wgpu::BindGroupEntry {
                    binding: 7 + 2 * n,
                    resource: wgpu::BindingResource::TextureView(view),
                });
                entries.push(wgpu::BindGroupEntry {
                    binding: 8 + 2 * n,
                    resource: wgpu::BindingResource::Sampler(sampler),
                });
            }
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&pass.name),
                layout: &compiled.passes[i].layout,
                entries: &entries,
            })
        };
        let mut steps: Vec<Step> = Vec::new();
        for (i, pass) in pfx.passes.iter().enumerate() {
            let n = pass.iterations.max(1) as usize;
            for k in 0..n {
                let (write, group) = if pass.feedback && n > 1 {
                    let g = parity ^ ((n - 1) & 1) ^ (k & 1);
                    (g, g)
                } else if pass.feedback {
                    (parity, parity)
                } else {
                    (0, parity)
                };
                steps.push(Step {
                    pipeline: compiled.passes[i].pipeline.clone(),
                    bind_group: bind(i, group),
                    view: pick(i, write).view.clone(),
                });
            }
        }
        let last = pfx.passes.len() - 1;
        let scene = pick(last, if pfx.passes[last].feedback { parity } else { 0 }).clone();
        // Particles are drawn onto the last pass's picture, under the finish.
        let pass_steps = steps.len();
        let scene_view = scene.view.clone();
        let queue_for_step = gpu.queue.clone();

        // The finish: bloom at a quarter of the size, then fosfora's composite.
        let f = &pfx.finish;
        let on = f.enabled;
        let bloom = on && f.bloom_enabled && f.bloom_intensity > 0.0;
        let d = &io.inputs.detail;
        let rms = io.inputs.overall.level;
        let (qw, qh) = ((size.0 / 4).max(1), (size.1 / 4).max(1));
        let out = match io.dst {
            Some(dst) => dst.clone(),
            None => cx.pool.lease(device, size.0, size.1, HDR),
        };
        let small = |view: &wgpu::TextureView, values: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fosfora bloom"),
                layout: &shared.finish.small,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: values.as_entire_binding() },
                ],
            })
        };
        let mut bloomed = None;
        if bloom {
            let a = cx.pool.lease(device, qw, qh, HDR);
            let b = cx.pool.lease(device, qw, qh, HDR);
            queue.write_buffer(&buffers.extract, 0, bytemuck::cast_slice(&[f.bloom_threshold, 0.3, rms, 0.0]));
            queue.write_buffer(&buffers.blur_h, 0, bytemuck::cast_slice(&[1.0 / qw as f32, 0.0, 0.0, 0.0]));
            queue.write_buffer(&buffers.blur_v, 0, bytemuck::cast_slice(&[0.0, 1.0 / qh as f32, 0.0, 0.0]));
            let finish = &shared.finish;
            steps.push(Step {
                pipeline: finish.extract.clone(),
                bind_group: small(&scene.view, &buffers.extract),
                view: a.view.clone(),
            });
            steps.push(Step {
                pipeline: finish.blur.clone(),
                bind_group: small(&a.view, &buffers.blur_h),
                view: b.view.clone(),
            });
            steps.push(Step {
                pipeline: finish.blur.clone(),
                bind_group: small(&b.view, &buffers.blur_v),
                view: a.view.clone(),
            });
            cx.pool.release(&b);
            bloomed = Some(a);
        }
        let post = [
            if bloom { f.bloom_intensity } else { 0.0 },
            if on && f.ca_enabled { d.onset * f.ca_intensity * 0.03 } else { 0.0 },
            if on && f.vignette_enabled { f.vignette } else { 0.0 },
            if on && f.grain_enabled { d.noisiness * f.grain_intensity * 0.08 } else { 0.0 },
            block[0],
            rms,
            0.0,
            if on && !f.linear() { 0.0 } else { 1.0 },
            if on && f.grain_enabled { f.grain_rate } else { 0.0 },
            0.0,
            0.0,
            0.0,
        ];
        queue.write_buffer(&buffers.post, 0, bytemuck::cast_slice(&post));
        let reads_under = pfx.passes.iter().any(|p| p.inputs.contains(&PassInput::Backdrop));
        let mode = match (pfx.alpha, reads_under) {
            (false, _) => 0.0f32,
            (true, false) => 1.0,
            (true, true) => 2.0,
        };
        queue.write_buffer(&buffers.out, 0, bytemuck::cast_slice(&[mode, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
        let bloom_view = bloomed.as_ref().map_or(&gpu.blank.view, |t| &t.view);
        let composite = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fosfora finish"),
            layout: &shared.finish.composite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&scene.view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(bloom_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: buffers.post.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&io.src.view) },
                wgpu::BindGroupEntry { binding: 7, resource: buffers.out.as_entire_binding() },
            ],
        });
        steps.push(Step { pipeline: shared.finish.composite.clone(), bind_group: composite, view: out.view.clone() });
        if let Some(a) = &bloomed {
            cx.pool.release(a);
        }

        cx.passes.push(Pass {
            draw: Draw::Custom(Box::new(move |encoder: &mut wgpu::CommandEncoder| {
                let mut particles = particles.as_ref().map(|p| p.lock().unwrap_or_else(|e| e.into_inner()));
                // The simulation runs first, so passes that read the particles' velocity
                // picture get this frame's.
                if let Some(ps) = &particles {
                    ps.dispatch(encoder, &queue_for_step);
                }
                for (n, step) in steps.iter().enumerate() {
                    if n == pass_steps
                        && let Some(ps) = &mut particles
                    {
                        ps.render(encoder, &queue_for_step, &scene_view);
                        ps.flip();
                    }
                    let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("fosfora"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &step.view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    rp.set_pipeline(&step.pipeline);
                    rp.set_bind_group(0, &step.bind_group, &[]);
                    rp.draw(0..3, 0..1);
                }
            })),
            target: out.view.clone(),
            format: out.format,
            clear: TRANSPARENT,
            uniforms: Uniforms::default(),
            a: None,
            b: None,
            vertices: 3,
            instances: 1,
        });
        self.parity = 1 - self.parity;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats() {
        assert_eq!(half(0.0), 0);
        assert_eq!(half(1.0), 0x3c00);
        assert_eq!(half(-2.0), 0xc000);
        assert_eq!(half(0.5), 0x3800);
        assert_eq!(half(1e9), 0x7bff);
        assert_eq!(half(1e-9), 0);
    }

    #[test]
    fn the_finish_and_the_preamble_validate() {
        validate(&format!("{VS_UV}{BLOOM_EXTRACT}")).unwrap();
        validate(&format!("{VS_UV}{BLOOM_BLUR}")).unwrap();
        validate(&format!("{VS_UV}{}\n{POST_COMPOSITE}\n{FINISH_OUT}", LIBS[3])).unwrap();
        let plain = "@fragment fn fs_main(@builtin(position) p: vec4f) -> @location(0) vec4f { return input1(p.xy) * param(3u) + feedback(p.xy) * u.kick; }";
        validate(&pass_source(plain, 2)).unwrap();
    }
}
