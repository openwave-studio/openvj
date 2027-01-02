//! openVJ's GPU engine.
//!
//! Each frame is built as a list of fullscreen passes
//! (clip → layer effects → blend → composition effects → master),
//! then encoded and submitted in one command buffer.
//!
//! Mixing and effects run in 16-bit float (`Rgba16Float`) so feedback effects and soft
//! gradients don't band. The targets the UI shows (output, preview, thumbnails) are
//! `Rgba8Unorm` with `TEXTURE_BINDING | RENDER_ATTACHMENT`, which Slint imports without copies.
//!
//! Effects are ISF files (see `openvj_core::isf`), compiled on first use by [`isf`].

mod effects;
mod fosfora;
mod isf;
mod mapping;
mod media;
mod milkdrop;
mod mix;
mod pool;
mod present;
mod recorder;
mod shapes;
mod thumbnails;
mod visual;
mod xray;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bytemuck::{Pod, Zeroable};
use openvj_core::isf::eval_size;
use openvj_core::{Clip, ClipId, ClipSource, Composition, Effect, EffectType, ModInputs, OutputSetup, RouterInput};

use crate::isf::CompiledEffect;
use crate::mix::cover_scale;
pub use crate::present::{Overlay, Presenter, Window as PresentWindow, fit};
pub use crate::thumbnails::{LIBRARY_THUMB_SIZE, Thumbnail, ThumbnailSource, effect_test_source, thumbnail_clip};

pub use wgpu;

/// Checks that an effect's GLSL (or a fosfora file's WGSL) compiles, without a GPU. Effect folders use it so broken
/// files show their error in the browser before anyone adds them.
pub fn check_effect(def: &openvj_core::isf::EffectDef) -> Result<(), String> {
    if let Some(pfx) = &def.fosfora {
        return fosfora::check(def, pfx);
    }
    isf::parse(def)?;
    isf::parse_vertex(def).map(|_| ())
}

/// The limits to open the GPU device with, given what the adapter allows. Particle pieces
/// need compute shaders with many storage buffers and a fifth bind group, which desktop
/// GPUs have; on an adapter without them openVJ still runs and only those pieces are
/// refused.
pub fn device_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    let particles = wgpu::Limits {
        max_storage_buffers_per_shader_stage: 16,
        max_bind_groups: 5,
        max_storage_buffer_binding_size: adapter.max_storage_buffer_binding_size,
        max_buffer_size: adapter.max_buffer_size,
        ..wgpu::Limits::default()
    }
    .using_resolution(adapter.clone());
    if particles.check_limits(adapter) {
        particles
    } else {
        wgpu::Limits::downlevel_defaults().using_resolution(adapter.clone())
    }
}

/// Size of live clip thumbnails in the grid.
pub const THUMB_SIZE: (u32, u32) = (192, 108);
/// Seconds between live thumbnail refreshes (15 fps). They're small grid previews, so
/// redrawing them at full frame rate would spend GPU time nobody sees.
const THUMB_INTERVAL: f64 = 1.0 / 15.0;
/// Format of everything the UI displays.
const LDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Format of the mixing and effect targets.
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Format of [`Engine::shared`] pictures, the one Syphon (and most sharing APIs) expects.
const SHARE: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// A picture the engine can keep a copy of for other apps (Syphon outputs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shared {
    /// The final mix, after the master.
    Output,
    /// A layer by index, with its effects, before its opacity and blend: what a Layer
    /// Router reading it shows. Transparent while the layer doesn't draw.
    Layer(usize),
    /// A group by index, with its effects, before its opacity and blend.
    Group(usize),
}
const MODE_MASTER: u32 = 100;
const MODE_MIX: u32 = 101;
/// Per-pass uniform slot size; covers `min_uniform_buffer_offset_alignment` everywhere.
const UNIFORM_STRIDE: u64 = 256;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Uniforms {
    res: [f32; 2],
    time: f32,
    beat: f32,
    params: [f32; 4],
    kind: u32,
    mode: u32,
    opacity: f32,
    /// Blend passes: 1 when the base is the composition, which sits on opaque black, so
    /// Mask, Stencil and Silhouette darken it; 0 when it can be transparent (a group), so
    /// they take away coverage instead.
    opaque_base: f32,
    uv_scale: [f32; 2],
    uv_offset: [f32; 2],
    /// Media passes: the part of tex_a (xy) and tex_b (zw) holding the picture.
    crop: [f32; 4],
}

