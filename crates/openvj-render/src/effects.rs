//! ISF effects and generators: compiling them and recording their passes, and the audio textures they read.

use super::*;
use crate::visual::{FrameCx, Visual, VisualIo};
use openvj_core::Link;

impl Assets {
    /// The pipeline for an effect type, compiled on first use and again when its file changed.
    pub fn compiled(&mut self, gpu: &Gpu, ty: &EffectType) -> Option<Arc<CompiledEffect>> {
        if self.compiled.get(ty.id()).is_none_or(|(v, _)| *v != ty.version) {
            let result = isf::compile(&gpu.device, &gpu.shader, HDR, &ty.def).map(Arc::new);
            if let Err(e) = &result {
                eprintln!("effect {} failed to compile:\n{e}", ty.id());
            }
            self.compiled.insert(ty.id().to_owned(), (ty.version, result));
        }
        self.compiled[ty.id()].1.as_ref().ok().cloned()
    }

    /// An image an ISF file imports, loaded on first use. A file that can't be read is
    /// reported once, reads transparent, and is tried again next frame.
    pub fn imported_view(&mut self, gpu: &Gpu, path: &Path) -> wgpu::TextureView {
        if let Some(v) = self.imported.get(path) {
            return v.clone();
        }
        let view = match image::open(path) {
            Ok(img) => {
                let img = img.to_rgba8();
                let (w, h) = img.dimensions();
                let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("isf imported image"),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                gpu.queue.write_texture(
                    texture.as_image_copy(),
                    img.as_raw(),
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None },
                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                );
                texture.create_view(&Default::default())
            }
            Err(e) => {
                // Not cached: the file may still be downloading. Report it once.
                if self.missing_images.insert(path.to_owned()) {
                    eprintln!("openVJ: can't load the image {}: {e}", path.display());
                }
                return gpu.blank.view.clone();
            }
        };
        self.imported.insert(path.to_owned(), view.clone());
        view
    }
}

/// The pictures ISF `audio` and `audioFFT` inputs read: the waveform (0.5 is silence) and
/// the spectrum, [`SPECTRUM_BINS`] wide and one row high.
pub(crate) struct IsfAudio {
    wave: wgpu::Texture,
    pub wave_view: wgpu::TextureView,
    fft: wgpu::Texture,
    pub fft_view: wgpu::TextureView,
    /// This frame's spectrum levels, 0..1 from low to high, for visuals that keep a history.
    pub levels: Vec<f32>,
}

impl IsfAudio {
    pub fn new(device: &wgpu::Device) -> Self {
        let make = |label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: SPECTRUM_BINS, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let (wave, fft) = (make("isf audio waveform"), make("isf audio spectrum"));
        let (wave_view, fft_view) = (wave.create_view(&Default::default()), fft.create_view(&Default::default()));
        Self { wave, wave_view, fft, fft_view, levels: vec![0.0; SPECTRUM_BINS as usize] }
    }
}

/// One use of an ISF file, as an effect or a generator: its feedback buffers and frame count.
#[derive(Default)]
pub(crate) struct IsfVisual {
    state: FxState,
    /// Stands in when the file turns out to be a fosfora one: an instance made before the
    /// effect folders were read can't know yet.
    fosfora: Option<Box<crate::fosfora::FosforaVisual>>,
}

