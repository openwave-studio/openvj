//! Helix (V22) — the recent audio history swept into a twisting ribbon you fly
//! along, rendered as volumetric density.
//!
//! The third density producer for the shared R3 marcher, after particle scatter
//! ([`crate::volumetric`]) and the Lattice CA ([`crate::lattice`]).
//! Like Lattice it owns its own `r32float` volume, fills it with the `pub(crate)`
//! helpers from `volumetric`, and hands density + aux to [`create_raymarch`].
//!
//! **Axis convention: +Z is now, −Z is the oldest retained slice.** The camera
//! looks down −Z, so history recedes ahead of the viewer.
//!
//! The history itself is a small CPU-written ring of [`HelixSlice`] records —
//! one per *slice tick*, not per frame. Ticks run at a fixed [`HelixParams::slice_rate`]
//! so the window spans `slice_count / slice_rate` seconds no matter what the frame
//! rate is doing; at the defaults that is 256 / 32 = 8 seconds. `ParticleSystem`
//! only ever sees CPU-side [`AudioFeatures`], so Helix deliberately does not reach
//! for the A17 GPU audio textures — they are not plumbed to this side of the app,
//! and a 16 KB ring is cheaper than making them so.
//!
//! Each frame the sweep shader rebuilds the entire volume from that ring. See
//! `helix_sweep.wgsl` for why a whole-volume rewrite beats appending one Z-slice.

use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayoutDescriptor, CommandEncoder,
    ComputePipeline, Device, Queue, RenderPipeline, ShaderStages, TextureFormat, TextureView,
};

use crate::audio::features::AudioFeatures;
use crate::volumetric::{
    VolumetricParams, VolumetricUniforms, create_compute_pipeline, create_raymarch,
    storage_ro_entry, storage_texture_3d_entry, uniform_entry,
};

/// `@workgroup_size(4,4,4)` — a 4^3 block of voxels per workgroup.
const HELIX_WORKGROUP: u32 = 4;

/// Default voxel resolution per axis. Shares the Lattice ladder (32/64/128/256).
pub const DEFAULT_GRID_RES: u32 = 128;

/// Retained history slices. 256 at the default 32 Hz tick = an 8-second ribbon.
pub const DEFAULT_SLICE_COUNT: u32 = 256;

/// Bounds on the ring length. The floor keeps `slice_lerp` well-defined; the
/// ceiling keeps the buffer trivially small (1024 * 64 B = 64 KB).
const MIN_SLICE_COUNT: u32 = 16;
const MAX_SLICE_COUNT: u32 = 1024;

pub fn clamp_slice_count(n: u32) -> u32 {
    n.clamp(MIN_SLICE_COUNT, MAX_SLICE_COUNT)
}

/// Allowed grid resolutions, mirroring [`crate::lattice::GRID_RES_CHOICES`].
pub const GRID_RES_CHOICES: [u32; 4] = [32, 64, 128, 256];

pub fn clamp_grid_res(g: u32) -> u32 {
    *GRID_RES_CHOICES
        .iter()
        .min_by_key(|c| c.abs_diff(g))
        .unwrap_or(&DEFAULT_GRID_RES)
}

// --- GPU blocks ---------------------------------------------------------------

/// GPU-side uniform block for `cs_sweep`. Declared inline in `helix_sweep.wgsl`
/// (single consumer, so there is no duplication to hoist into a preamble the way
/// `VolUniforms` / `LatticeUniforms` are). 12 scalars = 48 bytes, a multiple of 16
/// for the uniform address space; `helix_uniforms_is_48_bytes` asserts it.
#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
pub struct HelixUniforms {
    pub grid_res: u32,
    pub slice_count: u32,
    pub head: u32, // ring index of the newest slice
    pub time: f32,
    pub radius: f32,
    pub thickness: f32,
    pub twist_gain: f32,
    pub spectrum_gain: f32,
    pub wander: f32,
    pub ripple_gain: f32,
    pub hue_spread: f32,
    pub _pad0: f32,
}

