//! Building a [`ParticleSystem`] from a `.pfx` file's particle section, and its per-frame
//! preparation: what fosfora's `gpu/particle/build.rs` and `gpu/frame_prep.rs` do, for a
//! host that hands the shaders and values in.

use std::path::Path;

use crate::audio::features::AudioFeatures;
use crate::system::ParticleSystem;
use crate::types::{ImageSampleDef, ParticleDef};

/// The picture format particles are drawn into.
pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// fosfora's shared shader libraries, in the order it prepends them, then its particle library.
const LIBS: [&str; 7] = [
    include_str!("../../../shaders/fosfora/shaders/lib/noise.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/palette.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/sdf.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/tonemap.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/chronoflow.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/overlay_lib.wgsl"),
    include_str!("../../../shaders/fosfora/shaders/lib/particle_lib.wgsl"),
];
const IMAGE_SCATTER: &str = include_str!("../../../shaders/fosfora/shaders/builtin/image_scatter.wgsl");
const PARTICLE_SIM: &str = include_str!("../../../shaders/fosfora/shaders/builtin/particle_sim.wgsl");

/// A simulation shader as it is compiled: the libraries, then the shader.
pub fn compute_source(sim: &str) -> String {
    let mut src = LIBS.join("\n");
    src.push('\n');
    src.push_str(sim);
    src
}

/// What a particle section asks for that this host doesn't have, if anything.
pub fn unsupported(def: &ParticleDef) -> Option<&'static str> {
    if def.splat.is_some() {
        Some("a Gaussian-splat scene")
    } else if !def.emitter.model.is_empty() {
        Some("a 3D model")
    } else if !def.emitter.video.is_empty() {
        Some("a video or camera as its particle source")
    } else {
        None
    }
}

/// Largest particle count whose biggest per-particle storage binding fits in `max_binding`
/// bytes: the compute rasteriser's sorted list (9 × 4 bytes), or for a morph piece the aux
/// buffer, which holds a 16-byte home per morph target.
fn max_particles_for_binding(max_binding: u64, morph: bool) -> u32 {
    let sorted = 9 * 4;
    let targets = if morph { u64::from(crate::morph::MORPH_MAX_TARGETS) } else { 1 };
    let aux = std::mem::size_of::<crate::types::ParticleAux>() as u64 * targets;
    (max_binding / sorted.max(aux)).min(u64::from(u32::MAX)) as u32
}

/// The particle count a section gets at a quality: its own count times `multiplier`, held
/// under the file's `max_scaled_count`, `cap` (0 for none) and what the device can bind.
/// Returns the section with the count and emit rate scaled.
pub fn scaled(def: &ParticleDef, multiplier: f32, cap: u32, device: &wgpu::Device) -> ParticleDef {
    let mut def = def.clone();
    // Lattice and Helix keep a single stand-in particle.
    if def.max_count <= 1 {
        return def;
    }
    let limit = |def: &mut ParticleDef, max: u32| {
        if max > 0 && def.max_count > max {
            def.emit_rate *= max as f32 / def.max_count as f32;
            def.max_count = max;
        }
    };
    def.max_count = ((def.max_count as f32 * multiplier).round() as u32).max(1);
    def.emit_rate *= multiplier;
    let file_cap = def.max_scaled_count;
    limit(&mut def, file_cap);
    limit(&mut def, cap);
    let binding = device.limits().max_storage_buffer_binding_size as u64;
    let morph = def.morph;
    limit(&mut def, max_particles_for_binding(binding, morph));
    def
}

/// The shader a section's reaction-diffusion or trail field names, if it has one.
pub fn field_shader(def: &ParticleDef) -> Option<&str> {
    let rd = def.reaction_diffusion.as_ref().map(|rd| rd.compute_shader.as_str());
    let trail = def.trail_field.as_ref().map(|tf| tf.compute_shader.as_str());
    rd.or(trail).filter(|name| !name.is_empty())
}