/// A texture the engine renders into.
#[derive(Clone)]
pub struct Target {
    pub texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    id: u64,
}

impl Target {
    fn new(device: &wgpu::Device, label: &str, width: u32, height: u32, format: wgpu::TextureFormat) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view, width, height, format, id: NEXT.fetch_add(1, Ordering::Relaxed) }
    }
}

/// How a block-compressed media frame is stored; see [`Engine::set_media_bc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BcLayout {
    /// BC1, always opaque (DXV normal quality, HAP).
    Bc1Opaque,
    /// BC3 with premultiplied alpha (DXV normal quality with alpha).
    Bc3Premultiplied,
    /// BC3 with straight alpha (HAP Alpha).
    Bc3,
    /// BC7 with straight alpha (HAP R).
    Bc7,
    /// BC4 luma plus half-size BC5 Co/Cg (DXV high quality).
    YCoCg,
    /// BC5 luma/alpha plus half-size BC5 Co/Cg (DXV high quality with alpha).
    YCoCgAlpha,
    /// BC3 holding scaled YCoCg: R = Co, G = Cg, B = scale, A = luma (HAP Q).
    ScaledYCoCg,
    /// Scaled YCoCg BC3 plus a full-size BC4 alpha texture (HAP Q Alpha).
    ScaledYCoCgAlpha,
}

impl BcLayout {
    fn formats(self) -> (wgpu::TextureFormat, Option<wgpu::TextureFormat>) {
        use wgpu::TextureFormat as F;
        match self {
            BcLayout::Bc1Opaque => (F::Bc1RgbaUnorm, None),
            BcLayout::Bc3Premultiplied | BcLayout::Bc3 | BcLayout::ScaledYCoCg => (F::Bc3RgbaUnorm, None),
            BcLayout::Bc7 => (F::Bc7RgbaUnorm, None),
            BcLayout::YCoCg => (F::Bc4RUnorm, Some(F::Bc5RgUnorm)),
            BcLayout::YCoCgAlpha => (F::Bc5RgUnorm, Some(F::Bc5RgUnorm)),
            BcLayout::ScaledYCoCgAlpha => (F::Bc3RgbaUnorm, Some(F::Bc4RUnorm)),
        }
    }

    /// How many times smaller the second texture is than the first, in each direction.
    fn second_divisor(self) -> u32 {
        match self {
            BcLayout::YCoCg | BcLayout::YCoCgAlpha => 2,
            _ => 1,
        }
    }

    /// `u.mode` of `fs_media` (the MEDIA_* constants in shaders.wgsl).
    fn shader_mode(self) -> u32 {
        match self {
            BcLayout::Bc3 | BcLayout::Bc7 => 0,
            BcLayout::Bc1Opaque => 1,
            BcLayout::Bc3Premultiplied => 2,
            BcLayout::YCoCg => 3,
            BcLayout::YCoCgAlpha => 4,
            BcLayout::ScaledYCoCg => 5,
            BcLayout::ScaledYCoCgAlpha => 6,
        }
    }
}

/// A block-compressed frame, uploaded as-is and expanded by the GPU when sampled.
#[derive(Debug, Clone, Copy)]
pub struct BcFrame<'a> {
    pub layout: BcLayout,
    /// Visible size.
    pub width: u32,
    pub height: u32,
    /// Size of `data` in pixels, multiples of 4 and at least the visible size.
    pub coded_width: u32,
    pub coded_height: u32,
    /// Blocks in row-major order.
    pub data: &'a [u8],
    /// The second texture's blocks, for layouts that have one: BC5 Co/Cg at half width
    /// (DXV high quality) or BC4 alpha at full width (HAP Q Alpha).
    pub chroma: &'a [u8],
    /// Height of the second texture in pixels.
    pub chroma_height: u32,
}

/// What a media texture was created for; a frame with another shape needs new textures.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MediaShape {
    Rgba(u32, u32),
    Bc(BcLayout, u32, u32, u32),
}