/// One retained moment of audio. 16 floats = 64 bytes; byte-matches `HelixSlice`
/// in `helix_sweep.wgsl`, which reads it as four `vec4f`.
#[repr(C)]
#[derive(Debug, Copy, Clone, Default, Pod, Zeroable)]
pub struct HelixSlice {
    /// sub_bass, bass, low_mid, mid
    pub bands_lo: [f32; 4],
    /// upper_mid, presence, brilliance, rms
    pub bands_hi: [f32; 4],
    /// centre_x, centre_y, twist (accumulated, wrapped), centroid 0..1
    pub path: [f32; 4],
    /// kick, wave_lo, wave_hi, unused
    pub extra: [f32; 4],
}

// --- Host-side params ----------------------------------------------------------

/// Tunable Helix parameters. Held on the effect's `ParticleSystem`, built from the
/// `.pfx` definition at load and edited live from the Helix panel. Embeds a
/// [`VolumetricParams`] for the reused camera / palette / marcher controls, the
/// same way [`crate::lattice::LatticeParams`] does.
#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HelixParams {
    /// Camera / palette / look — reuses the R3 marcher's tunables.
    pub render: VolumetricParams,
    /// Voxel resolution per axis.
    pub grid_res: u32,
    /// Retained history slices.
    pub slice_count: u32,
    /// History ticks per second. Window length = `slice_count / slice_rate`.
    pub slice_rate: f32,
    /// Base cross-section radius, in unit-cube units.
    pub radius: f32,
    /// Shell half-thickness. The ribbon is hollow; the camera flies inside it.
    pub thickness: f32,
    /// Radians of profile rotation per unit Z — the corkscrew.
    pub twist_gain: f32,
    /// Extra twist accumulated per second, scaled by `beat_phase` so the ribbon
    /// turns in time with the track.
    pub twist_rate: f32,
    /// How far the 7 band energies deform the radius profile.
    pub spectrum_gain: f32,
    /// Centreline excursion from the Z axis.
    pub wander: f32,
    /// Speed of the centreline's drift.
    pub wander_rate: f32,
    /// Waveform ripple depth on the shell.
    pub ripple_gain: f32,
    /// Spread of the centroid → hue mapping written into the aux volume.
    pub hue_spread: f32,
}

impl Default for HelixParams {
    fn default() -> Self {
        Self {
            render: VolumetricParams {
                // The camera lives INSIDE the volume looking down -Z; the orbit
                // defaults would put it outside looking in. cam_distance is the
                // camera's Z coordinate in this mode — just inside the "now" face.
                cam_mode: 1,
                cam_distance: 0.80,
                cam_yaw: 0.0,
                cam_pitch: 0.0,
                // Tube envelope: fade at the far end only, so the walls the camera
                // flies between keep their brightness.
                env_shape: 2,
                // Inside a hollow shell, rays that graze along the wall accumulate
                // a very long optical path. High absorption with LOW emission is
                // what keeps that from washing the frame to flat fog: near material
                // then occludes far material instead of adding to it.
                absorption: 3.4,
                emission_gain: 0.42,
                // Narrower than the orbit default — a wide field puts the near wall
                // across the whole frame edge and buries the tunnel.
                fov: 2.1,
                density_threshold: 0.02,
                march_steps: 96,
                jitter_amp: 1.0,
                // Fine, strong FBM: from inside, the wall is close and the marcher's
                // detail noise is what gives it surface texture. The orbit default
                // (3.0) is tuned for viewing a whole volume from outside.
                detail_scale: 9.0,
                detail_strength: 0.55,
                // aux carries centroid-as-hue, so the marcher's age tint is the
                // colour channel here rather than an off-by-default extra.
                age_influence: 0.6,
                ..VolumetricParams::default()
            },
            grid_res: DEFAULT_GRID_RES,
            slice_count: DEFAULT_SLICE_COUNT,
            slice_rate: 32.0,
            radius: 0.58,
            // A tight shell is what makes the ribbon read as a ribbon from inside.
            // Widening this to 0.06 washed the flythrough into a soft funnel; grid
            // resolution turned out to matter far less (128^3 and 256^3 look nearly
            // identical at this thickness), so the default stays at 128.
            thickness: 0.032,
            twist_gain: 2.4,
            twist_rate: 0.9,
            spectrum_gain: 0.55,
            wander: 0.30,
            wander_rate: 0.17,
            ripple_gain: 0.05,
            hue_spread: 0.7,
        }
    }
}