/// Builds the system a particle section describes. `sim` is the text of the simulation
/// shader the section names (none: fosfora's built-in one), `field` the text of its
/// reaction-diffusion or trail-field shader (none: fosfora's own), `assets` the folder
/// holding `images/`.
pub fn build(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    def: &ParticleDef,
    sim: Option<&str>,
    field: Option<&str>,
    assets: &Path,
) -> Result<ParticleSystem, String> {
    if let Some(what) = unsupported(def) {
        return Err(format!("needs {what}, which openVJ doesn't have yet"));
    }
    let limits = device.limits();
    if limits.max_bind_groups < 5 || limits.max_storage_buffers_per_shader_stage < 16 {
        return Err("this GPU can't run particle simulations".to_string());
    }
    // The system takes a field shader's text where the file has its name.
    let mut def = def.clone();
    let field = field.unwrap_or_default().to_string();
    if let Some(rd) = &mut def.reaction_diffusion {
        rd.compute_shader = field.clone();
    }
    if let Some(tf) = &mut def.trail_field {
        tf.compute_shader = field;
    }
    let def = &def;
    let image_emitter = def.emitter.shape == "image";
    let source = compute_source(match sim {
        Some(sim) => sim,
        None if image_emitter => IMAGE_SCATTER,
        None => PARTICLE_SIM,
    });
    let mut ps = ParticleSystem::new(device, queue, HDR, def, &source, def.interaction);

    if image_emitter && !def.emitter.image.is_empty() {
        let sample =
            def.image_sample.clone().unwrap_or(ImageSampleDef { mode: "grid".to_string(), threshold: 0.1, scale: 1.0 });
        ps.sample_def = sample.clone();
        let path = assets.join("images").join(&def.emitter.image);
        let aux = crate::image_source::sample_image(&path, &sample, def.max_count)
            .map_err(|e| format!("{}: {e}", def.emitter.image))?;
        ps.upload_aux_data(device, queue, &aux);
        ps.current_aux = aux;
    }

    if let Some(sprite) = &def.sprite {
        let path = assets.join("images").join(&sprite.texture);
        let atlas = crate::sprite::SpriteAtlas::load_with_def(
            device,
            queue,
            &path,
            sprite.cols,
            sprite.rows,
            sprite.animated,
            sprite.frames,
        )
        .map_err(|e| format!("{}: {e}", sprite.texture))?;
        ps.set_sprite(device, atlas);
    }

    if def.trail_length >= 2 {
        ps.setup_trails(device, HDR, def.trail_length, def.trail_width);
    }

    if def.morph
        && let Some(targets) = &def.morph_targets
    {
        for (slot, target) in targets.iter().take(crate::morph::MORPH_MAX_TARGETS as usize).enumerate() {
            match crate::morph::load_morph_target(target, def.max_count, def.initial_size, assets) {
                Ok(data) => {
                    if let Some(morph) = &mut ps.morph_state {
                        morph.load_target(slot as u32, data);
                    }
                }
                Err(e) => log::warn!("morph target {}: {e}", target.source),
            }
        }
        ps.upload_morph_targets(device, queue);
    }
    Ok(ps)
}

impl ParticleSystem {
    /// The CPU side of a frame, before [`ParticleSystem::dispatch`]: clocks, the effect's 16
    /// packed settings, audio, and the per-piece state that follows them.
    pub fn prepare(&mut self, dt: f32, time: f32, resolution: [f32; 2], params: &[f32; 16], audio: &AudioFeatures) {
        self.poll_counter_readback();
        self.update_uniforms(dt, time, resolution, audio.beat);
        self.uniforms.effect_params.copy_from_slice(&params[..8]);
        self.uniforms.effect_params_hi.copy_from_slice(&params[8..]);
        // After the settings: the gain follows the slider the background pass decays by.
        self.update_composite_gain(dt);
        self.uniforms.obstacle_enabled = 0.0;
        self.update_audio(audio);

        // Helix has no simulation shader: its twelve settings are applied here.
        if self.helix_enabled {
            let mut ui = [0.0; crate::helix::HELIX_PARAM_NAMES.len()];
            ui.copy_from_slice(&params[..crate::helix::HELIX_PARAM_NAMES.len()]);
            self.helix_params.apply_ui_params(&ui);
        }
        if let Some(sym) = &mut self.symbiosis_state {
            // Setting 0 is the number of species (2 to 8), setting 6 the preset.
            sym.set_num_species((params[0] * 6.0 + 2.0).round() as u32);
            let presets = crate::symbiosis::SymbiosisPreset::count() as f32;
            sym.set_preset((params[6] * (presets - 0.01)) as usize);
            sym.update(dt, audio);
            self.uniforms.force_matrix = sym.active_matrix();
        }
        if let Some(morph) = &mut self.morph_state {
            morph.update(dt, audio.beat, audio.dominant_chroma);
        }
    }
}