struct MediaTexture {
    shape: MediaShape,
    textures: Vec<wgpu::Texture>,
    view: wgpu::TextureView,
    chroma: Option<wgpu::TextureView>,
    /// Visible size.
    width: u32,
    height: u32,
    mode: u32,
    crop: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Pipeline {
    Generator,
    Media,
    Blend,
    /// The Shapes generator's instanced draw, and the pass after it (see shapes.rs).
    Shapes,
    Unpremultiply,
}

/// The device and the few GPU objects every kind of visual draws with.
pub(crate) struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub sampler: wgpu::Sampler,
    /// The same, repeating at the edges (ISF files that name `isf_sampler_repeat`).
    pub repeat_sampler: wgpu::Sampler,
    pub shader: wgpu::ShaderModule,
    /// A transparent 1×1 texture: the `inputImage` of ISF generators.
    pub blank: Target,
    pub dummy: wgpu::TextureView,
}

/// What visuals of one kind share, loaded or compiled on first use.
#[derive(Default)]
pub(crate) struct Assets {
    /// By effect id: the [`EffectType::version`] compiled and the result.
    pub compiled: HashMap<String, (u64, Result<Arc<CompiledEffect>, String>)>,
    /// Images ISF files import (`IMPORTED`), by file, loaded once.
    pub imported: HashMap<PathBuf, wgpu::TextureView>,
    /// Imported images that failed to load, reported once.
    pub missing_images: HashSet<PathBuf>,
    /// The X-Ray effect's meshes and pipelines, loaded on first use (or why they couldn't be).
    pub xray: Option<Result<xray::Xray, String>>,
    /// What fosfora visuals share: compiled files, the finish and the audio pictures.
    pub fosfora: Option<Box<fosfora::Shared>>,
    /// How many particles fosfora's particle pieces get.
    pub particle_quality: openvj_core::fosfora::ParticleQuality,
    /// Most particles a piece may have, whatever the quality; 0 for no limit. Tests set it:
    /// they draw on a CPU.
    pub particle_cap: u32,
}

/// See [`Draw::Custom`].
pub(crate) type CustomStep = Box<dyn FnOnce(&mut wgpu::CommandEncoder) + Send>;

enum Draw {
    Clear,
    Builtin(Pipeline),
    Isf {
        fx: Arc<CompiledEffect>,
        /// (binding, packed bytes) per uniform block.
        blocks: Vec<(u32, Vec<u8>)>,
        /// (binding, view) per texture.
        textures: Vec<(u32, wgpu::TextureView)>,
    },
    /// A step that encodes its own GPU work instead of one fullscreen draw: its own render
    /// passes (meshes, depth), compute passes, or another engine's frame. It gets the frame's
    /// encoder at its place in the order; the recorder opens no pass for it.
    Custom(CustomStep),
}

/// One fullscreen draw, or just a clear.
struct Pass {
    draw: Draw,
    target: wgpu::TextureView,
    format: wgpu::TextureFormat,
    clear: wgpu::Color,
    uniforms: Uniforms,
    a: Option<wgpu::TextureView>,
    b: Option<wgpu::TextureView>,
    /// Built-in draws: a fullscreen triangle once, unless a pass says otherwise.
    vertices: u32,
    instances: u32,
}

impl Pass {
    fn clear(target: &Target, color: wgpu::Color) -> Self {
        Self::builtin(None, target, color, Uniforms::default(), None, None)
    }

    fn builtin(
        pipeline: Option<Pipeline>,
        target: &Target,
        clear: wgpu::Color,
        uniforms: Uniforms,
        a: Option<wgpu::TextureView>,
        b: Option<wgpu::TextureView>,
    ) -> Self {
        Self {
            draw: pipeline.map_or(Draw::Clear, Draw::Builtin),
            target: target.view.clone(),
            format: target.format,
            clear,
            uniforms,
            a,
            b,
            vertices: 3,
            instances: 1,
        }
    }
}

#[derive(Clone)]
struct Targets {
    clip_a: Target,
    clip_b: Target,
    layer_mix: Target,
    /// Ping-pong pair a layer group is mixed in before it joins the composition.
    group: [Target; 2],
    comp: [Target; 2],
    output: Target,
    preview: Target,
}