impl HelixParams {
    pub fn build_uniforms(&self, head: u32, slice_count: u32, time: f32) -> HelixUniforms {
        HelixUniforms {
            grid_res: clamp_grid_res(self.grid_res),
            slice_count,
            head,
            time,
            radius: self.radius.max(0.01),
            thickness: self.thickness.max(1e-3),
            twist_gain: self.twist_gain,
            spectrum_gain: self.spectrum_gain.max(0.0),
            wander: self.wander,
            ripple_gain: self.ripple_gain,
            hue_spread: self.hue_spread,
            _pad0: 0.0,
        }
    }
}

// --- .pfx definition -----------------------------------------------------------

/// The `particles.helix` block of a `.pfx`. Present ⇒ the effect renders the swept
/// ribbon volume through the R3 marcher instead of particles, exactly as
/// `particles.lattice` does for the CA.
///
/// This block carries only what is NOT a performance knob. Everything a VJ would
/// reach for mid-set lives in the `.pfx` `inputs` instead, so it appears in the
/// Parameters panel and can be driven by MIDI / OSC / audio — see
/// [`HELIX_PARAM_NAMES`]. Declaring a value in both places would be two sources of
/// truth, and the param would silently win every frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HelixDef {
    /// Reallocates the density + aux volumes, so it is deliberately not bindable.
    pub grid_res: u32,
    /// Reallocates the history ring, likewise.
    pub slice_count: u32,
    pub slice_rate: f32,
    pub twist_rate: f32,
    pub wander_rate: f32,
    pub look: HelixLookDef,
}

impl Default for HelixDef {
    fn default() -> Self {
        let p = HelixParams::default();
        Self {
            grid_res: p.grid_res,
            slice_count: p.slice_count,
            slice_rate: p.slice_rate,
            twist_rate: p.twist_rate,
            wander_rate: p.wander_rate,
            look: HelixLookDef::default(),
        }
    }
}

/// The shared-marcher look block of a [`HelixDef`] — the subset of
/// [`VolumetricParams`] a `.pfx` may tune that is NOT already a bindable param.
/// Defaults come from [`HelixParams::default`], NOT [`VolumetricParams::default`]:
/// the flythrough needs its own camera, envelope and absorption, and inheriting
/// the orbit defaults would put the camera outside the volume.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HelixLookDef {
    pub detail_strength: f32,
    pub detail_scale: f32,
    pub density_threshold: f32,
    /// Look direction offset from straight-ahead.
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    pub march_steps: u32,
    /// Strength of the per-slice hue tint in the marcher.
    pub age_influence: f32,
}

impl Default for HelixLookDef {
    fn default() -> Self {
        let v = HelixParams::default().render;
        Self {
            detail_strength: v.detail_strength,
            detail_scale: v.detail_scale,
            density_threshold: v.density_threshold,
            cam_yaw: v.cam_yaw,
            cam_pitch: v.cam_pitch,
            march_steps: v.march_steps,
            age_influence: v.age_influence,
        }
    }
}

impl From<&HelixDef> for HelixParams {
    fn from(def: &HelixDef) -> Self {
        let base = HelixParams::default();
        Self {
            render: VolumetricParams {
                detail_strength: def.look.detail_strength,
                detail_scale: def.look.detail_scale,
                density_threshold: def.look.density_threshold,
                cam_yaw: def.look.cam_yaw,
                cam_pitch: def.look.cam_pitch,
                march_steps: def.look.march_steps,
                age_influence: def.look.age_influence,
                // Not tunable from the .pfx: these define what Helix IS. A preset
                // that switched cam_mode back to orbit would just be a worse
                // Lattice.
                cam_mode: 1,
                env_shape: 2,
                ..base.render
            },
            grid_res: clamp_grid_res(def.grid_res),
            slice_count: clamp_slice_count(def.slice_count),
            slice_rate: def.slice_rate.clamp(1.0, 240.0),
            twist_rate: def.twist_rate,
            wander_rate: def.wander_rate,
            // The remaining fields are param-driven (see `apply_ui_params`); these
            // defaults only stand until the first frame forwards the slots, and in
            // headless probes that never do.
            ..base
        }
    }
}

// --- Bindable parameters -------------------------------------------------------