impl Visual for IsfVisual {
    /// Records the file's passes. The last one draws straight into `io.dst` when given, else
    /// into the file's own buffer or a leased picture.
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target> {
        let VisualIo { src, dst, time, inputs, pictures, .. } = *io;
        let fx = io.fx()?;
        let ty = fx.ty()?;
        if ty.def.fosfora.is_some() {
            return self.fosfora.get_or_insert_default().record(cx, io);
        }
        let compiled = cx.assets.compiled(cx.gpu, &ty)?;
        let imported: Vec<(String, wgpu::TextureView)> = ty
            .def
            .imported
            .iter()
            .map(|(name, rel)| {
                let view = match ty.path.as_deref().and_then(Path::parent) {
                    Some(dir) => cx.assets.imported_view(cx.gpu, &dir.join(rel)),
                    None => cx.gpu.blank.view.clone(),
                };
                (name.clone(), view)
            })
            .collect();
        // The pictures picked for the file's image inputs: an image file, or what a layer,
        // a group or the composition last drew. Anything missing reads transparent.
        let linked: Vec<(&str, wgpu::TextureView)> = ty
            .def
            .extra_images()
            .filter_map(|input| {
                let view = match fx.links.get(&input.name)? {
                    Link::File { path } => cx.assets.imported_view(cx.gpu, path),
                    Link::Router { input } => cx.routes.get(input)?.view.clone(),
                    Link::Pool { .. } => return None,
                };
                Some((input.name.as_str(), view))
            })
            .collect();
        let (w, h) = dst.map_or((src.width, src.height), |d| (d.width, d.height));
        let state = &mut self.state;
        if state.version != ty.version {
            // New instance or its file changed: start with fresh feedback buffers.
            *state = FxState { version: ty.version, ..Default::default() };
        }
        let delta = state.last_time.map_or(0.0, |t| (time - t).max(0.0));
        state.last_time = Some(time);

        let mut values = isf::Values::default();
        let norm = fx.values(inputs);
        for (input_index, input) in ty.def.inputs.iter().enumerate() {
            let v: Vec<f32> = ty
                .channels
                .iter()
                .zip(&norm)
                .filter(|(ch, _)| ch.input == input_index)
                .map(|(ch, v)| input.real(ch.component, *v))
                .collect();
            if !v.is_empty() {
                values.set(&input.name, &v);
            }
        }
        if let Some(progress) = io.progress {
            values.set(openvj_core::gl_transition::PROGRESS, &[progress.clamp(0.0, 1.0)]);
        }
        let bands = inputs.bands;
        let sig = &inputs.band_signals;
        let all = &inputs.overall;
        values.set("AUDIO_HITS", &sig.map(|s| s.hits));
        values.set("AUDIO_PRESENCE", &sig.map(|s| s.presence));
        values.set("AUDIO_TIME", &sig.map(|s| s.clock));
        values.set("AUDIO_ALL", &[all.level, all.hits, all.presence, all.clock]);
        values.set("BEAT_EVENTS", &beat_events(inputs.beat));
        // The finer analysis: narrow bands, kick and onset, spectral shape, key and the 12
        // pitch classes. Pitch classes count from C in twelfths.
        let d = &inputs.detail;
        let key =
            d.key.map_or([0.0; 4], |k| [k.tonic as f32 / 12.0, k.minor as u8 as f32, d.key_confidence, k.value()]);
        values.set("AUDIO_BANDS_LO", &d.bands[..4]);
        values.set("AUDIO_BANDS_HI", &[d.bands[4], d.bands[5], d.bands[6], all.level]);
        values.set("AUDIO_EVENTS", &[d.kick, d.onset, d.flux, d.note as f32 / 12.0]);
        values.set("AUDIO_SHAPE", &[d.brightness, d.noisiness, d.rolloff, d.bandwidth]);
        values.set("AUDIO_KEY", &key);
        values.set("AUDIO_CHROMA0", &d.chroma[..4]);
        values.set("AUDIO_CHROMA1", &d.chroma[4..8]);
        values.set("AUDIO_CHROMA2", &d.chroma[8..]);
        values.set("TIME", &[(time % 3600.0) as f32]);
        values.set("TIMEDELTA", &[delta as f32]);
        values.set("FRAMEINDEX", &[state.frame as f32]);
        values.set("BEAT", &[(inputs.beat % 1024.0) as f32]);
        values.set("AUDIO", &bands);
        values.set("audio_level", &[bands.iter().sum::<f32>() / 4.0]);
        values.set("audio_bass", &[bands[0]]);
        values.set("audio_mid", &[(bands[1] + bands[2]) * 0.5]);
        values.set("audio_treble", &[bands[3]]);
        values.set("audio_beat_phase", &[inputs.beat.rem_euclid(1.0) as f32]);
        state.frame = state.frame.wrapping_add(1);

        let last = ty.def.passes.len() - 1;
        let mut out = src.clone();
        // Passes without a buffer of their own share one leased picture.
        let mut leased: Option<Target> = None;
        for (i, pass) in ty.def.passes.iter().enumerate() {
            let size = |expr: &str, full: u32| {
                eval_size(expr, w as f32, h as f32).map_or(full, |v| v.round().clamp(1.0, 8192.0) as u32)
            };
            let (pw, ph) = (size(&pass.width, w), size(&pass.height, h));
            let target = match &pass.target {
                Some(name) => {
                    let device = &cx.gpu.device;
                    let buf = state.buffers.entry(name.clone()).or_insert_with(|| FxBuffer {
                        pair: [Target::new(device, name, pw, ph, HDR), Target::new(device, name, pw, ph, HDR)],
                        latest: 0,
                    });
                    if (buf.pair[0].width, buf.pair[0].height) != (pw, ph) {
                        *buf = FxBuffer {
                            pair: [Target::new(device, name, pw, ph, HDR), Target::new(device, name, pw, ph, HDR)],
                            latest: 0,
                        };
                    }
                    buf.pair[1 - buf.latest].clone()
                }
                None => match dst {
                    Some(d) if i == last => d.clone(),
                    _ => leased.get_or_insert_with(|| cx.pool.lease(&cx.gpu.device, w, h, HDR)).clone(),
                },
            };
            values.set("PASSINDEX", &[i as f32]);
            values.set("RENDERSIZE", &[target.width as f32, target.height as f32]);
            let blocks = compiled
                .blocks
                .iter()
                .map(|b| {
                    let mut bytes = vec![0u8; b.size as usize];
                    values.pack(b, &mut bytes);
                    (b.binding, bytes)
                })
                .collect();
            let textures = compiled
                .textures
                .iter()
                .filter_map(|(binding, name)| {
                    let view = if name == "inputImage" {
                        src.view.clone()
                    } else if name == isf::SPECTRUM {
                        cx.spectrum.clone()
                    } else if name == isf::SHADERTOY_AUDIO {
                        cx.shadertoy_audio.clone()
                    } else if name == isf::BLANK {
                        cx.gpu.blank.view.clone()
                    } else if let Some(fft) = ty.def.inputs.iter().find_map(|i| match i.ty {
                        openvj_core::isf::InputType::Audio { fft } if i.name == *name => Some(fft),
                        _ => None,
                    }) {
                        if fft { cx.isf_audio.fft_view.clone() } else { cx.isf_audio.wave_view.clone() }
                    } else if let Some((_, t)) = pictures.iter().find(|(n, _)| n == name) {
                        t.view.clone()
                    } else if let Some((_, v)) = imported.iter().find(|(n, _)| n == name) {
                        v.clone()
                    } else if let Some(buf) = state.buffers.get(name) {
                        buf.pair[buf.latest].view.clone()
                    } else if ty.def.extra_images().any(|i| &i.name == name) {
                        // An image input nobody handed a picture for: the one the VJ picked.
                        linked
                            .iter()
                            .find(|(n, _)| n == name)
                            .map_or_else(|| cx.gpu.blank.view.clone(), |(_, v)| v.clone())
                    } else {
                        return None;
                    };
                    Some((*binding, view))
                })
                .collect();
            cx.passes.push(Pass {
                draw: Draw::Isf { fx: compiled.clone(), blocks, textures },
                target: target.view.clone(),
                format: target.format,
                clear: TRANSPARENT,
                uniforms: Uniforms::default(),
                a: None,
                b: None,
                vertices: 3,
                instances: 1,
            });
            if let Some(name) = &pass.target {
                let buf = state.buffers.get_mut(name).expect("created above");
                buf.latest = 1 - buf.latest;
            }
            if i == last {
                out = target;
            }
        }
        if let Some(t) = leased.filter(|t| t.id != out.id) {
            cx.pool.release(&t);
        }
        Some(out)
    }
}