impl Targets {
    fn new(device: &wgpu::Device, w: u32, h: u32) -> Self {
        let hdr = |label| Target::new(device, label, w, h, HDR);
        Self {
            clip_a: hdr("clip a"),
            clip_b: hdr("clip b"),
            layer_mix: hdr("layer mix"),
            group: [hdr("group 0"), hdr("group 1")],
            comp: [hdr("comp 0"), hdr("comp 1")],
            output: Target::new(device, "output", w, h, LDR),
            preview: Target::new(device, "preview", w, h, LDR),
        }
    }
}

/// A pass target of one effect instance, double-buffered so a pass can read the previous
/// frame's contents while writing new ones.
struct FxBuffer {
    pair: [Target; 2],
    /// Index of the side holding the latest contents.
    latest: usize,
}

/// GPU state of one effect instance (one [`Effect::uid`]).
#[derive(Default)]
struct FxState {
    /// [`EffectType::version`] the buffers were made for.
    version: u64,
    buffers: HashMap<String, FxBuffer>,
    frame: u32,
    last_time: Option<f64>,
}

pub struct Engine {
    gpu: Gpu,
    assets: Assets,
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<(Pipeline, wgpu::TextureFormat), wgpu::RenderPipeline>,
    uniform_buf: wgpu::Buffer,
    uniform_slots: u64,
    fx_uniform_buf: wgpu::Buffer,
    targets: Targets,
    /// Scratch pictures for effect chains, overlays and stand-ins (see [`pool`]).
    pool: pool::Pool,
    thumbs: HashMap<ClipId, Target>,
    media: HashMap<ClipId, MediaTexture>,
    /// Effects and ISF generators in use, by instance key: an effect's uid, mixed with
    /// the slot it draws for when it is a clip's generator.
    instances: HashMap<visual::Key, Box<dyn visual::Visual>>,
    /// Effect instances that ran this frame.
    fx_seen: HashSet<visual::Key>,
    /// The audio spectrum and waveform for ISF files, one texel per bin (see [`Engine::set_spectrum`]).
    spectrum: wgpu::Texture,
    spectrum_view: wgpu::TextureView,
    /// Whether the spectrum texture holds silence.
    spectrum_silent: bool,
    /// The same audio in Shadertoy's 512×2 sound-channel layout.
    shadertoy_audio: wgpu::Texture,
    shadertoy_audio_view: wgpu::TextureView,
    /// The waveform and spectrum as ISF `audio` and `audioFFT` inputs read them.
    isf_audio: effects::IsfAudio,
    /// The composition's colour pools as textures, and the active one, for the Shapes generator.
    pool_strips: Vec<shapes::PoolStrip>,
    active_pool: usize,
    /// Pictures Layer Router clips read, by input: each is written when its input has been
    /// drawn, so a router drawn before its input shows the previous frame. Only inputs a
    /// playing router uses are kept.
    routes: HashMap<RouterInput, Target>,
    mapper: mapping::Mapper,
    /// A BGRA copy of the output for other apps, while one is wanted.
    /// BGRA copies for other apps, by what they show. See [`Engine::share`].
    shared: HashMap<Shared, Target>,
    /// When live thumbnails were last drawn, on the composition clock.
    thumbs_at: Option<f64>,
    /// Passes in the last frame; tests use it to catch work creeping into every frame.
    last_passes: usize,
    /// Whether this frame's preview was already drawn from a clip on screen.
    previewed: bool,
    /// Where the tracked head is in each clip's picture (see [`Engine::set_head`]).
    heads: HashMap<ClipId, openvj_core::xray::HeadFit>,
    /// The head in the picture the effects being recorded work on, and how that picture
    /// covers its target.
    head_now: Option<(openvj_core::xray::HeadFit, [f32; 2])>,
    /// This frame's audio for MilkDrop: mono samples, their rate and the Reactivity gain.
    pcm: Vec<f32>,
    pcm_rate: u32,
    pcm_gain: f32,
    /// Frames rendered so far, and the composition time of the one being built.
    frame_no: u64,
    now: f64,
    /// Library thumbnails rendered a step per frame (see [`thumbnails`]).
    thumbnails: thumbnails::Thumbnails,
    /// A clip outside the composition shown on the Preview (a library item being
    /// auditioned), and when it started on the composition clock.
    audition: Option<(Clip, Option<f64>)>,
}