/// The `.pfx` `inputs` Helix declares, in slot order. Living in `inputs` rather
/// than the `helix` def block is what puts them in the Parameters panel and on the
/// binding bus — a contextual panel's state is not reachable from
/// `apply_binding_target`, so anything parked there can never be driven by MIDI,
/// OSC or audio.
///
/// Helix has no compute shader, so unlike a normal particle effect none of these
/// reach a sim through `effect_params`; they are read CPU-side into
/// [`HelixParams::apply_ui_params`], the same route Splat uses for its camera
/// slots. `helix_pfx_inputs_match_defaults` pins the `.pfx` defaults to
/// [`HelixParams::default`] so the two cannot drift.
pub const HELIX_PARAM_NAMES: [&str; 12] = [
    "radius",
    "thickness",
    "twist",
    "spectrum",
    "wander",
    "ripple",
    "depth",
    "zoom",
    "hue",
    "timbre_hue",
    "absorption",
    "emission",
];

impl HelixParams {
    /// Overwrite the performance knobs from this frame's param slots.
    ///
    /// Params are the source of truth for these fields, so this runs every frame
    /// while Helix is active; the values held in `HelixParams` between calls are
    /// only what the `.pfx`/preset seeded and what headless probes use.
    pub fn apply_ui_params(&mut self, p: &[f32; HELIX_PARAM_NAMES.len()]) {
        self.radius = p[0];
        self.thickness = p[1];
        self.twist_gain = p[2];
        self.spectrum_gain = p[3];
        self.wander = p[4];
        self.ripple_gain = p[5];
        self.render.cam_distance = p[6];
        self.render.fov = p[7];
        self.render.palette_hue = p[8];
        self.hue_spread = p[9];
        self.render.absorption = p[10];
        self.render.emission_gain = p[11];
    }
}

// --- History accumulation ------------------------------------------------------

/// CPU-side ring of retained slices plus the phases that must persist between
/// ticks. Split out from [`HelixSim`] so it can be unit-tested without a GPU.
#[derive(Debug, Clone)]
pub struct HelixHistory {
    slices: Vec<HelixSlice>,
    head: usize,
    /// Time owed to the next slice tick (seconds).
    accum: f32,
    /// Accumulated ribbon twist, WRAPPED to [-PI, PI] every tick.
    ///
    /// Wrapping is not cosmetic: an unbounded angle that is later eased or blended
    /// unwinds through every turn it ever accumulated. `slice_lerp` in the shader
    /// blends the short arc for the same reason.
    twist: f32,
    /// Phase of the centreline drift.
    wander_phase: f32,
    /// Number of ticks pushed since reset — the ring is only fully valid once this
    /// reaches `slices.len()`.
    pushed: u64,
}

impl HelixHistory {
    pub fn new(slice_count: u32) -> Self {
        let n = clamp_slice_count(slice_count) as usize;
        Self {
            slices: vec![HelixSlice::default(); n],
            head: 0,
            accum: 0.0,
            twist: 0.0,
            wander_phase: 0.0,
            pushed: 0,
        }
    }

    pub fn head(&self) -> u32 {
        self.head as u32
    }

    pub fn slices(&self) -> &[HelixSlice] {
        &self.slices
    }

    /// Ticks pushed since reset. Only the tick-rate tests read this; it exists to
    /// make "the window is N seconds, not N frames" directly assertable.
    #[cfg(test)]
    pub fn pushed(&self) -> u64 {
        self.pushed
    }

    /// Advance the tick clock and append however many slices are owed. Returns the
    /// number appended (0 on most frames, >1 only after a stall).
    ///
    /// Ticking on a wall-clock rate rather than per frame is what makes the ribbon
    /// a fixed number of SECONDS long regardless of frame rate.
    pub fn advance(&mut self, audio: &AudioFeatures, params: &HelixParams, dt: f32) -> u32 {
        let rate = params.slice_rate.clamp(1.0, 240.0);
        let period = 1.0 / rate;
        self.accum += dt.clamp(0.0, 0.25);
        let mut pushed = 0u32;
        // Cap the catch-up burst so a long stall cannot rewrite the whole ring in
        // one frame (it would erase the visible history in a single step).
        while self.accum >= period && pushed < 8 {
            self.accum -= period;
            self.push(audio, params, period);
            pushed += 1;
        }
        if self.accum >= period {
            self.accum = 0.0;
        }
        pushed
    }