impl Engine {
    /// Why an effect type can't run (its GLSL didn't compile), once it has been tried.
    pub fn effect_error(&self, kind: &str) -> Option<&str> {
        if let Some(e) = self.assets.fosfora.as_ref().and_then(|f| f.error(kind)) {
            return Some(e);
        }
        self.assets.compiled.get(kind)?.1.as_ref().err().map(String::as_str)
    }

    /// Uploads this frame's audio spectrum for ISF files: [`SPECTRUM_BINS`] texels laid out
    /// like Synesthesia's `syn_Spectrum` (r raw, g with release, b smooth, a waveform around
    /// 0.5), each 0..1. `None` (no audio input) leaves silence.
    pub fn set_spectrum(&mut self, bins: Option<&[[f32; 4]]>) {
        if bins.is_none() && self.spectrum_silent {
            return;
        }
        self.isf_audio.levels.fill(0.0);
        for (l, b) in self.isf_audio.levels.iter_mut().zip(bins.unwrap_or_default()) {
            *l = b[0].clamp(0.0, 1.0);
        }
        let mut texels = vec![[0u8, 0, 0, 128]; SPECTRUM_BINS as usize];
        for (t, b) in texels.iter_mut().zip(bins.unwrap_or_default()) {
            *t = b.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        self.gpu.queue.write_texture(
            self.spectrum.as_image_copy(),
            texels.as_flattened(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SPECTRUM_BINS * 4), rows_per_image: None },
            wgpu::Extent3d { width: SPECTRUM_BINS, height: 1, depth_or_array_layers: 1 },
        );
        // ISF `audioFFT` and `audio` inputs: the spectrum (with release, like an analyser)
        // and the waveform, grey so every channel reads the value.
        for (texture, channel) in [(&self.isf_audio.fft, 1), (&self.isf_audio.wave, 3)] {
            let grey: Vec<[u8; 4]> = texels.iter().map(|t| [t[channel], t[channel], t[channel], 255]).collect();
            self.gpu.queue.write_texture(
                texture.as_image_copy(),
                grey.as_flattened(),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SPECTRUM_BINS * 4), rows_per_image: None },
                wgpu::Extent3d { width: SPECTRUM_BINS, height: 1, depth_or_array_layers: 1 },
            );
        }
        let (sw, sh) = isf::SHADERTOY_AUDIO_SIZE;
        let st = shadertoy_audio_texels(bins.unwrap_or_default());
        self.gpu.queue.write_texture(
            self.shadertoy_audio.as_image_copy(),
            st.as_flattened(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(sw * 4), rows_per_image: None },
            wgpu::Extent3d { width: sw, height: sh, depth_or_array_layers: 1 },
        );
        self.spectrum_silent = bins.is_none();
    }
}

