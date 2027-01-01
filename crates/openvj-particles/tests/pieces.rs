//! Every particle piece of the bundled Fosfora pack builds, steps and draws on the GPU.
//! Set `OPENVJ_PARTICLE_SHOTS` to a folder to save a picture of each (particles only, over
//! black: the pieces' backgrounds and finish are the host's job).

use std::path::{Path, PathBuf};

use openvj_particles::audio::features::AudioFeatures;
use openvj_particles::build::{self, HDR};
use openvj_particles::types::ParticleDef;

fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let limits = adapter.limits();
    pollster::block_on(
        adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() }),
    )
    .ok()
}

fn pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/fosfora")
}

/// A file's settings at their defaults, packed the way the host packs them.
fn params(pfx: &serde_json::Value) -> [f32; 16] {
    let mut out = [0.0; 16];
    let mut at = 0;
    for input in pfx["inputs"].as_array().into_iter().flatten() {
        let d = &input["default"];
        let values: Vec<f32> = match input["type"].as_str() {
            Some("Float") => vec![d.as_f64().unwrap_or(0.0) as f32],
            Some("Bool") => vec![f32::from(d.as_bool().unwrap_or(false))],
            _ => d.as_array().into_iter().flatten().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect(),
        };
        for v in values {
            if at < 16 {
                out[at] = v;
                at += 1;
            }
        }
    }
    out
}

fn half_to_f32(h: u16) -> f32 {
    let (sign, exp, frac) = (h >> 15, (h >> 10) & 0x1f, f32::from(h & 0x3ff));
    let v = match exp {
        0 => frac * 2f32.powi(-24),
        31 => {
            if frac == 0.0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => (1.0 + frac / 1024.0) * 2f32.powi(i32::from(exp) - 15),
    };
    if sign == 1 { -v } else { v }
}

fn read(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture, w: u32, h: u32) -> Vec<f32> {
    let row = (w * 8).next_multiple_of(256);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buf.slice(..).get_mapped_range().unwrap();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let line = &data[(y * row) as usize..(y * row + w * 8) as usize];
        out.extend(line.as_chunks::<2>().0.iter().map(|b| half_to_f32(u16::from_le_bytes(*b))));
    }
    out
}

#[test]
fn particle_pieces_draw() {
    let Some((device, queue)) = gpu() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let shots = std::env::var_os("OPENVJ_PARTICLE_SHOTS").map(PathBuf::from);
    let only = std::env::var("OPENVJ_PARTICLE_ONLY").ok();
    let (w, h) = if shots.is_some() { (480, 270) } else { (128, 72) };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("target"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());

    let mut files: Vec<_> = std::fs::read_dir(pack()).unwrap().flatten().map(|e| e.path()).collect();
    files.sort();
    let (mut drawn, mut failed) = (0, Vec::new());
    for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "pfx")) {
        let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
        if only.as_ref().is_some_and(|o| !stem.contains(o.as_str())) {
            continue;
        }
        let pfx: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        if pfx["particles"].is_null() {
            continue;
        }
        let def: ParticleDef = serde_json::from_value(pfx["particles"].clone()).unwrap();
        let def = build::scaled(&def, 1.0, 20_000, &device);
        let sim = (!def.compute_shader.is_empty())
            .then(|| std::fs::read_to_string(pack().join("shaders").join(&def.compute_shader)).unwrap());
        let field =
            build::field_shader(&def).map(|name| std::fs::read_to_string(pack().join("shaders").join(name)).unwrap());
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut ps = match build::build(&device, &queue, &def, sim.as_deref(), field.as_deref(), &pack()) {
            Ok(ps) => ps,
            Err(e) => {
                failed.push(format!("{stem}: {e}"));
                continue;
            }
        };
        ps.resize_compute_raster(&device, w, h);
        ps.resize_wboit(&device, w, h);
        let values = params(&pfx);
        let frames = 45;
        for frame in 0..frames {
            let dt = 1.0 / 30.0;
            let beat = frame % 8 == 0;
            let audio = AudioFeatures {
                sub_bass: 0.7,
                bass: 0.8,
                low_mid: 0.5,
                mid: 0.5,
                upper_mid: 0.4,
                presence: 0.3,
                brilliance: 0.3,
                rms: 0.6,
                kick: if beat { 1.0 } else { 0.2 },
                onset: if beat { 1.0 } else { 0.0 },
                beat: if beat { 1.0 } else { 0.0 },
                beat_phase: (frame % 8) as f32 / 8.0,
                centroid: 0.4,
                flux: 0.3,
                chroma: [0.9, 0.1, 0.2, 0.1, 0.6, 0.1, 0.1, 0.7, 0.1, 0.2, 0.1, 0.1],
                ..Default::default()
            };
            ps.prepare(dt, frame as f32 * dt, [w as f32, h as f32], &values, &audio);
            let mut enc = device.create_command_encoder(&Default::default());
            ps.dispatch(&mut enc, &queue);
            drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            }));
            ps.render(&mut enc, &queue, &view);
            queue.submit([enc.finish()]);
            ps.flip();
            ps.request_counter_readback();
            device.poll(wgpu::PollType::Poll).unwrap();
        }
        if let Some(err) = pollster::block_on(scope.pop()) {
            failed.push(format!("{stem}: {err}"));
            continue;
        }
        let px = read(&device, &queue, &target, w, h);
        let lit = px.as_chunks::<4>().0.iter().filter(|p| p[0] + p[1] + p[2] > 0.02).count();
        let bad = px.iter().filter(|v| !v.is_finite()).count();
        println!("{stem}: {} particles, {} alive, {lit} lit pixels", ps.max_particles, ps.alive_count);
        if bad > 0 {
            failed.push(format!("{stem}: {bad} values are not finite"));
        } else if lit == 0 && ps.alive_count == 0 && stem != "etch" {
            // A few hundred faint particles this early can fall under the threshold on one
            // GPU and not another (Vessel), so living particles count as drawing too.
            // Etch keeps a particle alive only while its stylus passes, and the dark strokes
            // build up in its background pass, which openvj-render's pack test draws.
            failed.push(format!("{stem}: draws nothing"));
        }
        drawn += 1;
        if let Some(dir) = &shots {
            std::fs::create_dir_all(dir).unwrap();
            let bytes: Vec<u8> = px
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| {
                    let tone = |v: f32| ((v / (1.0 + v)).max(0.0).powf(1.0 / 2.2) * 255.0) as u8;
                    [tone(p[0]), tone(p[1]), tone(p[2]), 255]
                })
                .collect();
            image::save_buffer(dir.join(format!("{stem}.png")), &bytes, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
    if only.is_none() {
        assert_eq!(drawn, 32, "the bundled particle pieces");
    }
}