    fn push(&mut self, audio: &AudioFeatures, params: &HelixParams, dt: f32) {
        // Twist advances faster on-beat, so the corkscrew is tempo-locked rather
        // than a constant spin. Wrapped every tick — see the field docs.
        let beat_drive = 0.5 + audio.beat_phase;
        self.twist += dt * params.twist_rate * beat_drive;
        self.twist = wrap_pi(self.twist);

        self.wander_phase += dt * params.wander_rate;
        // Two incommensurate rates so the centreline never repeats a loop; the
        // brightness of the moment nudges it, so the path is a record of the track.
        let tilt = (audio.centroid - 0.5) * 0.6;
        let cx = (self.wander_phase * std::f32::consts::TAU).sin()
            + 0.4 * (self.wander_phase * std::f32::consts::TAU * 1.7).cos()
            + tilt;
        let cy = (self.wander_phase * std::f32::consts::TAU * 1.31).cos()
            + 0.4 * (self.wander_phase * std::f32::consts::TAU * 0.63).sin();

        let slice = HelixSlice {
            bands_lo: [audio.sub_bass, audio.bass, audio.low_mid, audio.mid],
            bands_hi: [audio.upper_mid, audio.presence, audio.brilliance, audio.rms],
            path: [
                (cx * 0.5).clamp(-1.0, 1.0),
                (cy * 0.5).clamp(-1.0, 1.0),
                self.twist,
                audio.centroid.clamp(0.0, 1.0),
            ],
            // Waveform detail the band energies have averaged away. `onset` and
            // `flux` stand in for the min/max envelope, which is GPU-side only.
            extra: [audio.kick, audio.onset, audio.flux, 0.0],
        };

        self.head = (self.head + 1) % self.slices.len();
        self.slices[self.head] = slice;
        self.pushed += 1;
    }

    /// Where the camera should sit, and how far to bank, to be flying *inside* the
    /// ribbon at depth `z` (unit-cube coordinates, +1 = now).
    ///
    /// Without this the camera would sit on the Z axis while the ribbon wandered
    /// off it, and the flythrough would spend most of the track outside the tube
    /// looking at its flank. Returns `(x, y, roll)`.
    pub fn camera_pose(&self, params: &HelixParams, z: f32) -> (f32, f32, f32) {
        let n = self.slices.len();
        if n == 0 {
            return (0.0, 0.0, 0.0);
        }
        let t = ((z + 1.0) * 0.5).clamp(0.0, 1.0);
        let age = ((1.0 - t) * (n - 1) as f32).round() as usize;
        let idx = (self.head + n - age.min(n - 1)) % n;
        let s = self.slices[idx];
        (
            s.path[0] * params.wander,
            s.path[1] * params.wander,
            // Bank with the ribbon's twist so the horizon rolls with the corkscrew.
            s.path[2],
        )
    }
}