/// Synesthesia's beat values at a beat position: on beat (1 on the beat, falling fast),
/// toggle on beat (flips each beat, eased), random on beat (new 0..1 each beat), unused.
pub(crate) fn beat_events(beat: f64) -> [f32; 4] {
    let n = beat.floor();
    let phase = (beat - n) as f32;
    let on = (1.0 - phase).powi(8);
    let ease = (phase / 0.15).clamp(0.0, 1.0);
    let ease = ease * ease * (3.0 - 2.0 * ease);
    let toggle = if (n as i64).rem_euclid(2) == 1 { ease } else { 1.0 - ease };
    // A small integer hash, so every machine gets the same "random" sequence for a beat.
    let mut h = (n as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    let random = (h >> 40) as f32 / (1u64 << 24) as f32;
    [on, toggle, random, 0.0]
}

/// Lowest and highest frequency of the spectrum bins (openvj-audio's `SPECTRUM_LO_HZ` and
/// `SPECTRUM_HI_HZ`).
pub(crate) const SPECTRUM_LO_HZ: f32 = 20.0;

pub(crate) const SPECTRUM_HI_HZ: f32 = 16_000.0;

/// Shadertoy's sound texture covers 0 Hz to about 11 kHz in 512 linear bins (half of a
/// 2048-point FFT at 44.1 kHz).
pub(crate) const SHADERTOY_TOP_HZ: f32 = 11_025.0;

/// Builds Shadertoy's sound texture from openVJ's spectrum bins: row 0 the spectrum,
/// resampled from log-spaced to linear bins, row 1 the waveform (0.5 is silence). Every
/// channel holds the value, so `.r`, `.x` and `.g` all read it.
pub(crate) fn shadertoy_audio_texels(bins: &[[f32; 4]]) -> Vec<[u8; 4]> {
    let (w, _) = isf::SHADERTOY_AUDIO_SIZE;
    let w = w as usize;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let grey = |v: u8| [v, v, v, 255];
    let mut out = vec![grey(0); w];
    out.extend(std::iter::repeat_n(grey(128), w));
    let n = bins.len();
    if n == 0 {
        return out;
    }
    let ratio = (SPECTRUM_HI_HZ / SPECTRUM_LO_HZ).ln();
    for x in 0..w {
        let hz = (x as f32 + 0.5) / w as f32 * SHADERTOY_TOP_HZ;
        let pos = (hz.max(SPECTRUM_LO_HZ) / SPECTRUM_LO_HZ).ln() / ratio * n as f32 - 0.5;
        let i = pos.floor().clamp(0.0, (n - 1) as f32) as usize;
        let j = (i + 1).min(n - 1);
        let t = (pos - i as f32).clamp(0.0, 1.0);
        // Green: the level with a release, like Shadertoy's smoothed analyser.
        out[x] = grey(byte(bins[i][1] * (1.0 - t) + bins[j][1] * t));
        let wpos = (x as f32 + 0.5) / w as f32 * n as f32 - 0.5;
        let a = wpos.floor().clamp(0.0, (n - 1) as f32) as usize;
        let b = (a + 1).min(n - 1);
        let t = (wpos - a as f32).clamp(0.0, 1.0);
        out[w + x] = grey(byte(bins[a][3] * (1.0 - t) + bins[b][3] * t));
    }
    out
}