/// The clip id to give an auditioned clip: far from any composition's and the Player's.
pub const AUDITION_CLIP: ClipId = ClipId(u64::MAX - (1 << 40));

/// Width of the spectrum texture (openvj-audio's `SPECTRUM_BINS`).
pub const SPECTRUM_BINS: u32 = 256;

const TRANSPARENT: wgpu::Color = wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

impl Engine {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, width: u32, height: u32) -> Self {
        let blank = Target::new(&device, "blank", 1, 1, HDR);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("openvj shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("openvj bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(size_of::<Uniforms>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                tex_entry(2),
                tex_entry(3),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("openvj pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let make = |entry: &str, format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let mut pipelines = HashMap::new();
        for format in [LDR, HDR] {
            pipelines.insert((Pipeline::Generator, format), make("fs_generator", format));
            pipelines.insert((Pipeline::Media, format), make("fs_media", format));
            pipelines.insert((Pipeline::Blend, format), make("fs_blend", format));
        }
        pipelines.insert((Pipeline::Blend, SHARE), make("fs_blend", SHARE));
        pipelines.extend(shapes::pipelines(&device, &pipeline_layout));

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("openvj sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let repeat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("openvj repeat sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });
        let dummy = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("dummy"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: LDR,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let uniform_slots = 64;
        let uniform_buf = Self::create_uniform_buffer(&device, uniform_slots * UNIFORM_STRIDE);
        let fx_uniform_buf = Self::create_uniform_buffer(&device, 64 * UNIFORM_STRIDE);
        let targets = Targets::new(&device, width, height);
        let mapper = mapping::Mapper::new(&device, &queue);
        let spectrum = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("audio spectrum"),
            size: wgpu::Extent3d { width: SPECTRUM_BINS, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let isf_audio = effects::IsfAudio::new(&device);
        let spectrum_view = spectrum.create_view(&Default::default());
        let (sw, sh) = isf::SHADERTOY_AUDIO_SIZE;
        let shadertoy_audio = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadertoy audio"),
            size: wgpu::Extent3d { width: sw, height: sh, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let shadertoy_audio_view = shadertoy_audio.create_view(&Default::default());
        Self {
            gpu: Gpu { device, queue, sampler, repeat_sampler, shader, blank, dummy },
            assets: Assets::default(),
            layout,
            pipelines,
            uniform_buf,
            uniform_slots,
            fx_uniform_buf,
            targets,
            thumbs: HashMap::new(),
            media: HashMap::new(),
            pool: pool::Pool::default(),
            instances: HashMap::new(),
            fx_seen: HashSet::new(),
            spectrum,
            spectrum_view,
            spectrum_silent: false,
            shadertoy_audio,
            shadertoy_audio_view,
            isf_audio,
            pool_strips: Vec::new(),
            active_pool: 0,
            routes: HashMap::new(),
            mapper,
            shared: HashMap::new(),
            thumbs_at: None,
            last_passes: 0,
            previewed: false,
            heads: HashMap::new(),
            head_now: None,
            pcm: Vec::new(),
            pcm_rate: 48_000,
            thumbnails: Default::default(),
            audition: None,
            pcm_gain: 1.0,
            frame_no: 0,
            now: 0.0,
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.gpu.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.gpu.queue
    }

    pub fn size(&self) -> (u32, u32) {
        (self.targets.output.width, self.targets.output.height)
    }

    /// Recreates the composition-sized targets. Textures from [`Engine::output`] and
    /// [`Engine::preview`] must be fetched again afterwards.
    pub fn resize(&mut self, width: u32, height: u32) {
        if (width, height) != self.size() {
            self.targets = Targets::new(&self.gpu.device, width.max(16), height.max(16));
            self.instances.clear();
            let wanted: Vec<Shared> = self.shared.keys().copied().collect();
            self.shared.clear();
            self.share(wanted);
        }
    }

    /// Sets which pictures are shared with other apps (Syphon). From the next frame on,
    /// each is copied into a `Bgra8Unorm` texture of the composition size, one fullscreen
    /// pass apiece; the rest are let go.
    pub fn share(&mut self, wanted: impl IntoIterator<Item = Shared>) {
        let wanted: HashSet<Shared> = wanted.into_iter().collect();
        self.shared.retain(|what, _| wanted.contains(what));
        let (w, h) = self.size();
        for what in wanted {
            let device = &self.gpu.device;
            self.shared.entry(what).or_insert_with(|| Target::new(device, "shared picture", w, h, SHARE));
        }
    }

    /// The BGRA copy of `what` from the last frame, while [`Engine::share`] asks for it.
    pub fn shared(&self, what: Shared) -> Option<&Target> {
        self.shared.get(&what)
    }

    /// The final mix.
    pub fn output(&self) -> &Target {
        &self.targets.output
    }

    /// The clip passed to [`Engine::render`] as `preview`, rendered on its own.
    /// Draws every screen of `setup` from the output, through its slices, warps and masks.
    /// Call after [`Engine::render`]. With `test_card`, slices show a grid instead of the output.
    pub fn map_output(&mut self, setup: &OutputSetup, test_card: bool) {
        let comp = self.targets.output.clone();
        self.mapper.render(&self.gpu.device, &self.gpu.queue, &self.gpu.sampler, setup, &comp, test_card);
    }

    /// Screen `index` as last drawn by [`Engine::map_output`]. Its texture changes when the
    /// screen's size changes, so fetch it again after changing the setup.
    pub fn screen(&self, index: usize) -> Option<&Target> {
        self.mapper.screen(index)
    }

    pub fn preview(&self) -> &Target {
        &self.targets.preview
    }

    /// Shows a clip that isn't in the composition on the Preview, from its start, instead of
    /// the selected clip; `None` gives the Preview back. The clip's id must not be one the
    /// composition uses (see [`AUDITION_CLIP`]).
    pub fn audition(&mut self, clip: Option<Clip>) {
        self.audition = clip.map(|c| (c, None));
    }

    /// The auditioned clip, to change its parameters while it plays on.
    pub fn audition_clip_mut(&mut self) -> Option<&mut Clip> {
        self.audition.as_mut().map(|(c, _)| c)
    }

    /// Whether a clip is being auditioned on the Preview.
    pub fn auditioning(&self) -> bool {
        self.audition.is_some()
    }

    /// Live thumbnail for a generator or live input clip, created on first use.
    pub fn thumb(&mut self, id: ClipId) -> &Target {
        let device = &self.gpu.device;
        self.thumbs.entry(id).or_insert_with(|| Target::new(device, "thumb", THUMB_SIZE.0, THUMB_SIZE.1, LDR))
    }

    /// Why a MilkDrop clip's preset doesn't play (it failed to load), once it has been tried.
    pub fn milk_error(&self, id: ClipId) -> Option<&str> {
        let kind = std::mem::discriminant(&ClipSource::Milkdrop { preset: String::new() });
        self.instances.get(&visual::Key::Clip(id, kind))?.error()
    }

    /// The audio MilkDrop presets hear in the next frame: the mono samples (−1..1) captured
    /// since the last frame, at `sample_rate`, scaled by `gain` (the composition's
    /// Reactivity). Without a call, presets hear silence.
    /// Sets how many particles fosfora's particle pieces get. Playing pieces start again
    /// with the new count.
    pub fn set_particle_quality(&mut self, quality: openvj_core::fosfora::ParticleQuality) {
        self.assets.particle_quality = quality;
    }

    pub fn particle_quality(&self) -> openvj_core::fosfora::ParticleQuality {
        self.assets.particle_quality
    }

    pub fn set_audio_samples(&mut self, samples: &[f32], sample_rate: u32, gain: f32) {
        self.pcm.clear();
        self.pcm.extend_from_slice(samples);
        self.pcm_rate = sample_rate.max(1);
        self.pcm_gain = gain;
    }
}

#[cfg(test)]
mod tests;

/// The engine can move to a thread of its own: nothing in it is tied to the thread that made it.
const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<Engine>();
};