/// Wrap an angle to [-PI, PI].
///
/// Every accumulated angle in the codebase needs this: unwrapped, a later ease or
/// blend travels the long way round through every turn already accumulated.
fn wrap_pi(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

// --- The simulation ------------------------------------------------------------

/// Owns the history ring, the density + aux volumes it sweeps into, and the sweep
/// / raymarch pipelines. Self-contained density producer: build it at any allowed
/// resolution and it reuses the R3 marcher.
pub struct HelixSim {
    grid_res: u32,
    slice_count: u32,

    // Density volume written by the sweep, sampled by the marcher. Kept alive for
    // the bind groups (owned here, never re-read directly).
    #[allow(dead_code)]
    density_view: TextureView,
    #[allow(dead_code)]
    density_texture: wgpu::Texture,

    // Per-voxel hue (from the slice's spectral centroid); the marcher reads it as
    // its `aux` channel scaled by `age_influence`.
    #[allow(dead_code)]
    aux_view: TextureView,
    #[allow(dead_code)]
    aux_texture: wgpu::Texture,

    sweep_uniform_buffer: wgpu::Buffer,  // HelixUniforms
    render_uniform_buffer: wgpu::Buffer, // VolumetricUniforms (marcher)
    slice_buffer: wgpu::Buffer,          // ring of HelixSlice

    sweep_pipeline: ComputePipeline,
    sweep_bind_group: BindGroup,

    raymarch_pipeline: RenderPipeline,
    raymarch_bind_group: BindGroup,
}

impl HelixSim {
    pub fn new(
        device: &Device,
        hdr_format: TextureFormat,
        grid_res: u32,
        slice_count: u32,
    ) -> Self {
        let grid_res = clamp_grid_res(grid_res);
        let slice_count = clamp_slice_count(slice_count);

        let make_volume = |label: &str| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: grid_res,
                    height: grid_res,
                    depth_or_array_layers: grid_res,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: TextureFormat::R32Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };
        let (density_texture, density_view) = make_volume("helix-density");
        let (aux_texture, aux_view) = make_volume("helix-aux");

        let sweep_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("helix-sweep-uniforms"),
            size: std::mem::size_of::<HelixUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let render_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("helix-render-uniforms"),
            size: std::mem::size_of::<VolumetricUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let slice_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("helix-slices"),
            size: (slice_count as u64) * std::mem::size_of::<HelixSlice>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // --- Sweep pipeline: uniform + slice ring (ro) + density + aux (write) ---
        let sweep_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("helix-sweep-bgl"),
            entries: &[
                uniform_entry(0, ShaderStages::COMPUTE),
                storage_ro_entry(1),         // slices
                storage_texture_3d_entry(2), // density_out
                storage_texture_3d_entry(3), // aux_out
            ],
        });
        let sweep_pipeline = create_compute_pipeline(
            device,
            "helix-sweep",
            include_str!("../../../shaders/fosfora/shaders/builtin/helix_sweep.wgsl"),
            "cs_sweep",
            &sweep_bgl,
        );
        let sweep_bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("helix-sweep-bg"),
            layout: &sweep_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: sweep_uniform_buffer.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: slice_buffer.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&density_view),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&aux_view),
                },
            ],
        });

        // --- Ray march (shared R3 pipeline over the Helix density + hue aux) ---
        let (raymarch_pipeline, raymarch_bind_group) = create_raymarch(
            device,
            hdr_format,
            &render_uniform_buffer,
            &density_view,
            &aux_view,
        );

        log::info!("Helix sim initialized ({grid_res}^3, {slice_count} slices)");

        Self {
            grid_res,
            slice_count,
            density_view,
            density_texture,
            aux_view,
            aux_texture,
            sweep_uniform_buffer,
            render_uniform_buffer,
            slice_buffer,
            sweep_pipeline,
            sweep_bind_group,
            raymarch_pipeline,
            raymarch_bind_group,
        }
    }

    pub fn grid_res(&self) -> u32 {
        self.grid_res
    }

    pub fn slice_count(&self) -> u32 {
        self.slice_count
    }

    /// Upload the history ring. Cheap enough to do every frame (16 KB at the
    /// defaults) and far simpler than tracking which slices changed.
    pub fn upload_history(&self, queue: &Queue, history: &HelixHistory) {
        let n = self.slice_count as usize;
        let src = history.slices();
        // A resized ring is handled by uploading the overlap; the sim is rebuilt on
        // a real slice-count change, so this only guards the transient frame.
        let take = src.len().min(n);
        queue.write_buffer(&self.slice_buffer, 0, bytemuck::cast_slice(&src[..take]));
    }

    /// Upload the sweep uniforms (grid_res / slice_count re-stamped to this sim).
    pub fn upload_sweep_uniforms(&self, queue: &Queue, uniforms: &HelixUniforms) {
        let mut u = *uniforms;
        u.grid_res = self.grid_res;
        u.slice_count = self.slice_count;
        queue.write_buffer(&self.sweep_uniform_buffer, 0, bytemuck::bytes_of(&u));
    }

    /// Upload the ray-march camera/palette uniforms (grid_res re-stamped so the
    /// marcher samples the density texture at this sim's resolution).
    pub fn upload_render_uniforms(&self, queue: &Queue, uniforms: &VolumetricUniforms) {
        let mut u = *uniforms;
        u.grid_res = self.grid_res;
        queue.write_buffer(&self.render_uniform_buffer, 0, bytemuck::bytes_of(&u));
    }

    /// Rebuild the whole density + aux volume from the current history ring.
    pub fn sweep(&self, encoder: &mut CommandEncoder) {
        let g = self.grid_res.div_ceil(HELIX_WORKGROUP);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("helix-sweep"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.sweep_pipeline);
        pass.set_bind_group(0, &self.sweep_bind_group, &[]);
        pass.dispatch_workgroups(g, g, g);
    }

    pub fn render_raymarch(&self, encoder: &mut CommandEncoder, target: &TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("helix-raymarch"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
                multiview_mask: None,
        });
        pass.set_pipeline(&self.raymarch_pipeline);
        pass.set_bind_group(0, &self.raymarch_bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

