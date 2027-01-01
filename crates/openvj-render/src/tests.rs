use super::effects::*;
use super::*;
use openvj_core::{BlendMode, GeneratorKind, ModSource, Modulation};

fn inputs(now: f64) -> ModInputs {
    ModInputs { beat: openvj_core::beats(now, 120.0), ..Default::default() }
}

fn engine(w: u32, h: u32) -> Option<Engine> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
        required_limits: crate::device_limits(&adapter.limits()),
        ..Default::default()
    }))
    .ok()?;
    Some(Engine::new(device, queue, w, h))
}

fn mean(px: &[u8]) -> [f32; 3] {
    let n = (px.len() / 4) as f32;
    let mut s = [0f32; 3];
    for p in px.chunks(4) {
        for i in 0..3 {
            s[i] += p[i] as f32;
        }
    }
    s.map(|v| v / n)
}

#[test]
fn cover_scale_crops_the_long_side() {
    assert_eq!(cover_scale(200, 100, 100, 100), [0.5, 1.0]);
    assert_eq!(cover_scale(100, 200, 100, 100), [1.0, 0.5]);
}

/// Mean colour of the pixels of `px` (w wide) in columns `x0..x1`.
fn mean_cols(px: &[u8], w: usize, x0: usize, x1: usize) -> [f32; 3] {
    let cols: Vec<u8> = px.chunks(w * 4).flat_map(|row| row[x0 * 4..x1 * 4].to_vec()).collect();
    mean(&cols)
}

#[test]
fn maps_slices_through_warps_and_masks() {
    use openvj_core::{Contour, Mask, ScreenLayer, rect_quad};
    let Some(mut e) = engine(64, 36) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(64, 36, 1, 1);
    // Red on the left half of the composition, blue on the right.
    let img = comp.set_clip(0, 0, ClipSource::Image { path: "rb.png".into() }).unwrap();
    let mut px = Vec::new();
    for _ in 0..36 {
        for x in 0..64 {
            px.extend_from_slice(if x < 32 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
        }
    }
    e.set_media_frame(img, 64, 36, &px);
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), None);

    // Passthrough: the screen is the composition.
    let mut setup = OutputSetup::passthrough(64, 36);
    e.map_output(&setup, false);
    let out = e.read_target(e.screen(0).unwrap());
    assert!(mean_cols(&out, 64, 0, 28)[0] > 250.0 && mean_cols(&out, 64, 36, 64)[2] > 250.0);

    // Input: the right half only, stretched over the screen.
    let ScreenLayer::Slice(slice) = &mut setup.screens[0].layers[0] else { unreachable!() };
    slice.input = rect_quad(32.0, 0.0, 64.0, 36.0);
    e.map_output(&setup, false);
    let m = mean(&e.read_target(e.screen(0).unwrap()));
    assert!(m[2] > 250.0 && m[0] < 8.0, "right half only: {m:?}");

    // Corner pin onto the left half of the screen: the right half goes black.
    let ScreenLayer::Slice(slice) = &mut setup.screens[0].layers[0] else { unreachable!() };
    slice.warp.dst = rect_quad(0.0, 0.0, 32.0, 36.0);
    e.map_output(&setup, false);
    let out = e.read_target(e.screen(0).unwrap());
    assert!(mean_cols(&out, 64, 0, 30)[2] > 250.0, "pinned half: {:?}", mean_cols(&out, 64, 0, 30));
    assert_eq!(mean_cols(&out, 64, 34, 64), [0.0; 3]);

    // An inverted mask over the top half shows only that.
    setup.screens[0].layers.push(ScreenLayer::Mask(Mask {
        id: 9,
        name: "top".into(),
        enabled: true,
        invert: true,
        contours: vec![Contour::polygon(rect_quad(0.0, 0.0, 64.0, 18.0).to_vec())],
    }));
    e.map_output(&setup, false);
    let out = e.read_target(e.screen(0).unwrap());
    let (top, bottom) = out.split_at(64 * 4 * 18);
    assert!(mean_cols(top, 64, 0, 30)[2] > 250.0);
    assert_eq!(mean(bottom), [0.0; 3]);

    // The test card replaces the composition.
    e.map_output(&setup, true);
    let out = e.read_target(e.screen(0).unwrap());
    let (top, _) = out.split_at(64 * 4 * 18);
    let m = mean_cols(top, 64, 0, 30);
    assert!(m[0] > 1.0 && m[1] > 1.0, "test card: {m:?}");
}

#[test]
fn soft_edges_add_up_where_projectors_overlap() {
    use openvj_core::{ScreenLayer, rect_quad};
    let Some(mut e) = engine(64, 36) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(64, 36, 1, 1);
    let img = comp.set_clip(0, 0, ClipSource::Image { path: "white.png".into() }).unwrap();
    e.set_media_frame(img, 64, 36, &[255u8; 64 * 36 * 4]);
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), None);

    // Two 32 px screens, each taking 40 px of the composition: a 16 px overlap.
    let mut setup = OutputSetup::passthrough(64, 36);
    setup.soft_edge_gamma = 0.0; // Linear light, so the two ramps should sum to white.
    let mut right = setup.screens[0].clone();
    for (screen, x0) in [(&mut setup.screens[0], 0.0), (&mut right, 24.0)] {
        screen.device.width = 32;
        let ScreenLayer::Slice(slice) = &mut screen.layers[0] else { unreachable!() };
        slice.input = rect_quad(x0, 0.0, x0 + 40.0, 36.0);
        slice.warp = openvj_core::Warp::identity(rect_quad(0.0, 0.0, 32.0, 36.0), 4, 4);
        slice.soft_edge = true;
    }
    setup.screens.push(right);
    e.map_output(&setup, false);
    let (l, r) = (e.read_target(e.screen(0).unwrap()), e.read_target(e.screen(1).unwrap()));
    // Screen pixel x shows composition x0 + (x + 0.5) * 40/32; each side follows the ramp the
    // core defines (whose two sides add up to one).
    let at = |px: &[u8], x: usize| px[(18 * 32 + x) * 4] as f32;
    assert!(at(&l, 2) > 250.0 && at(&r, 29) > 250.0, "outside the overlap: full");
    let ramp = |t: f32| 255.0 * openvj_core::soft_edge_ramp(t, 2.0, 0.5);
    for x in 20..32 {
        let c = (x as f32 + 0.5) * 1.25;
        let want_l = if c > 24.0 { ramp((40.0 - c) / 16.0) } else { 255.0 };
        assert!((at(&l, x) - want_l).abs() < 6.0, "left x {x}: {} vs {want_l}", at(&l, x));
        let c = 24.0 + (31 - x) as f32 * 1.25 + 0.625;
        let want_r = if c < 40.0 { ramp((c - 24.0) / 16.0) } else { 255.0 };
        assert!((at(&r, 31 - x) - want_r).abs() < 6.0, "right x {}: {} vs {want_r}", 31 - x, at(&r, 31 - x));
    }
    assert!(at(&l, 31) < 40.0, "fades out at its edge: {}", at(&l, 31));
}

#[test]
fn renders_layers_and_blends() {
    let Some(mut e) = engine(64, 36) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(64, 36, 2, 1);
    // Empty composition renders black.
    e.render(&comp, 0.0, &inputs(0.0), None);
    assert_eq!(mean(&e.read_target(e.output())), [0.0; 3]);

    // A solid red image on layer 0.
    let red = comp.set_clip(0, 0, ClipSource::Image { path: "red.png".into() }).unwrap();
    e.set_media_frame(red, 2, 2, &[255, 0, 0, 255].repeat(4));
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 250.0 && m[1] < 1.0, "red: {m:?}");

    // Solid blue on layer 1, added on top at half opacity.
    let blue = comp.set_clip(1, 0, ClipSource::Image { path: "blue.png".into() }).unwrap();
    e.set_media_frame(blue, 2, 2, &[0, 0, 255, 255].repeat(4));
    comp.layers[1].blend = BlendMode::Add;
    comp.layers[1].opacity = 0.5;
    comp.trigger(1, 0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 250.0 && (m[2] - 127.5).abs() < 2.0, "red + half blue: {m:?}");

    // Master fader, and the preview shows a clip on its own.
    comp.master = 0.0;
    e.render(&comp, 0.1, &inputs(0.1), Some(blue));
    assert_eq!(mean(&e.read_target(e.output())), [0.0; 3]);
    let p = mean(&e.read_target(e.preview()));
    assert!(p[2] > 250.0 && p[0] < 1.0, "preview shows blue: {p:?}");
}

/// A BC1 block of one RGB565 colour.
fn bc1(c: u16) -> [u8; 8] {
    let [a, b] = c.to_le_bytes();
    [a, b, a, b, 0, 0, 0, 0]
}

/// An RGTC (BC4) block of one value.
fn rgtc(v: u8) -> [u8; 8] {
    [v, v, 0, 0, 0, 0, 0, 0]
}

fn render_clip(e: &mut Engine, frame: &BcFrame) -> Vec<u8> {
    let mut comp = Composition::new(e.size().0, e.size().1, 1, 1);
    let id = comp.set_clip(0, 0, ClipSource::Video { path: "clip.mov".into() }).unwrap();
    e.set_media_bc(id, frame);
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), None);
    e.read_target(e.output())
}

#[test]
fn samples_block_compressed_frames() {
    let Some(mut e) = engine(24, 16) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    if !e.supports_bc() {
        eprintln!("skipping: GPU without BC textures");
        return;
    }
    let max = |px: &[u8], c: usize| px.chunks(4).map(|p| p[c]).max().unwrap();
    let min = |px: &[u8], c: usize| px.chunks(4).map(|p| p[c]).min().unwrap();

    // BC1: a 12×8 picture coded as 16×8. The padding column is green and must not show.
    let red = bc1(0xF800);
    let green = bc1(0x07E0);
    let data: Vec<u8> = [red, red, red, green, red, red, red, green].concat();
    let frame = BcFrame {
        layout: BcLayout::Bc1Opaque,
        width: 12,
        height: 8,
        coded_width: 16,
        coded_height: 8,
        data: &data,
        chroma: &[],
        chroma_height: 0,
    };
    let px = render_clip(&mut e, &frame);
    assert!(min(&px, 0) > 250 && max(&px, 1) < 3, "BC1 red without padding: {:?}", mean(&px));

    // BC3 with premultiplied alpha: half-transparent white (128, a = 128) is straight white.
    let mut block = vec![128, 128, 0, 0, 0, 0, 0, 0];
    block.extend(bc1(0x8410)); // RGB565 grey ≈ 132
    let data = block.repeat(8);
    let frame = BcFrame { layout: BcLayout::Bc3Premultiplied, data: &data, ..frame };
    // The composition is opaque black underneath, so straight white at alpha ½ shows as grey.
    let m = mean(&render_clip(&mut e, &frame));
    assert!((m[0] - 128.0).abs() < 6.0, "BC3 premultiplied: {m:?}");

    // YCoCg: RGB (200, 100, 50) is Y 112.5, Co +75, Cg −12.5.
    let y = rgtc(113).repeat(8);
    let mut cocg = rgtc(203).to_vec();
    cocg.extend(rgtc(116));
    let cocg = cocg.repeat(2); // 8×4 chroma for a 16×8 frame
    let frame = BcFrame { layout: BcLayout::YCoCg, data: &y, chroma: &cocg, chroma_height: 4, ..frame };
    let m = mean(&render_clip(&mut e, &frame));
    for (got, want) in m.iter().zip([200.0, 100.0, 50.0]) {
        assert!((got - want).abs() < 4.0, "YCoCg: {m:?}");
    }

    // YCoCg + alpha: luma and alpha share a BC5 texture; alpha 0 leaves the black underneath.
    let ya: Vec<u8> = [rgtc(113), rgtc(0)].concat().repeat(8);
    let frame = BcFrame { layout: BcLayout::YCoCgAlpha, data: &ya, ..frame };
    let m = mean(&render_clip(&mut e, &frame));
    assert!(m.iter().all(|v| *v < 2.0), "YCoCg alpha 0: {m:?}");

    // BC3 with straight alpha (HAP Alpha): grey 132 at alpha ½ over black is ≈ 66.
    let frame = BcFrame { layout: BcLayout::Bc3, data: &data, chroma: &[], chroma_height: 0, ..frame };
    let m = mean(&render_clip(&mut e, &frame));
    assert!((m[0] - 66.0).abs() < 4.0, "BC3 straight: {m:?}");

    // Scaled YCoCg (HAP Q): Co/Cg in the 565 colour, the scale in blue, luma in alpha.
    let (r5, g6, b5, luma) = (22u16, 31u16, 1u16, 113u8);
    let mut block = vec![luma, luma, 0, 0, 0, 0, 0, 0];
    block.extend(bc1(r5 << 11 | g6 << 5 | b5));
    let ycocg = block.repeat(8);
    let scale = b5 as f32 / 31.0 * 255.0 / 8.0 + 1.0;
    let co = (r5 as f32 / 31.0 * 255.0 - 128.0) / scale;
    let cg = (g6 as f32 / 63.0 * 255.0 - 128.0) / scale;
    let y = luma as f32;
    let want = [y + co - cg, y + cg, y - co - cg];
    let frame = BcFrame { layout: BcLayout::ScaledYCoCg, data: &ycocg, ..frame };
    let m = mean(&render_clip(&mut e, &frame));
    for (got, want) in m.iter().zip(want) {
        assert!((got - want).abs() < 3.0, "scaled YCoCg: {m:?}, want {want:?}");
    }

    // Scaled YCoCg + full-size BC4 alpha (HAP Q Alpha): alpha ½ halves the colour over black.
    let alpha = rgtc(128).repeat(8);
    let frame = BcFrame { layout: BcLayout::ScaledYCoCgAlpha, chroma: &alpha, chroma_height: 8, ..frame };
    let m = mean(&render_clip(&mut e, &frame));
    for (got, want) in m.iter().zip(want) {
        assert!((got - want * 128.0 / 255.0).abs() < 3.0, "scaled YCoCg alpha: {m:?}");
    }

    // BC7 (HAP R): a mode 6 block of one colour, RGBA (200, 100, 50, 254).
    let mut bits = 0u128;
    let mut at = 0;
    let mut push = |v: u128, n: u32| {
        bits |= v << at;
        at += n;
    };
    push(1 << 6, 7); // mode 6
    for c in [100, 100, 50, 50, 25, 25, 127, 127] {
        push(c, 7); // endpoints 0 and 1 of R, G, B, A, 7 bits each
    }
    // P bits and indices stay 0: every pixel is endpoint 0, (c << 1) | 0.
    let data = bits.to_le_bytes().repeat(8);
    let frame = BcFrame { layout: BcLayout::Bc7, data: &data, chroma: &[], chroma_height: 0, ..frame };
    let m = mean(&render_clip(&mut e, &frame));
    for (got, want) in m.iter().zip([200.0, 100.0, 50.0]) {
        assert!((got - want).abs() < 3.0, "BC7: {m:?}");
    }
}

#[test]
fn keying_and_masking_blends() {
    let Some(mut e) = engine(64, 36) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(64, 36, 3, 1);
    let red = comp.set_clip(0, 0, ClipSource::Image { path: "red.png".into() }).unwrap();
    e.set_media_frame(red, 2, 2, &[255, 0, 0, 255].repeat(4));
    // White on the left half, black on the right.
    let shape = comp.set_clip(2, 0, ClipSource::Image { path: "shape.png".into() }).unwrap();
    e.set_media_frame(shape, 2, 2, &[[255u8, 255, 255, 255], [0, 0, 0, 255]].concat().repeat(2));
    comp.trigger(0, 0, 0.0);
    comp.trigger(2, 0, 0.0);
    let sides = |e: &mut Engine, comp: &Composition| {
        e.render(comp, 0.1, &inputs(0.1), None);
        let px = e.read_target(e.output());
        let at = |x: usize| [px[(18 * 64 + x) * 4], px[(18 * 64 + x) * 4 + 1], px[(18 * 64 + x) * 4 + 2]];
        (at(6), at(58))
    };
    comp.layers[2].blend = BlendMode::Mask;
    assert_eq!(sides(&mut e, &comp), ([255, 0, 0], [0, 0, 0]), "Mask: red shows under white only");
    comp.layers[2].blend = BlendMode::MaskInverted;
    assert_eq!(sides(&mut e, &comp), ([0, 0, 0], [255, 0, 0]), "Mask Inverted");
    comp.layers[2].blend = BlendMode::Stencil;
    assert_eq!(sides(&mut e, &comp), ([255, 0, 0], [255, 0, 0]), "Stencil: opaque layer keeps all");
    comp.layers[2].blend = BlendMode::Silhouette;
    assert_eq!(sides(&mut e, &comp), ([0, 0, 0], [0, 0, 0]), "Silhouette: opaque layer cuts all");
    comp.layers[2].blend = BlendMode::LumaKey;
    assert_eq!(sides(&mut e, &comp), ([255, 255, 255], [255, 0, 0]), "Luma Key: black is transparent");

    // Inside a group, Mask cuts only the group: layer 0 shows through.
    let green = comp.set_clip(1, 0, ClipSource::Image { path: "green.png".into() }).unwrap();
    e.set_media_frame(green, 2, 2, &[0, 255, 0, 255].repeat(4));
    comp.trigger(1, 0, 0.0);
    comp.layers[2].blend = BlendMode::Mask;
    comp.group_layers(&[1, 2]).unwrap();
    assert_eq!(sides(&mut e, &comp), ([0, 255, 0], [255, 0, 0]), "Mask in a group");
}

#[test]
fn groups_mix_their_layers_then_blend_as_one() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(32, 32, 3, 1);
    for (layer, rgba) in [(0, [255, 0, 0, 255]), (1, [0, 255, 0, 255]), (2, [0, 0, 255, 255])] {
        let id = comp.set_clip(layer, 0, ClipSource::Image { path: "c.png".into() }).unwrap();
        e.set_media_frame(id, 2, 2, &rgba.repeat(4));
    }
    comp.trigger_column(0, 0.0);
    // Green and blue added together inside a group, then the group at half opacity.
    comp.layers[2].blend = BlendMode::Add;
    let g = comp.group_layers(&[1, 2]).unwrap();
    comp.groups[g].opacity = 0.5;
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!((m[0] - 127.5).abs() < 2.0 && (m[1] - 127.5).abs() < 2.0 && (m[2] - 127.5).abs() < 2.0, "{m:?}");

    // Group effects apply to the group's mix only.
    comp.groups[g].opacity = 1.0;
    comp.groups[g].effects.push(Effect::new("invert"));
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 250.0 && m[1] < 2.0 && m[2] < 2.0, "inverted cyan is red over red: {m:?}");

    // A bypassed group hides its layers.
    comp.groups[g].bypass = true;
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 250.0 && m[1] < 2.0 && m[2] < 2.0, "{m:?}");
}

#[test]
fn layer_router_shows_its_input_and_feeds_back() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(32, 32, 3, 1);
    let id = comp.set_clip(0, 0, ClipSource::Image { path: "c.png".into() }).unwrap();
    e.set_media_frame(id, 2, 2, &[255, 0, 0, 255].repeat(4));
    // A router above layer 1 shows it this frame, before layer 1's opacity: a quarter of
    // red plus a quarter of the routed red.
    comp.set_clip(1, 0, ClipSource::Router { input: openvj_core::RouterInput::Layer(0) });
    comp.layers[0].opacity = 0.25;
    comp.layers[1].blend = BlendMode::Add;
    comp.layers[1].opacity = 0.25;
    comp.trigger_column(0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!((m[0] - 127.5).abs() < 3.0 && m[1] < 2.0, "red at 25% plus its router at 25%: {m:?}");

    // A router on the composition reads the previous frame: the first frame shows nothing
    // of it, the next one shows the last mix.
    comp.set_clip(2, 0, ClipSource::Router { input: openvj_core::RouterInput::Composition });
    comp.layers[2].blend = BlendMode::Add;
    comp.trigger(2, 0, 0.2);
    let mut e = engine(32, 32).unwrap();
    e.set_media_frame(id, 2, 2, &[255, 0, 0, 255].repeat(4));
    e.render(&comp, 0.3, &inputs(0.3), None);
    let first = mean(&e.read_target(e.output()));
    e.render(&comp, 0.4, &inputs(0.4), None);
    let second = mean(&e.read_target(e.output()));
    assert!((first[0] - 127.5).abs() < 3.0, "{first:?}");
    assert!(second[0] > 250.0, "feedback adds the last frame: {second:?}");

    // Routes go away when no router plays.
    comp.clear_all(0.5);
    e.render(&comp, 1.0, &inputs(1.0), None);
    assert!(e.routes.is_empty());
}

#[test]
fn crossfader_fades_layers_on_its_sides() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(32, 32, 2, 1);
    for (layer, rgba) in [(0, [255, 0, 0, 255]), (1, [0, 0, 255, 255])] {
        let id = comp.set_clip(layer, 0, ClipSource::Image { path: "c.png".into() }).unwrap();
        e.set_media_frame(id, 2, 2, &rgba.repeat(4));
        comp.layers[layer].blend = BlendMode::Add;
    }
    comp.layers[0].crossfade = openvj_core::CrossfadeSide::A;
    comp.layers[1].crossfade = openvj_core::CrossfadeSide::B;
    comp.trigger_column(0, 0.0);
    comp.crossfader.position = 0.0;
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 250.0 && m[2] < 2.0, "all A: {m:?}");
    comp.crossfader.position = 0.75;
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!((m[0] - 63.75).abs() < 2.0 && (m[2] - 191.25).abs() < 2.0, "mostly B: {m:?}");
}

#[test]
fn crossfade_mixes_clips() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(32, 32, 1, 2);
    let white = comp.set_clip(0, 0, ClipSource::Image { path: "w.png".into() }).unwrap();
    let black = comp.set_clip(0, 1, ClipSource::Image { path: "b.png".into() }).unwrap();
    e.set_media_frame(white, 1, 1, &[255; 4]);
    e.set_media_frame(black, 1, 1, &[0, 0, 0, 255]);
    comp.layers[0].transition_secs = 1.0;
    comp.trigger(0, 0, 0.0);
    comp.tick(2.0, 4.0);
    comp.trigger(0, 1, 2.0);
    e.render(&comp, 2.25, &inputs(2.25), None);
    let m = mean(&e.read_target(e.output()));
    assert!((m[0] - 191.0).abs() < 3.0, "75% white: {m:?}");
}

#[test]
fn layer_and_composition_effects_chain() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(32, 32, 1, 1);
    let red = comp.set_clip(0, 0, ClipSource::Image { path: "r.png".into() }).unwrap();
    e.set_media_frame(red, 1, 1, &[255, 0, 0, 255]);
    comp.trigger(0, 0, 0.0);

    // Layer invert turns red into cyan.
    comp.layers[0].effects.push(Effect::new("invert"));
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] < 1.0 && m[1] > 250.0 && m[2] > 250.0, "cyan: {m:?}");

    // A second invert in the layer chain cancels it out.
    comp.layers[0].effects.push(Effect::new("invert"));
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 250.0 && m[1] < 1.0, "red again: {m:?}");

    // Disabled effects are skipped; a composition invert at half mix gives grey-ish.
    comp.layers[0].effects[1].enabled = false;
    let mut fx = Effect::new("invert");
    fx.mix.value = 0.5;
    comp.effects.push(fx);
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m.iter().all(|c| (c - 127.5).abs() < 2.0), "half-inverted cyan: {m:?}");
}

#[test]
fn media_overlay() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let px = |e: &Engine, x: usize, y: usize| {
        let p = e.read_target(e.output());
        let i = (y * 32 + x) * 4;
        [p[i], p[i + 1], p[i + 2]]
    };
    // Within a few levels: the overlay is sampled with linear filtering.
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 8);
    let mut comp = Composition::new(32, 32, 1, 1);
    let base = comp.set_clip(0, 0, ClipSource::Image { path: "g.png".into() }).unwrap();
    e.set_media_frame(base, 1, 1, &[0, 255, 0, 255]);
    comp.trigger(0, 0, 0.0);
    // An 8×1 overlay: red on the left half, blue on the right.
    let ov = comp.set_overlay(0, ClipSource::Image { path: "rb.png".into() }).unwrap();
    let row: Vec<u8> = (0..8).flat_map(|x| if x < 4 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
    e.set_media_frame(ov, 8, 1, &row);
    let o = comp.layers[0].overlay.as_mut().unwrap();
    o.blend = openvj_core::BlendMode::Normal;
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert!(near(px(&e, 0, 16), [255, 0, 0]), "fill covers the frame: {:?}", px(&e, 0, 16));

    let o = comp.layers[0].overlay.as_mut().unwrap();
    o.flip_h = true;
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert!(near(px(&e, 0, 16), [0, 0, 255]), "flipped: {:?}", px(&e, 0, 16));

    // Fit: a wide picture leaves the top and bottom showing the layer's own clip.
    let o = comp.layers[0].overlay.as_mut().unwrap();
    o.fill = false;
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert_eq!(px(&e, 16, 1), [0, 255, 0], "letterbox shows what's below");

    // Amount 0 hides it.
    let o = comp.layers[0].overlay.as_mut().unwrap();
    o.amount.value = 0.0;
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert_eq!(px(&e, 4, 16), [0, 255, 0]);
}

#[test]
fn layer_look() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let px = |e: &Engine, x: usize, y: usize| {
        let p = e.read_target(e.output());
        let i = (y * 32 + x) * 4;
        [p[i], p[i + 1], p[i + 2]]
    };
    let mut comp = Composition::new(32, 32, 1, 1);
    let id = comp.set_clip(0, 0, ClipSource::Image { path: "r.png".into() }).unwrap();
    // Left half red, right half blue.
    let mut img = Vec::new();
    for _ in 0..2 {
        img.extend_from_slice(&[255, 0, 0, 255, 0, 0, 255, 255]);
    }
    e.set_media_frame(id, 2, 2, &img);
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), None);
    let plain = e.last_pass_count();
    assert_eq!(px(&e, 4, 16), [255, 0, 0]);

    // At its defaults META costs no pass.
    comp.layers[0].look = openvj_core::default_look();
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert_eq!(e.last_pass_count(), plain);

    let set = |comp: &mut Composition, key: &str, v: f32| {
        comp.layers[0].look.param_mut(key).unwrap().value = v;
    };
    set(&mut comp, "invert", 1.0);
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert_eq!(e.last_pass_count(), plain + 1);
    assert_eq!(px(&e, 4, 16), [0, 255, 255]);

    // Horizontal mirror: the left half shows on the right too.
    set(&mut comp, "invert", 0.0);
    set(&mut comp, "mirror_h", 1.0);
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert_eq!(px(&e, 28, 16), [255, 0, 0]);

    // Limit colors: a black frame takes the low colour.
    set(&mut comp, "mirror_h", 0.0);
    set(&mut comp, "limit", 1.0);
    set(&mut comp, "brightness", 0.0);
    for (k, v) in [("low_color.r", 0.0), ("low_color.g", 1.0), ("low_color.b", 0.0)] {
        comp.layers[0].look.param_mut(k).unwrap().value = v;
    }
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert_eq!(px(&e, 4, 16), [0, 255, 0]);

    // META is the layer's: it stays when the layer plays another clip.
    let other = comp.set_clip(0, 0, ClipSource::Image { path: "g.png".into() }).unwrap();
    e.set_media_frame(other, 1, 1, &[255, 255, 255, 255]);
    comp.trigger(0, 0, 0.2);
    e.render(&comp, 0.3, &inputs(0.3), None);
    assert_eq!(px(&e, 4, 16), [0, 255, 0]);
}

/// A head looking straight out of a `w` wide picture: `px_per_cm` sets its size.
fn facing_head(w: f32, h: f32, centre: [f32; 2], px_per_cm: f32) -> openvj_core::xray::HeadFit {
    let s = px_per_cm / w;
    openvj_core::xray::HeadFit {
        rows: [[s, 0.0, 0.0, centre[0]], [0.0, -s, 0.0, centre[1] * h / w], [0.0, 0.0, -s, 0.0]],
        aspect: h / w,
        jaw: 0.5,
    }
}

#[test]
fn xray_draws_over_a_tracked_head_only() {
    let (w, h) = (160usize, 90usize);
    let Some(mut e) = engine(w as u32, h as u32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(w as u32, h as u32, 1, 1);
    let grey = comp.set_clip(0, 0, ClipSource::Image { path: "face.png".into() }).unwrap();
    e.set_media_frame(grey, 2, 2, &[90, 90, 90, 255].repeat(4));
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), None);
    let plain = e.read_target(e.output());
    let plain_passes = e.last_pass_count();

    // Without a head the effect costs nothing and changes nothing.
    comp.layers[0].clips[0].as_mut().unwrap().effects.push(Effect::new(openvj_core::xray::XRAY_ID));
    e.render(&comp, 0.1, &inputs(0.1), None);
    assert_eq!(e.read_target(e.output()), plain);
    assert_eq!(e.last_pass_count(), plain_passes);

    // The picture is square and the target wide, so the picture's middle band shows.
    // A head at its centre, 3.2 px a cm: about 50 px wide on a 160 px wide target.
    e.set_head(grey, Some(facing_head(2.0, 2.0, [0.5, 0.5], 2.0 / 50.0)));
    assert!(e.has_head(grey));
    let at = |px: &[u8], x: usize, y: usize| {
        let i = (y * w + x) * 4;
        [px[i] as i32, px[i + 1] as i32, px[i + 2] as i32, px[i + 3] as i32]
    };
    e.render(&comp, 0.5, &inputs(0.5), None);
    assert_eq!(e.xray_error(), None);
    let lit = e.read_target(e.output());
    if let Ok(path) = std::env::var("OPENVJ_XRAY_DUMP") {
        image::save_buffer(path, &lit, w as u32, h as u32, image::ColorType::Rgba8).unwrap();
    }
    // Far from the head the picture is untouched, and it stays opaque everywhere.
    for (x, y) in [(3, 3), (156, 86), (8, 45), (150, 45)] {
        assert_eq!(at(&lit, x, y), at(&plain, x, y), "at {x},{y}");
    }
    assert!(lit.chunks(4).all(|p| p[3] == 255));
    // Over the head the layers show: many pixels differ from the plain picture, some
    // darker (the veil), some brighter (the glow).
    let changed = |px: &[u8]| {
        let (mut darker, mut brighter) = (0, 0);
        for (a, b) in px.chunks(4).zip(plain.chunks(4)) {
            let d: i32 = (0..3).map(|i| a[i] as i32 - b[i] as i32).sum();
            darker += (d < -20) as usize;
            brighter += (d > 20) as usize;
        }
        (darker, brighter)
    };
    let (darker, brighter) = changed(&lit);
    assert!(darker > 100 && brighter > 300, "{darker} darker, {brighter} brighter");

    // Real me all the way up takes the veil away; with every layer off nothing is added.
    let fx = |comp: &mut Composition, key: &str, v: f32| {
        comp.layers[0].clips[0].as_mut().unwrap().effects[0].param_mut(key).unwrap().value = v
    };
    fx(&mut comp, "real", 1.0);
    for layer in ["skull", "brain", "eyes", "outline"] {
        fx(&mut comp, layer, 0.0);
    }
    e.render(&comp, 0.5, &inputs(0.5), None);
    assert_eq!(e.read_target(e.output()), plain);

    // The skull flashes on the beat: brighter right on it than just before the next.
    fx(&mut comp, "skull", 1.0);
    let light = |e: &mut Engine, comp: &Composition, beat: f64| {
        e.render(comp, 0.5, &ModInputs { beat, ..Default::default() }, None);
        e.read_target(e.output()).chunks(4).map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64).sum::<u64>()
    };
    let (on, off) = (light(&mut e, &comp, 8.0), light(&mut e, &comp, 8.95));
    assert!(on > off + 2000, "on the beat {on}, between beats {off}");

    // On the layer instead of the clip, it follows the clip the layer shows.
    let moved = comp.layers[0].clips[0].as_mut().unwrap().effects.remove(0);
    comp.layers[0].effects.push(moved);
    let on_layer = light(&mut e, &comp, 8.0);
    assert!(on_layer.abs_diff(on) < 500 && on_layer > off + 2000, "{on_layer} on the layer, {on} on the clip");
    e.set_head(grey, None);
    e.render(&comp, 0.5, &inputs(0.5), None);
    assert_eq!(e.read_target(e.output()), plain);
}

#[test]
fn clip_effects_and_transform() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let px = |e: &Engine, t: &Target, x: usize, y: usize| {
        let p = e.read_target(t);
        let i = (y * 32 + x) * 4;
        [p[i], p[i + 1], p[i + 2]]
    };
    let mut comp = Composition::new(32, 32, 1, 2);
    let red = comp.set_clip(0, 0, ClipSource::Image { path: "r.png".into() }).unwrap();
    e.set_media_frame(red, 1, 1, &[255, 0, 0, 255]);
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.1, &inputs(0.1), Some(red));
    let plain = e.last_pass_count();

    // A Transform at its defaults costs nothing.
    comp.layers[0].clips[0].as_mut().unwrap().transform.param_mut("scale").unwrap().value = 0.1;
    comp.layers[0].clips[0].as_mut().unwrap().transform = openvj_core::default_transform();
    e.render(&comp, 0.1, &inputs(0.1), Some(red));
    assert_eq!(e.last_pass_count(), plain);

    // A clip effect applies to that clip only, and the preview shows it.
    comp.layers[0].clips[0].as_mut().unwrap().effects.push(Effect::new("invert"));
    e.render(&comp, 0.1, &inputs(0.1), Some(red));
    assert_eq!(px(&e, e.output(), 16, 16), [0, 255, 255]);
    assert_eq!(px(&e, e.preview(), 16, 16), [0, 255, 255]);
    let other = comp.set_clip(0, 1, ClipSource::Image { path: "g.png".into() }).unwrap();
    e.set_media_frame(other, 1, 1, &[0, 255, 0, 255]);
    comp.trigger(0, 1, 0.2);
    e.render(&comp, 0.3, &inputs(0.3), Some(red));
    assert_eq!(px(&e, e.output(), 16, 16), [0, 255, 0], "the other clip plays unprocessed");
    assert_eq!(px(&e, e.preview(), 16, 16), [0, 255, 255], "a clip off screen previews with its effects");

    // Position X moves right by pixels, Y up; the uncovered part is empty.
    comp.trigger(0, 0, 0.4);
    let clip = comp.layers[0].clips[0].as_mut().unwrap();
    clip.effects.clear();
    let tf = clip.transform.ty().unwrap();
    let x = tf.def.inputs.iter().position(|i| i.name == "position_x").unwrap();
    clip.transform.param_mut("position_x").unwrap().value = tf.def.inputs[x].norm(0, 16.0);
    e.render(&comp, 0.5, &inputs(0.5), None);
    assert_eq!(px(&e, e.output(), 4, 16), [0, 0, 0]);
    assert_eq!(px(&e, e.output(), 28, 16), [255, 0, 0]);
    let clip = comp.layers[0].clips[0].as_mut().unwrap();
    clip.transform = openvj_core::default_transform();
    clip.transform.param_mut("position_y").unwrap().value = tf.def.inputs[x + 1].norm(0, 16.0);
    e.render(&comp, 0.6, &inputs(0.6), None);
    assert_eq!(px(&e, e.output(), 16, 4), [255, 0, 0], "moved up");
    assert_eq!(px(&e, e.output(), 16, 28), [0, 0, 0]);

    // A layer Transform at half scale leaves a border; a quarter turn in X hides the card.
    comp.layers[0].clips[0].as_mut().unwrap().transform = openvj_core::default_transform();
    comp.layers[0].transform.param_mut("scale").unwrap().value = 0.05;
    e.render(&comp, 0.7, &inputs(0.7), None);
    assert_eq!(px(&e, e.output(), 16, 16), [255, 0, 0]);
    assert_eq!(px(&e, e.output(), 2, 2), [0, 0, 0]);
    comp.layers[0].transform = openvj_core::default_transform();
    comp.layers[0].transform.param_mut("rotation_x").unwrap().value = 0.75;
    e.render(&comp, 0.8, &inputs(0.8), None);
    assert_eq!(px(&e, e.output(), 16, 16), [0, 0, 0], "edge-on");
    comp.layers[0].transform.param_mut("rotation_x").unwrap().value = 0.6;
    e.render(&comp, 0.9, &inputs(0.9), None);
    assert_eq!(px(&e, e.output(), 16, 16), [255, 0, 0], "tilted, still covering the centre");
}

#[test]
fn audio_band_modulates_layer_opacity() {
    let Some(mut e) = engine(16, 16) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(16, 16, 1, 1);
    let white = comp.set_clip(0, 0, ClipSource::Image { path: "w.png".into() }).unwrap();
    e.set_media_frame(white, 1, 1, &[255; 4]);
    comp.trigger(0, 0, 0.0);
    comp.layers[0].opacity = 0.0;
    comp.layers[0].opacity_mod = Modulation { source: ModSource::Bass, amount: 1.0, beats: 1.0, ..Default::default() };
    let mut i = inputs(0.1);
    e.render(&comp, 0.1, &i, None);
    assert_eq!(mean(&e.read_target(e.output())), [0.0; 3]);
    i.bands[0] = 0.5;
    e.render(&comp, 0.1, &i, None);
    let m = mean(&e.read_target(e.output()));
    assert!((m[0] - 127.5).abs() < 2.0, "half bass, half white: {m:?}");
}

#[test]
fn live_thumbnails_refresh_at_their_own_rate() {
    let Some(mut e) = engine(64, 36) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(64, 36, 1, 8);
    for col in 0..8 {
        comp.set_clip(0, col, ClipSource::Generator { kind: GeneratorKind::ALL[0] }).unwrap();
    }
    e.render(&comp, 1.0, &inputs(1.0), None);
    let with_thumbs = e.last_pass_count();
    // A frame later: no thumbnail passes.
    e.render(&comp, 1.016, &inputs(1.016), None);
    assert_eq!(e.last_pass_count(), with_thumbs - 8);
    let later = 1.001 + THUMB_INTERVAL;
    e.render(&comp, later, &inputs(later), None);
    assert_eq!(e.last_pass_count(), with_thumbs);
    // An idle composition is a handful of passes, whatever the grid holds.
    assert!(e.last_pass_count() - 8 <= 4, "{} passes", e.last_pass_count());
}

#[test]
fn shared_output_is_a_bgra_copy_of_the_output() {
    let Some(mut e) = engine(64, 36) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(64, 36, 1, 1);
    comp.set_clip(0, 0, ClipSource::Generator { kind: GeneratorKind::ALL[0] }).unwrap();
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.05, &inputs(0.05), None);
    assert!(e.shared(Shared::Output).is_none(), "off unless asked for");

    e.share([Shared::Output]);
    e.render(&comp, 0.05, &inputs(0.05), None);
    let rgba = e.read_target(e.output());
    let bgra = e.read_target(e.shared(Shared::Output).unwrap());
    let swapped: Vec<u8> = bgra.chunks(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let worst = rgba.iter().zip(&swapped).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst <= 1, "BGRA copy differs by {worst}");
    assert!(mean(&rgba).iter().any(|c| *c > 1.0), "the generator drew something");

    e.resize(32, 18);
    let shared = e.shared(Shared::Output).unwrap();
    assert_eq!((shared.texture.width(), shared.texture.height()), (32, 18));
    e.share([]);
    assert!(e.shared(Shared::Output).is_none());
}

#[test]
fn shared_layers_and_groups_are_sent_before_their_faders() {
    let Some(mut e) = engine(64, 36) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(64, 36, 3, 1);
    for l in 0..3 {
        comp.set_clip(l, 0, ClipSource::Generator { kind: GeneratorKind::ALL[0] }).unwrap();
        comp.trigger(l, 0, 0.0);
    }
    e.share([Shared::Layer(1)]);
    e.render(&comp, 0.05, &inputs(0.05), None);
    let full = mean(&e.read_target(e.shared(Shared::Layer(1)).unwrap()));
    assert!(full.iter().any(|c| *c > 1.0), "the layer's picture is shared: {full:?}");

    // The fader doesn't reach the shared picture, so a hidden layer can still be sent.
    comp.layers[1].opacity = 0.0;
    e.render(&comp, 0.05, &inputs(0.05), None);
    let faded = mean(&e.read_target(e.shared(Shared::Layer(1)).unwrap()));
    assert!(full.iter().zip(&faded).all(|(a, b)| (a - b).abs() < 1.0), "{full:?} vs {faded:?}");

    // A bypassed layer is sent transparent.
    comp.layers[1].bypass = true;
    e.render(&comp, 0.05, &inputs(0.05), None);
    let off = mean(&e.read_target(e.shared(Shared::Layer(1)).unwrap()));
    assert!(off.iter().all(|c| *c < 0.5), "transparent while bypassed: {off:?}");

    // A group is sent as its layers mixed, and nothing is kept once nobody asks.
    comp.layers[1].bypass = false;
    comp.group_layers(&[1, 2]);
    e.share([Shared::Group(0)]);
    e.render(&comp, 0.05, &inputs(0.05), None);
    assert!(e.shared(Shared::Layer(1)).is_none());
    let group = mean(&e.read_target(e.shared(Shared::Group(0)).unwrap()));
    assert!(group.iter().any(|c| *c > 1.0), "the group's picture is shared: {group:?}");
}

#[test]
fn every_generator_draws_something() {
    let Some(mut e) = engine(64, 36) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(64, 36, 1, GeneratorKind::ALL.len());
    let ids: Vec<_> = GeneratorKind::ALL
        .iter()
        .enumerate()
        .map(|(col, kind)| comp.set_clip(0, col, ClipSource::Generator { kind: *kind }).unwrap())
        .collect();
    // Early in the beat so the strobe and bars are lit.
    e.render(&comp, 0.05, &inputs(0.05), None);
    for (kind, id) in GeneratorKind::ALL.iter().zip(ids) {
        let thumb = e.thumb(id).clone();
        let m = mean(&e.read_target(&thumb));
        assert!(m.iter().sum::<f32>() > 3.0, "{} is black: {m:?}", kind.name());
    }
}

/// A Shapes clip with the given choices (by input name and option index) and values.
fn shapes_comp(w: u32, h: u32, choices: &[(&str, usize)], reals: &[(&str, f32)]) -> Composition {
    use openvj_core::isf::{InputType, choice_norm};
    let mut fx = Effect::new(openvj_core::shapes::SHAPES_ID);
    let ty = fx.ty().unwrap();
    for (name, option) in choices {
        let input = ty.def.inputs.iter().find(|i| i.name == *name).unwrap();
        let InputType::Long { values, .. } = &input.ty else { panic!("{name} is not a choice") };
        fx.param_mut(name).unwrap().value = choice_norm(*option, values.len());
    }
    for (name, v) in reals {
        let input = ty.def.inputs.iter().find(|i| i.name == *name).unwrap();
        fx.param_mut(name).unwrap().value = input.norm(0, *v);
    }
    let mut comp = Composition::new(w, h, 1, 1);
    comp.set_clip(0, 0, ClipSource::Isf { generator: fx }).unwrap();
    comp.trigger(0, 0, 0.0);
    comp
}

#[test]
fn shapes_draw_in_every_layout_with_pool_colours() {
    let Some(mut e) = engine(320, 180) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    // OPENVJ_SHAPES_DUMP=dir saves each picture as a .ppm, to look at.
    let dump = std::env::var_os("OPENVJ_SHAPES_DUMP").map(std::path::PathBuf::from);
    let layouts = ["grid", "hex", "circle", "polar", "spiral", "sphere"];
    for (layout, name) in layouts.iter().enumerate() {
        for shape in 0..6 {
            // Count 96 (option 12), no wave, so every copy shows at its full size.
            let mut comp = shapes_comp(
                320,
                180,
                &[("layout", layout), ("shape", shape), ("count", 12), ("style", shape % 3)],
                &[("scale_depth", 0.0)],
            );
            comp.colours.set_active(3);
            e.render(&comp, 0.05, &inputs(0.05), None);
            let px = e.read_target(e.output());
            if let Some(dir) = &dump {
                let rgb: Vec<u8> = px.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                let mut file = b"P6 320 180 255\n".to_vec();
                file.extend(rgb);
                std::fs::write(dir.join(format!("{name}-{shape}.ppm")), file).unwrap();
            }
            let lit = px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 60).count();
            assert!(lit > 600, "{name}, shape {shape}: only {lit} lit pixels");
            // Away from the smoothed edges, lit pixels are the pool's colours (Neon).
            let pool: Vec<[u8; 4]> = comp.colours.active().strip(256);
            let near = |p: &[u8]| pool.iter().any(|c| (0..3).all(|k| p[k].abs_diff(c[k]) <= 3));
            let bright = |p: &&[u8]| p[0] as u32 + p[1] as u32 + p[2] as u32 > 60;
            let exact = px.chunks(4).filter(bright).filter(|p| near(p)).count();
            // (Outlines and the small copies of the other layouts are mostly smoothed edge here.)
            if shape % 3 == 0 && layout < 2 {
                assert!(exact * 2 > lit, "{name}, shape {shape}: {exact} of {lit} lit pixels in pool colours");
            }
        }
    }
}

#[test]
fn shapes_follow_the_wave_the_pool_and_the_count() {
    let Some(mut e) = engine(160, 90) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let lit = |e: &mut Engine, comp: &Composition, beat: f64| {
        let i = ModInputs { beat, ..Default::default() };
        e.render(comp, beat, &i, None);
        let px = e.read_target(e.output());
        px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 60).count()
    };
    // A square wave on scale, nothing spread: all copies are large for half the cycle
    // and gone for the other half (4 beats a cycle).
    let comp = shapes_comp(160, 90, &[("wave", 3), ("shape", 1)], &[("scale_depth", 1.0), ("waves", 0.0)]);
    let (big, small) = (lit(&mut e, &comp, 0.5), lit(&mut e, &comp, 2.5));
    assert!(big > 2000 && small == 0, "square wave: {big} lit, then {small}");
    // Spread from the centre, the two halves of a cycle light different copies.
    let comp = shapes_comp(160, 90, &[("wave", 3), ("shape", 1)], &[("scale_depth", 1.0), ("waves", 2.0)]);
    let (a, b) = (lit(&mut e, &comp, 0.5), lit(&mut e, &comp, 2.5));
    assert!(a > 300 && b > 300, "spread wave: {a} and {b} lit");
    // Another pool recolours the same picture.
    let mut comp = shapes_comp(160, 90, &[], &[("scale_depth", 0.0)]);
    comp.colours.set_active(1);
    e.render(&comp, 0.0, &inputs(0.0), None);
    let mono = e.read_target(e.output());
    assert!(mono.chunks(4).all(|p| p[0].abs_diff(p[1]) <= 2 && p[1].abs_diff(p[2]) <= 2), "Mono is grey");
    comp.colours.set_active(4);
    e.render(&comp, 0.0, &inputs(0.0), None);
    assert!(e.read_target(e.output()).chunks(4).any(|p| p[0] > p[2].saturating_add(60)), "Fire is red");
    // The largest count draws, on a sphere too (two instances a copy).
    let comp = shapes_comp(160, 90, &[("count", 23), ("layout", 5)], &[]);
    assert!(lit(&mut e, &comp, 0.3) > 500);
}

#[test]
fn shapes_take_images_picture_colours_and_a_chosen_pool() {
    use openvj_core::Link;
    use openvj_core::shapes::{LINK_IMAGE, LINK_PICTURE, LINK_POOL};
    let Some(mut e) = engine(320, 180) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let dir = std::env::temp_dir().join(format!("openvj-shapes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A logo: a green disc on nothing. A picture: red on the left, blue on the right.
    let logo = dir.join("logo.png");
    image::RgbaImage::from_fn(32, 32, |x, y| {
        let inside = (x as f32 - 15.5).hypot(y as f32 - 15.5) < 12.0;
        image::Rgba(if inside { [0, 255, 0, 255] } else { [0, 0, 0, 0] })
    })
    .save(&logo)
    .unwrap();
    let picture = dir.join("picture.png");
    image::RgbaImage::from_fn(16, 8, |x, _| image::Rgba(if x < 8 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }))
        .save(&picture)
        .unwrap();
    fn generator(comp: &mut Composition) -> &mut Effect {
        let ClipSource::Isf { generator } = &mut comp.clip_mut(0, 0).unwrap().source else { panic!() };
        generator
    }
    let draw = |e: &mut Engine, comp: &Composition| {
        e.render(comp, 0.0, &inputs(0.0), None);
        e.read_target(e.output())
    };
    let count = |px: &[u8], f: fn(&[u8]) -> bool| px.chunks(4).filter(|p| f(p)).count();
    // OPENVJ_SHAPES_DUMP=dir saves the pictures as .ppm, to look at.
    let dump = |name: &str, px: &[u8]| {
        if let Some(out) = std::env::var_os("OPENVJ_SHAPES_DUMP") {
            let mut file = b"P6 320 180 255\n".to_vec();
            file.extend(px.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
            std::fs::write(std::path::Path::new(&out).join(name), file).unwrap();
        }
    };

    // The Image shape with no file draws nothing; with the logo, untinted, green discs.
    let mut comp = shapes_comp(320, 180, &[("shape", 6), ("count", 6)], &[("scale_depth", 0.0), ("tint", 0.0)]);
    assert_eq!(count(&draw(&mut e, &comp), |p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30), 0);
    generator(&mut comp).links.insert(LINK_IMAGE.into(), Link::File { path: logo.clone() });
    let px = draw(&mut e, &comp);
    dump("image.ppm", &px);
    let green = count(&px, |p| p[1] > 200 && p[0] < 40 && p[2] < 40);
    assert!(green > 3000, "logo copies: {green} green pixels");
    assert!(count(&px, |p| p[0] > 60 || p[2] > 60) < 160, "untinted, between the discs it stays black");

    // Colours from a picture: copies on the left are red, on the right blue.
    let mut comp = shapes_comp(320, 180, &[("count", 12)], &[("scale_depth", 0.0)]);
    generator(&mut comp).links.insert(LINK_PICTURE.into(), Link::File { path: picture.clone() });
    let px = draw(&mut e, &comp);
    dump("picture.ppm", &px);
    let (left, right) = (mean_cols(&px, 320, 16, 128), mean_cols(&px, 320, 192, 304));
    assert!(left[0] > 60.0 && left[2] < 5.0, "left is red: {left:?}");
    assert!(right[2] > 60.0 && right[0] < 5.0, "right is blue: {right:?}");

    // A chosen pool is used whatever pool is active.
    let mut comp = shapes_comp(320, 180, &[], &[("scale_depth", 0.0)]);
    generator(&mut comp).links.insert(LINK_POOL.into(), Link::Pool { name: "Mono".into() });
    comp.colours.set_active(4);
    let px = draw(&mut e, &comp);
    assert!(px.chunks(4).all(|p| p[0].abs_diff(p[1]) <= 2 && p[1].abs_diff(p[2]) <= 2), "Mono stays grey under Fire");

    // Colours from another layer keep a route for it.
    let mut comp = shapes_comp(320, 180, &[], &[]);
    generator(&mut comp).links.insert(LINK_PICTURE.into(), Link::Router { input: RouterInput::Composition });
    draw(&mut e, &comp);
    assert_eq!(e.routes.len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

/// A 32×32 composition with a half-white, half-black image on one layer.
fn split_comp(e: &mut Engine) -> (Composition, ClipId) {
    let mut comp = Composition::new(32, 32, 1, 1);
    let img = comp.set_clip(0, 0, ClipSource::Image { path: "split.png".into() }).unwrap();
    e.set_media_frame(img, 2, 1, &[255, 255, 255, 255, 0, 0, 0, 255]);
    comp.trigger(0, 0, 0.0);
    (comp, img)
}

/// Tests that swap the global effect library take this so they don't race.
static LIBRARY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn changed_effect_files_recompile() {
    use openvj_core::{EffectLibrary, EffectType, isf::EffectDef, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let install = |red: f32| {
        let src = format!(
            r#"/*{{ "INPUTS": [{{"NAME": "inputImage", "TYPE": "image"}}] }}*/
            void main() {{ gl_FragColor = vec4({red:.1}, 0.0, 0.0, 1.0); }}"#
        );
        let def = EffectDef::parse(&src, "hot_reload_test").unwrap();
        check_effect(&def).unwrap();
        set_library(EffectLibrary::with(vec![std::sync::Arc::new(EffectType::new(def, None))], Vec::new()));
    };
    let (mut comp, _) = split_comp(&mut e);
    comp.layers[0].effects = vec![Effect::new("hot_reload_test")];
    let mut red = || {
        e.render(&comp, 0.1, &inputs(0.1), None);
        mean(&e.read_target(e.output()))[0]
    };
    install(1.0);
    assert!(red() > 250.0);
    install(0.0);
    assert!(red() < 1.0, "the new version runs");
    // A file that disappears passes video through (the split image averages to half).
    set_library(EffectLibrary::builtin());
    assert!((red() - 127.5).abs() < 3.0);
}

#[test]
fn isf_generators_play_as_clips() {
    use openvj_core::{EffectLibrary, EffectType, isf::EffectDef, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    // Red follows the `level` input, green follows time, blue the bass band (Ghost Arcade name).
    let src = r#"/*{ "INPUTS": [{"NAME": "level", "TYPE": "float", "DEFAULT": 1.0}] }*/
        void main() { gl_FragColor = vec4(level, fract(TIME), audioBass, 1.0); }"#;
    let def = EffectDef::parse(src, "isf_gen_test").unwrap();
    check_effect(&def).unwrap();
    let ty = std::sync::Arc::new(EffectType::new(def, None));
    assert!(ty.is_generator());
    set_library(EffectLibrary::with(Vec::new(), Vec::new()).with_generators(vec![ty]));

    let mut comp = Composition::new(32, 32, 1, 1);
    let id = comp.set_clip(0, 0, ClipSource::isf("isf_gen_test")).unwrap();
    comp.trigger(0, 0, 0.0);
    e.thumb(id);
    let mut i = inputs(0.25);
    i.bands[0] = 1.0;
    e.render(&comp, 0.25, &i, Some(id));
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 250.0 && (m[1] - 63.75).abs() < 3.0 && m[2] > 250.0, "red, quarter green, bass blue: {m:?}");
    let p = mean(&e.read_target(e.preview()));
    assert!(p[0] > 250.0 && p[2] > 250.0, "preview: {p:?}");
    let thumb = e.thumb(id).clone();
    let t = mean(&e.read_target(&thumb));
    assert!(t[0] > 250.0, "thumbnail: {t:?}");

    // Its parameters work like an effect's.
    let ClipSource::Isf { generator } = &mut comp.clip_mut(0, 0).unwrap().source else { panic!() };
    generator.param_mut("level").unwrap().value = 0.0;
    e.render(&comp, 0.5, &inputs(0.5), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] < 1.0 && (m[1] - 127.5).abs() < 3.0, "time moved on, level 0: {m:?}");

    // A missing generator draws nothing.
    set_library(EffectLibrary::builtin());
    e.render(&comp, 0.5, &inputs(0.5), None);
    assert_eq!(mean(&e.read_target(e.output())), [0.0; 3]);
}

/// Writes a MilkDrop preset to a temporary file and returns its path, the id a loose file saves as.
fn milk_file(name: &str, text: &str) -> String {
    let path = std::env::temp_dir().join(format!("openvj-test-{}-{name}.milk", std::process::id()));
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn milkdrop_presets_play_as_clips() {
    let Some(mut e) = engine(64, 64) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    // A thick outer border whose red follows the bass, over a black background.
    let preset = milk_file(
        "border",
        "[preset00]\nfDecay=0\nzoom=1\nob_size=0.5\nob_r=0\nob_g=0\nob_b=1\nob_a=1\n\
         per_frame_1=ob_r = min(1, bass*0.5);\n",
    );
    let mut comp = Composition::new(64, 64, 1, 1);
    let id = comp.set_clip(0, 0, ClipSource::Milkdrop { preset: preset.clone() }).unwrap();
    assert_eq!(comp.clip(0, 0).unwrap().name, std::path::Path::new(&preset).file_stem().unwrap().to_string_lossy());
    comp.trigger(0, 0, 0.0);
    e.thumb(id);
    let mut silent = [0.0; 3];
    for f in 1..=10 {
        let t = f as f64 / 60.0;
        e.render(&comp, t, &inputs(t), Some(id));
        silent = mean(&e.read_target(e.output()));
    }
    assert_eq!(e.milk_error(id), None);
    assert!(silent[2] > 60.0, "the blue border shows: {silent:?}");
    let p = mean(&e.read_target(e.preview()));
    assert!(p[2] > 60.0, "preview: {p:?}");
    let thumb = e.thumb(id).clone();
    assert!(mean(&e.read_target(&thumb))[2] > 60.0, "thumbnail");

    // A 60 Hz tone coming in turns the border's red up (MilkDrop's bass is relative to
    // the recent average, so the jump shows in the first frames).
    let tone: Vec<f32> = (0..800).map(|i| (i as f32 * 60.0 / 48_000.0 * std::f32::consts::TAU).sin() * 0.9).collect();
    let mut loud = [0.0; 3];
    for f in 11..=15 {
        let t = f as f64 / 60.0;
        e.set_audio_samples(&tone, 48_000, 1.0);
        e.render(&comp, t, &inputs(t), None);
        loud = mean(&e.read_target(e.output()));
    }
    assert!(loud[0] > silent[0] + 15.0, "bass turns red up: {silent:?} -> {loud:?}");

    // A broken preset reports why and draws nothing; a missing one draws nothing.
    let broken = milk_file("broken", "[preset00]\nper_frame_1=ob_r = (((;\n");
    comp.clip_mut(0, 0).unwrap().source = ClipSource::Milkdrop { preset: broken };
    e.render(&comp, 1.1, &inputs(1.1), None);
    assert!(e.milk_error(id).is_some(), "broken preset reports an error");
    assert_eq!(mean(&e.read_target(e.output())), [0.0; 3]);
    comp.clip_mut(0, 0).unwrap().source = ClipSource::Milkdrop { preset: "Nowhere/Gone.milk".into() };
    e.render(&comp, 1.2, &inputs(1.2), None);
    assert_eq!(mean(&e.read_target(e.output())), [0.0; 3]);
}

/// Plays a sample of a MilkDrop pack and reports presets that fail to load or panic,
/// and the CPU time per frame. `OPENVJ_MILK_BATCH=<folder> cargo test --release -p
/// openvj-render milkdrop_batch -- --ignored --nocapture` (`OPENVJ_MILK_EVERY` picks every Nth).
#[test]
#[ignore]
fn milkdrop_batch() {
    let Some(dir) = std::env::var_os("OPENVJ_MILK_BATCH") else { return };
    let every: usize = std::env::var("OPENVJ_MILK_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    let dir = std::path::PathBuf::from(dir);
    openvj_core::milkdrop::set_milk_library(openvj_core::milkdrop::MilkLibrary::new(
        vec![dir.clone()],
        openvj_core::milkdrop::scan(std::slice::from_ref(&dir)),
    ));
    let lib = openvj_core::milkdrop::milk_library();
    let (w, h) = (640, 360);
    let mut e = engine(w, h).expect("GPU");
    let music: Vec<f32> = (0..800)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            ((t * 55.0 * std::f32::consts::TAU).sin() * 0.6 + (t * 1760.0 * std::f32::consts::TAU).sin() * 0.2)
                * if i % 400 < 120 { 1.0 } else { 0.3 }
        })
        .collect();
    // Baseline: a built-in generator through the same frame, to tell MilkDrop's cost from
    // the GPU (on a software renderer the GPU work lands on the CPU too).
    let mut base = Composition::new(w, h, 1, 1);
    base.set_clip(0, 0, ClipSource::Generator { kind: openvj_core::GeneratorKind::ALL[0] }).unwrap();
    base.trigger(0, 0, 0.0);
    let start = std::time::Instant::now();
    for f in 1..=30 {
        e.render(&base, f as f64 / 60.0, &inputs(0.0), None);
    }
    let _ = e.read_target(e.output());
    eprintln!("baseline frame: {:.2} ms", start.elapsed().as_secs_f64() * 1000.0 / 30.0);
    let (mut tried, mut failed, mut panicked, mut black) = (0, Vec::new(), Vec::new(), 0);
    let mut times = Vec::new();
    for p in lib.presets().iter().step_by(every.max(1)) {
        tried += 1;
        let mut comp = Composition::new(w, h, 1, 1);
        let id = comp.set_clip(0, 0, ClipSource::Milkdrop { preset: p.id.clone() }).unwrap();
        comp.trigger(0, 0, 0.0);
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut spent = std::time::Duration::ZERO;
            for f in 1..=30 {
                let t = f as f64 / 60.0;
                e.set_audio_samples(&music, 48_000, 1.0);
                let start = std::time::Instant::now();
                e.render(&comp, t, &inputs(t), None);
                if f > 5 {
                    spent += start.elapsed();
                }
            }
            (spent / 25, mean(&e.read_target(e.output())))
        }));
        match run {
            Ok((dt, m)) => {
                if let Some(err) = e.milk_error(id) {
                    failed.push(format!("{}: {err}", p.id));
                } else {
                    times.push((dt, p.id.clone()));
                    if m.iter().sum::<f32>() < 1.0 {
                        black += 1;
                    }
                }
            }
            Err(_) => {
                panicked.push(p.id.clone());
                e = engine(w, h).expect("GPU");
            }
        }
    }
    times.sort();
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
    let median = times.get(times.len() / 2).map_or(0.0, |t| ms(t.0));
    let p95 = times.get(times.len() * 95 / 100).map_or(0.0, |t| ms(t.0));
    eprintln!(
        "tried {tried}, loaded {}, failed {}, panicked {}, black after 30 frames {black}",
        times.len(),
        failed.len(),
        panicked.len()
    );
    eprintln!("CPU per frame at {w}x{h}: median {median:.2} ms, p95 {p95:.2} ms");
    for (d, id) in times.iter().rev().take(5) {
        eprintln!("  slow: {:.2} ms {id}", ms(*d));
    }
    for f in &failed {
        eprintln!("  failed: {f}");
    }
    for p in &panicked {
        eprintln!("  panicked: {p}");
    }
}

#[test]
fn synesthesia_names_and_spectrum_reach_shaders() {
    use openvj_core::{AudioSignal, EffectLibrary, EffectType, isf::EffectDef, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    // Red: bass hits; green: the spectrum's held channel at 3/4; blue: Ghost Arcade's waveform.
    let src = r#"/*{ "INPUTS": [] }*/
        void main() {
            gl_FragColor = vec4(syn_BassHits, texture(syn_Spectrum, vec2(0.75, 0.5)).g,
                                sampleWaveform(0.5) * 0.5 + 0.5, 1.0);
        }"#;
    let def = EffectDef::parse(src, "syn_test").unwrap();
    check_effect(&def).unwrap();
    set_library(
        EffectLibrary::with(Vec::new(), Vec::new())
            .with_generators(vec![std::sync::Arc::new(EffectType::new(def, None))]),
    );
    let mut comp = Composition::new(32, 32, 1, 1);
    comp.set_clip(0, 0, ClipSource::isf("syn_test")).unwrap();
    comp.trigger(0, 0, 0.0);
    let mut i = inputs(0.0);
    i.band_signals[0] = AudioSignal { hits: 1.0, ..Default::default() };
    let bins: Vec<[f32; 4]> =
        (0..SPECTRUM_BINS).map(|b| [0.0, if b >= SPECTRUM_BINS / 2 { 1.0 } else { 0.0 }, 0.0, 1.0]).collect();
    e.set_spectrum(Some(&bins));
    e.render(&comp, 0.0, &i, None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 250.0 && m[1] > 250.0 && m[2] > 250.0, "hits, spectrum, waveform: {m:?}");
    e.set_spectrum(None);
    e.render(&comp, 0.0, &inputs(0.0), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] < 1.0 && m[1] < 1.0 && (m[2] - 127.5).abs() < 3.0, "silence: {m:?}");
    set_library(EffectLibrary::builtin());
}

#[test]
fn audio_detail_reaches_shaders() {
    use openvj_core::{AudioDetail, EffectLibrary, EffectType, MusicalKey, isf::EffectDef, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    // Red: kick; green: the A pitch class; blue: the key's place on the wheel; alpha is
    // unused. A second shader checks the bands, shape and Ghost Arcade's centroid.
    let shaders = [
        ("detail_a", "gl_FragColor = vec4(AUDIO_EVENTS.x, AUDIO_CHROMA2.y, AUDIO_KEY.w, 1.0);"),
        ("detail_b", "gl_FragColor = vec4(AUDIO_BANDS_LO.x, AUDIO_BANDS_HI.z, audioSpectralCentroid, 1.0);"),
        ("detail_c", "gl_FragColor = vec4(AUDIO_KEY.x, AUDIO_KEY.y, AUDIO_EVENTS.w, 1.0);"),
    ];
    let types = shaders
        .iter()
        .map(|(id, body)| {
            let def = EffectDef::parse(&format!("/*{{ \"INPUTS\": [] }}*/ void main() {{ {body} }}"), id).unwrap();
            check_effect(&def).unwrap();
            std::sync::Arc::new(EffectType::new(def, None))
        })
        .collect();
    set_library(EffectLibrary::with(Vec::new(), Vec::new()).with_generators(types));
    let mut i = inputs(0.0);
    let mut chroma = [0.0; 12];
    chroma[9] = 1.0;
    i.detail = AudioDetail {
        bands: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5],
        kick: 1.0,
        brightness: 0.25,
        chroma,
        note: 6,
        key: Some(MusicalKey { tonic: 9, minor: true }),
        key_confidence: 0.8,
        ..Default::default()
    };
    let expect = [[255.0, 255.0, 255.0 * 7.0 / 12.0], [255.0, 127.5, 63.75], [191.25, 255.0, 127.5]];
    for ((id, _), want) in shaders.iter().zip(expect) {
        let mut comp = Composition::new(32, 32, 1, 1);
        comp.set_clip(0, 0, ClipSource::isf(id)).unwrap();
        comp.trigger(0, 0, 0.0);
        e.render(&comp, 0.0, &i, None);
        let m = mean(&e.read_target(e.output()));
        for c in 0..3 {
            assert!((m[c] - want[c]).abs() < 3.0, "{id}: {m:?}, expected {want:?}");
        }
        e.render(&comp, 0.0, &inputs(0.0), None);
        let m = mean(&e.read_target(e.output()));
        assert!(m[0] < 1.0 && m[1] < 1.0 && m[2] < 1.0, "{id} in silence: {m:?}");
    }
    set_library(EffectLibrary::builtin());
}

#[test]
fn shadertoy_buffers_audio_and_orientation() {
    use openvj_core::{EffectLibrary, EffectType, isf::EffectDef, set_library, shadertoy};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    // Buffer A adds a quarter each frame to its last frame. The Image shows it in red,
    // Shadertoy's y (0 at the bottom) in green, and the sound texture's top bins in blue.
    let json = serde_json::json!({"Shader": {"info": {"id": "Test12", "name": "Test"}, "renderpass": [
        { "type": "image", "name": "Image",
          "inputs": [{"id": "4dXGR8", "ctype": "buffer", "channel": 0}, {"id": 1, "ctype": "music", "channel": 1}],
          "code": "void mainImage(out vec4 c, in vec2 f) { vec2 uv = f / iResolution.xy;\n\
                   c = vec4(texture(iChannel0, uv).r, uv.y, texture(iChannel1, vec2(0.9, 0.25)).x, 0.0); }" },
        { "type": "buffer", "name": "Buffer A", "outputs": [{"id": "4dXGR8", "channel": 0}],
          "inputs": [{"id": "4dXGR8", "ctype": "buffer", "channel": 0}],
          "code": "void mainImage(out vec4 c, in vec2 f) { c = texture(iChannel0, f / iResolution.xy) + 0.25; }" },
    ]}})
    .to_string();
    let def = EffectDef::parse(&shadertoy::from_api_json(&json).unwrap().source, "x").unwrap();
    check_effect(&def).unwrap();
    let id = def.id.clone();
    set_library(
        EffectLibrary::with(Vec::new(), Vec::new())
            .with_generators(vec![std::sync::Arc::new(EffectType::new(def, None))]),
    );
    let mut comp = Composition::new(32, 32, 1, 1);
    comp.set_clip(0, 0, ClipSource::isf(&id)).unwrap();
    comp.trigger(0, 0, 0.0);
    let bins: Vec<[f32; 4]> = (0..SPECTRUM_BINS).map(|_| [1.0, 1.0, 1.0, 0.5]).collect();
    e.set_spectrum(Some(&bins));
    for k in 0..3 {
        e.render(&comp, k as f64 / 60.0, &inputs(0.0), None);
    }
    let px = e.read_target(e.output());
    let row = |y: usize| mean(&px[y * 32 * 4..(y + 1) * 32 * 4]);
    let (top, bottom) = (row(0), row(31));
    assert!((top[0] - 191.0).abs() < 4.0, "three frames of a quarter: {top:?}");
    assert!(top[1] > 240.0 && bottom[1] < 15.0, "y grows upwards: top {top:?}, bottom {bottom:?}");
    assert!(top[2] > 250.0, "sound texture: {top:?}");
    set_library(EffectLibrary::builtin());
}

#[test]
fn shadertoy_video_input_reads_upright() {
    use openvj_core::{EffectLibrary, EffectType, isf::EffectDef, set_library, shadertoy};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let json = serde_json::json!({"Shader": {"info": {"id": "Video1", "name": "Pass"}, "renderpass": [
        { "type": "image", "name": "Image", "inputs": [{"id": 1, "ctype": "webcam", "channel": 0}],
          "code": "void mainImage(out vec4 c, in vec2 f) { c = texture(iChannel0, f / iResolution.xy); }" },
    ]}})
    .to_string();
    let def = EffectDef::parse(&shadertoy::from_api_json(&json).unwrap().source, "x").unwrap();
    check_effect(&def).unwrap();
    let id = def.id.clone();
    set_library(EffectLibrary::with(vec![std::sync::Arc::new(EffectType::new(def, None))], Vec::new()));
    // White on top, black below.
    let mut comp = Composition::new(32, 32, 1, 1);
    let img = comp.set_clip(0, 0, ClipSource::Image { path: "top.png".into() }).unwrap();
    e.set_media_frame(img, 1, 2, &[255, 255, 255, 255, 0, 0, 0, 255]);
    comp.trigger(0, 0, 0.0);
    comp.layers[0].effects = vec![Effect::new(&id)];
    e.render(&comp, 0.1, &inputs(0.1), None);
    let px = e.read_target(e.output());
    let row = |y: usize| mean(&px[y * 32 * 4..(y + 1) * 32 * 4]);
    assert!(row(2)[0] > 200.0 && row(29)[0] < 50.0, "top {:?}, bottom {:?}", row(2), row(29));
    set_library(EffectLibrary::builtin());
}

#[test]
fn shadertoy_textures_load_and_repeat() {
    use openvj_core::{EffectLibrary, EffectType, isf::EffectDef, set_library, shadertoy};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    // Red reads a 2×1 texture (white left, black right) at x = 1.25 with repeat wrapping
    // (lands on the white half); green reads it at the same x clamped (the black edge).
    let json = serde_json::json!({"Shader": {"info": {"id": "Tex123", "name": "Tex"}, "renderpass": [
        { "type": "image", "name": "Image", "inputs": [
            {"id": 1, "ctype": "texture", "channel": 0, "src": "/media/a/abc123.png", "sampler": {"wrap": "repeat"}},
            {"id": 2, "ctype": "texture", "channel": 1, "src": "/media/a/abc123.png", "sampler": {"wrap": "clamp"}}],
          "code": "void mainImage(out vec4 c, in vec2 f) { c = vec4(texture(iChannel0, vec2(1.25, 0.5)).r, texture(iChannel1, vec2(1.25, 0.5)).r, 0.0, 1.0); }" },
    ]}})
    .to_string();
    let conv = shadertoy::from_api_json(&json).unwrap();
    let dir = std::env::temp_dir().join(format!("openvj-st-tex-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("textures")).unwrap();
    let tex = &conv.textures[0];
    image::RgbaImage::from_raw(2, 1, vec![255, 255, 255, 255, 0, 0, 0, 255])
        .unwrap()
        .save(dir.join(&tex.path))
        .unwrap();
    let fs = dir.join(&conv.file_name);
    std::fs::write(&fs, &conv.source).unwrap();
    let def = EffectDef::parse(&conv.source, "x").unwrap();
    check_effect(&def).unwrap();
    let id = def.id.clone();
    set_library(
        EffectLibrary::with(Vec::new(), Vec::new())
            .with_generators(vec![std::sync::Arc::new(EffectType::new(def, Some(fs)))]),
    );
    let mut comp = Composition::new(32, 32, 1, 1);
    comp.set_clip(0, 0, ClipSource::isf(&id)).unwrap();
    comp.trigger(0, 0, 0.0);
    e.render(&comp, 0.0, &inputs(0.0), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] > 200.0 && m[1] < 50.0, "repeat, clamp: {m:?}");
    set_library(EffectLibrary::builtin());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shadertoy_sound_texture_layout() {
    assert_eq!(shadertoy_audio_texels(&[]).len(), 1024);
    // Only the bins around 1 kHz are loud.
    let bins: Vec<[f32; 4]> = (0..SPECTRUM_BINS as usize)
        .map(|b| {
            let hz = SPECTRUM_LO_HZ * (SPECTRUM_HI_HZ / SPECTRUM_LO_HZ).powf((b as f32 + 0.5) / SPECTRUM_BINS as f32);
            let loud = (800.0..1250.0).contains(&hz);
            [0.0, if loud { 1.0 } else { 0.0 }, 0.0, if b % 2 == 0 { 1.0 } else { 0.0 }]
        })
        .collect();
    let t = shadertoy_audio_texels(&bins);
    let at_hz = |hz: f32| t[(hz / SHADERTOY_TOP_HZ * 512.0) as usize][0];
    assert_eq!(at_hz(1000.0), 255);
    assert_eq!(at_hz(100.0), 0);
    assert_eq!(at_hz(5000.0), 0);
    assert!(t[512..].iter().any(|p| p[0] > 200) && t[512..].iter().any(|p| p[0] < 50), "waveform row");
}

#[test]
fn beat_events_follow_the_beat() {
    let [on, toggle, random, _] = beat_events(4.0);
    assert_eq!(on, 1.0);
    assert_eq!(toggle, 1.0);
    assert!(beat_events(4.5)[0] < 0.01, "on beat falls fast");
    assert_eq!(beat_events(5.5)[1], 1.0, "toggles each beat");
    assert_eq!(beat_events(6.5)[1], 0.0);
    assert_eq!(beat_events(4.9)[2], random, "random holds through a beat");
    assert_ne!(beat_events(5.0)[2], random);
    assert!((0.0..1.0).contains(&random));
}

/// Slow (every bundled shader is compiled for the GPU): run after re-importing the pack with
/// `cargo test -p openvj-render bundled_shaders_render -- --ignored`.
#[test]
fn vertex_shader_files_run() {
    use openvj_core::{EffectLibrary, EffectType, isf::EffectDef, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let install = |fs: &str, vs: &str| {
        let mut def = EffectDef::parse(fs, "vertex_test").unwrap();
        def.vertex = Some(vs.to_owned());
        check_effect(&def).unwrap_or_else(|e| panic!("{e}"));
        set_library(EffectLibrary::with(vec![std::sync::Arc::new(EffectType::new(def, None))], Vec::new()));
    };
    let (mut comp, _) = split_comp(&mut e);
    comp.layers[0].effects = vec![Effect::new("vertex_test")];
    let draw = |e: &mut Engine| {
        e.render(&comp, 0.1, &inputs(0.1), None);
        e.read_target(e.output())
    };

    // Varyings of every shape reach the fragment shader: a plain one, an array and a
    // matrix, declared the old way and the new way, with an input read in both stages.
    let header = r#"/*{ "INPUTS": [{"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "level", "TYPE": "float", "DEFAULT": 0.5}] }*/"#;
    install(
        &format!(
            "{header}
            #if __VERSION__ <= 120
            varying vec2 plain;
            varying vec2 offs[3];
            #else
            in vec2 plain;
            in vec2 offs[3];
            #endif
            varying mat2 rot;
            void main() {{
                gl_FragColor = vec4(plain.x, offs[2].y, (rot * vec2(1.0, 0.0)).y, 1.0) * (level * 2.0)
                    + IMG_THIS_PIXEL(inputImage) * 0.0;
            }}"
        ),
        "#if __VERSION__ <= 120
        varying vec2 plain;
        varying vec2 offs[3];
        #else
        out vec2 plain;
        out vec2 offs[3];
        #endif
        varying mat2 rot;
        void main() {
            isf_vertShaderInit();
            plain = vec2(level * 2.0, 0.0);
            offs[2] = vec2(0.0, 0.5);
            rot = mat2(0.0, 0.25, -0.25, 0.0);
        }",
    );
    let m = mean(&draw(&mut e));
    assert!((m[0] - 255.0).abs() < 2.0 && (m[1] - 127.5).abs() < 2.0 && (m[2] - 63.75).abs() < 2.0, "{m:?}");

    // Without moving anything the picture stays as it was: white on the left.
    let pass = format!("{header}\nvoid main() {{ gl_FragColor = IMG_THIS_PIXEL(inputImage); }}");
    install(&pass, "void main() { isf_vertShaderInit(); }");
    let px = draw(&mut e);
    let (l, r) = (mean_cols(&px, 32, 0, 6)[0], mean_cols(&px, 32, 26, 32)[0]);
    assert!(l > 200.0 && r < 55.0, "{l} {r}");

    // A vertex shader that moves the corners shrinks the picture: its edges go clear.
    install(&pass, "void main() { isf_vertShaderInit(); gl_Position.xy *= 0.5; }");
    let px = draw(&mut e);
    let cols = [mean_cols(&px, 32, 0, 7)[0], mean_cols(&px, 32, 8, 11)[0], mean_cols(&px, 32, 21, 32)[0]];
    assert!(cols[0] < 5.0, "outside the shrunk picture: {cols:?}");
    assert!(cols[1] > 90.0 && cols[1] < 135.0, "its white side, half as tall: {cols:?}");
    assert!(cols[2] < 5.0, "{cols:?}");

    // An error in the .vs file is reported as the effect's error.
    let mut def = EffectDef::parse(&pass, "vertex_test").unwrap();
    def.vertex = Some("void main() { nope(); }".into());
    let err = check_effect(&def).unwrap_err();
    assert!(err.contains(".vs") && err.contains("nope"), "{err}");
    def.vertex = Some("varying vec2 a;\nvoid main() { isf_vertShaderInit(); a = vec2(0.0); }".into());
    def.glsl = "varying vec3 a;\nvoid main() { gl_FragColor = vec4(a, 1.0); }".into();
    assert!(check_effect(&def).unwrap_err().contains("declared differently"));
    set_library(EffectLibrary::builtin());
}

#[test]
fn isf_audio_inputs_read_the_waveform_and_spectrum() {
    use openvj_core::{EffectLibrary, EffectType, isf::EffectDef, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let src = r#"/*{ "INPUTS": [{"NAME": "wave", "TYPE": "audio"}, {"NAME": "fftImage", "TYPE": "audioFFT", "MAX": 64}] }*/
        void main() {
            gl_FragColor = vec4(IMG_NORM_PIXEL(fftImage, vec2(0.75, 0.5)).r, IMG_NORM_PIXEL(wave, vec2(0.25, 0.0)).g,
                IMG_SIZE(fftImage).x / 1024.0, 1.0);
        }"#;
    let def = EffectDef::parse(src, "isf_audio_test").unwrap();
    assert_eq!(def.channels().len(), 0, "audio inputs aren't controls");
    check_effect(&def).unwrap_or_else(|e| panic!("{e}"));
    set_library(
        EffectLibrary::with(Vec::new(), Vec::new())
            .with_generators(vec![std::sync::Arc::new(EffectType::new(def, None))]),
    );
    let mut comp = Composition::new(32, 32, 1, 1);
    comp.set_clip(0, 0, ClipSource::isf("isf_audio_test")).unwrap();
    comp.trigger(0, 0, 0.0);
    // The spectrum is loud in its upper half, the waveform low in its first half.
    let bins: Vec<[f32; 4]> = (0..SPECTRUM_BINS)
        .map(|i| if i < SPECTRUM_BINS / 2 { [0.0, 0.2, 0.0, 0.25] } else { [0.0, 0.8, 0.0, 0.5] })
        .collect();
    e.set_spectrum(Some(&bins));
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!((m[0] - 204.0).abs() < 2.0 && (m[1] - 64.0).abs() < 2.0 && (m[2] - 63.75).abs() < 2.0, "{m:?}");
    // No audio input: an empty spectrum and a flat waveform.
    e.set_spectrum(None);
    e.render(&comp, 0.2, &inputs(0.2), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[0] < 1.0 && (m[1] - 128.0).abs() < 2.0, "{m:?}");
    set_library(EffectLibrary::builtin());
}

#[test]
fn image_inputs_read_a_file_or_a_layer() {
    use openvj_core::{EffectLibrary, EffectType, Link, RouterInput, isf::EffectDef, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let src = r#"/*{ "INPUTS": [{"NAME": "inputImage", "TYPE": "image"}, {"NAME": "maskImage", "TYPE": "image"}] }*/
        void main() { gl_FragColor = vec4((IMG_THIS_PIXEL(inputImage) * IMG_THIS_PIXEL(maskImage)).rgb, 1.0); }"#;
    let def = EffectDef::parse(src, "mask_test").unwrap();
    check_effect(&def).unwrap_or_else(|e| panic!("{e}"));
    set_library(EffectLibrary::with(vec![std::sync::Arc::new(EffectType::new(def, None))], Vec::new()));

    // A green layer nobody sees (opacity 0) under a white layer with the effect.
    let mut comp = Composition::new(32, 32, 2, 1);
    let green = comp.set_clip(0, 0, ClipSource::Image { path: "green.png".into() }).unwrap();
    let white = comp.set_clip(1, 0, ClipSource::Image { path: "white.png".into() }).unwrap();
    e.set_media_frame(green, 1, 1, &[0, 255, 0, 255]);
    e.set_media_frame(white, 1, 1, &[255, 255, 255, 255]);
    comp.layers[0].opacity = 0.0;
    comp.layers[1].effects = vec![Effect::new("mask_test")];
    comp.trigger_column(0, 0.0);
    let draw = |e: &mut Engine, comp: &Composition| {
        e.render(comp, 0.1, &inputs(0.1), None);
        mean(&e.read_target(e.output()))
    };

    // Nothing picked: the input reads transparent black.
    let m = draw(&mut e, &comp);
    assert!(m.iter().all(|c| *c < 1.0), "{m:?}");
    assert!(e.routes.is_empty());

    // The layer below, as a Layer Router would show it.
    let link = |comp: &mut Composition, link: Link| {
        comp.layers[1].effects[0].links.insert("maskImage".into(), link);
    };
    link(&mut comp, Link::Router { input: RouterInput::Layer(0) });
    let m = draw(&mut e, &comp);
    assert!(m[0] < 1.0 && m[1] > 250.0 && m[2] < 1.0, "{m:?}");
    assert_eq!(e.routes.len(), 1);

    // An image file.
    let dir = std::env::temp_dir().join(format!("openvj-image-input-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("blue.png");
    image::save_buffer(&file, &[0, 0, 255, 255].repeat(4), 2, 2, image::ColorType::Rgba8).unwrap();
    link(&mut comp, Link::File { path: file });
    let m = draw(&mut e, &comp);
    assert!(m[0] < 1.0 && m[1] < 1.0 && m[2] > 250.0, "{m:?}");
    assert!(e.routes.is_empty(), "the layer's picture is let go once nothing reads it");

    // A file that is gone reads transparent, and the effect keeps running.
    link(&mut comp, Link::File { path: dir.join("missing.png") });
    let m = draw(&mut e, &comp);
    assert!(m.iter().all(|c| *c < 1.0), "{m:?}");
    std::fs::remove_dir_all(&dir).ok();
    set_library(EffectLibrary::builtin());
}

#[test]
#[ignore]
fn bundled_shaders_render() {
    use openvj_core::{effect_folders::Scanner, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut e = engine(32, 32).expect("a GPU adapter");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders");
    let r = Scanner::new(vec![dir], check_effect).scan().unwrap();
    let lib = r.into_library();
    let gens: Vec<String> = lib.generators().iter().map(|t| t.id().to_owned()).collect();
    let fxs: Vec<String> = lib.all().iter().filter(|t| t.path.is_some()).map(|t| t.id().to_owned()).collect();
    let transitions: Vec<String> = lib.transitions().iter().map(|t| t.id().to_owned()).collect();
    set_library(lib);
    let mut failed = Vec::new();
    let (mut fx_comp, _) = split_comp(&mut e);
    // Two clips, the second halfway through its own transition at the times rendered below.
    let mut tr_comp = Composition::new(32, 32, 1, 2);
    for (col, rgba) in [(0, [255, 0, 0, 255]), (1, [0, 0, 255, 255])] {
        let id = tr_comp.set_clip(0, col, ClipSource::Image { path: "t.png".into() }).unwrap();
        e.set_media_frame(id, 2, 2, &rgba.repeat(4));
    }
    tr_comp.trigger(0, 0, 0.0);
    tr_comp.tick(0.5, 1.0);
    let kinds = [(&gens, 0), (&fxs, 1), (&transitions, 2)];
    for (id, kind) in kinds.iter().flat_map(|(ids, kind)| ids.iter().map(move |id| (id, *kind))) {
        let is_gen = kind == 0;
        let comp = if kind == 2 {
            let mut c = tr_comp.clone();
            let clip = c.clip_mut(0, 1).unwrap();
            clip.transition = clip.transition.with_shader(id).with_length(openvj_core::Span::Seconds(2.0));
            c.trigger(0, 1, 0.5);
            c
        } else if is_gen {
            let mut c = Composition::new(32, 32, 1, 1);
            c.set_clip(0, 0, ClipSource::isf(id));
            c.trigger(0, 0, 0.0);
            c
        } else {
            fx_comp.layers[0].effects = vec![Effect::new(id)];
            fx_comp.clone()
        };
        let scope = e.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        for frame in 0..2 {
            let now = 1.0 + frame as f64 * 0.5;
            e.render(&comp, now, &inputs(now), None);
        }
        let gpu_error = pollster::block_on(scope.pop());
        let m = mean(&e.read_target(e.output()));
        if let Some(err) = e.effect_error(id).map(str::to_owned).or(gpu_error.map(|g| g.to_string())) {
            failed.push(format!("{id}: {}", err.lines().next().unwrap_or_default()));
        } else if !m.iter().all(|c| c.is_finite()) {
            failed.push(format!("{id}: not finite"));
        }
    }
    set_library(openvj_core::EffectLibrary::builtin());
    assert!(failed.is_empty(), "{failed:#?}");
    eprintln!("{} generators, {} effects and {} transitions rendered", gens.len(), fxs.len(), transitions.len());
}

#[test]
fn every_builtin_effect_compiles_and_runs() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let (mut comp, _) = split_comp(&mut e);
    e.render(&comp, 0.1, &inputs(0.1), None);
    let plain = mean(&e.read_target(e.output()));
    for t in openvj_core::EffectLibrary::builtin().all() {
        comp.layers[0].effects = vec![Effect::new(t.id())];
        for frame in 0..3 {
            let now = 0.1 + frame as f64 / 60.0;
            e.render(&comp, now, &inputs(now), None);
        }
        assert!(e.effect_error(t.id()).is_none(), "{}: {}", t.id(), e.effect_error(t.id()).unwrap());
        let m = mean(&e.read_target(e.output()));
        assert!(m.iter().all(|c| c.is_finite()), "{}: {m:?}", t.id());
        if t.id() == "invert" {
            assert!((m[0] - (255.0 - plain[0])).abs() < 2.0, "invert: {m:?} vs {plain:?}");
        }
    }
}

#[test]
fn key_effects_show_the_layer_below() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(32, 32, 2, 1);
    let red = comp.set_clip(0, 0, ClipSource::Image { path: "red.png".into() }).unwrap();
    e.set_media_frame(red, 2, 2, &[255, 0, 0, 255].repeat(4));
    let top = comp.set_clip(1, 0, ClipSource::Image { path: "top.png".into() }).unwrap();
    comp.trigger_column(0, 0.0);
    for (fx, rgba) in [("chroma_key", [0u8, 255, 0, 255]), ("luma_key", [0, 0, 0, 255])] {
        e.set_media_frame(top, 2, 2, &rgba.repeat(4));
        comp.layers[1].effects = vec![Effect::new(fx)];
        e.render(&comp, 0.1, &inputs(0.1), None);
        let m = mean(&e.read_target(e.output()));
        assert!(m[0] > 250.0 && m[1] < 2.0 && m[2] < 2.0, "{fx}: red shows through: {m:?}");
    }
    // A colour the chroma key doesn't match stays.
    e.set_media_frame(top, 2, 2, &[0, 0, 255, 255].repeat(4));
    comp.layers[1].effects = vec![Effect::new("chroma_key")];
    e.render(&comp, 0.1, &inputs(0.1), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[2] > 250.0 && m[0] < 2.0, "blue stays: {m:?}");
}

#[test]
fn trails_fade_over_frames() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let mut comp = Composition::new(32, 32, 1, 1);
    let id = comp.set_clip(0, 0, ClipSource::Image { path: "w.png".into() }).unwrap();
    e.set_media_frame(id, 1, 1, &[255, 255, 255, 255]);
    comp.trigger(0, 0, 0.0);
    comp.layers[0].effects.push(Effect::new("trails"));
    e.render(&comp, 0.0, &inputs(0.0), None);
    e.set_media_frame(id, 1, 1, &[0, 0, 0, 255]);
    e.render(&comp, 1.0 / 60.0, &inputs(1.0 / 60.0), None);
    let m = mean(&e.read_target(e.output()));
    assert!((m[0] - 255.0 * 0.85).abs() < 6.0, "one frame later the trail is at 85%: {m:?}");
}

#[test]
fn feedback_effects_keep_state_between_frames() {
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let (mut comp, id) = split_comp(&mut e);
    let mut fx = Effect::new("acuarela");
    *fx.param_mut("gain").unwrap() = openvj_core::Param::new(0.0);
    comp.layers[0].effects.push(fx);
    e.render(&comp, 0.0, &inputs(0.0), None);
    let first = mean(&e.read_target(e.output()));
    assert!((first[0] - 127.5).abs() < 10.0, "acuarela starts from the input: {first:?}");

    // Swap in a black frame: the white half lingers through the feedback, fading at 98%.
    e.set_media_frame(id, 1, 1, &[0, 0, 0, 255]);
    e.render(&comp, 1.0 / 60.0, &inputs(1.0 / 60.0), None);
    let trail = mean(&e.read_target(e.output()));
    assert!((trail[0] - first[0] * 0.98).abs() < 6.0, "trail: {trail:?} after {first:?}");

    // Firing Reset clears the feedback.
    let fx = &mut comp.layers[0].effects[0];
    fx.param_mut("reset").unwrap().value = 1.0;
    e.render(&comp, 2.0 / 60.0, &inputs(2.0 / 60.0), None);
    assert!(mean(&e.read_target(e.output()))[0] < 1.0);
}

#[test]
fn effect_chains_share_a_few_pooled_pictures() {
    let Some(mut e) = engine(64, 36) else { return };
    let mut comp = Composition::new(64, 36, 6, 1);
    for l in 0..6 {
        comp.set_clip(l, 0, ClipSource::Generator { kind: GeneratorKind::ALL[0] }).unwrap();
        let mut half = Effect::new("invert");
        half.mix.value = 0.5;
        let clip = comp.layers[l].clips[0].as_mut().unwrap();
        clip.effects = vec![Effect::new("invert"), half];
        comp.layers[l].effects.push(Effect::new("invert"));
        comp.trigger(l, 0, 0.0);
    }
    for frame in 0..3 {
        e.render(&comp, 0.1 + frame as f64 / 60.0, &inputs(0.1), None);
    }
    // An effect's input, its output and the dry/wet mix: three at most, however many layers.
    assert!(e.pool.len() <= 3, "{} pooled pictures", e.pool.len());
}

#[test]
fn a_half_resolution_generator_is_drawn_small_and_fills_the_layer() {
    let Some(mut e) = engine(64, 36) else { return };
    let mut comp = Composition::new(64, 36, 1, 1);
    comp.set_clip(0, 0, ClipSource::Generator { kind: GeneratorKind::ALL[0] }).unwrap();
    comp.trigger(0, 0, 0.0);
    // Twice: the first frame also draws the new clip's thumbnail.
    e.render(&comp, 0.1, &inputs(0.1), None);
    e.render(&comp, 0.1, &inputs(0.1), None);
    let (full, passes) = (e.read_target(e.output()), e.last_pass_count());

    comp.layers[0].clips[0].as_mut().unwrap().resolution = openvj_core::Resolution::Half;
    e.render(&comp, 0.1, &inputs(0.1), None);
    let half = e.read_target(e.output());
    // One more pass: the scale up from the small picture, which the pool holds.
    assert_eq!(e.last_pass_count(), passes + 1);
    assert!(e.pool.sizes().contains(&(32, 18)), "{:?}", e.pool.sizes());
    // The same picture, softer: it fills the layer, so the average colour barely moves.
    let (a, b) = (mean(&full), mean(&half));
    for c in 0..3 {
        assert!((a[c] - b[c]).abs() < 12.0, "full {a:?}, half {b:?}");
    }
    assert_ne!(full, half);
}

/// A library with one gl-transitions file: a wipe from the left, with a colour setting.
#[cfg(test)]
fn wipe_library() -> openvj_core::EffectLibrary {
    use openvj_core::{EffectLibrary, EffectType, isf::EffectDef};
    let src = "// Author: test\nuniform vec3 tint; // = vec3(1.0)\n\
        vec4 transition(vec2 uv) {\n\
        \x20 return uv.x < progress ? getToColor(uv) * vec4(tint, 1.0) : getFromColor(uv);\n}\n";
    let def = EffectDef::parse(src, "TestWipe").unwrap();
    assert!(def.is_transition());
    check_effect(&def).expect("compiles");
    EffectLibrary::with(Vec::new(), Vec::new()).with_transitions(vec![std::sync::Arc::new(EffectType::new(def, None))])
}

#[test]
fn shader_transition_mixes_the_two_clips() {
    use openvj_core::{Span, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(32, 32) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    set_library(wipe_library());
    let mut comp = Composition::new(32, 32, 1, 3);
    let red = comp.set_clip(0, 0, ClipSource::Image { path: "r.png".into() }).unwrap();
    let blue = comp.set_clip(0, 1, ClipSource::Image { path: "b.png".into() }).unwrap();
    e.set_media_frame(red, 1, 1, &[255, 0, 0, 255]);
    e.set_media_frame(blue, 1, 1, &[0, 0, 255, 255]);
    let clip = comp.clip_mut(0, 1).unwrap();
    clip.transition = clip.transition.with_shader("glt-TestWipe").with_length(Span::Seconds(2.0));
    assert_eq!(clip.transition.shader().map(|fx| fx.params.len()), Some(5), "progress and the tint's four channels");
    comp.trigger(0, 0, 0.0);
    comp.tick(1.0, 2.0);
    comp.trigger(0, 1, 1.0);

    // A quarter of the way: the left quarter is the incoming clip, the rest the outgoing one.
    e.render(&comp, 1.5, &inputs(1.5), None);
    let px = e.read_target(e.output());
    let (left, right) = (mean_cols(&px, 32, 0, 6), mean_cols(&px, 32, 10, 32));
    assert!(left[2] > 250.0 && left[0] < 2.0, "incoming on the left: {left:?}");
    assert!(right[0] > 250.0 && right[2] < 2.0, "outgoing on the right: {right:?}");

    // Its settings reach the shader: a tint without blue blacks out the incoming side.
    let fx = comp.clip_mut(0, 1).unwrap().transition.shader_mut().unwrap();
    fx.param_mut("glt_tint.b").unwrap().value = 0.0;
    e.render(&comp, 2.0, &inputs(2.0), None);
    let px = e.read_target(e.output());
    let (left, right) = (mean_cols(&px, 32, 0, 14), mean_cols(&px, 32, 18, 32));
    assert!(left[2] < 2.0 && left[0] < 2.0, "tinted incoming: {left:?}");
    assert!(right[0] > 250.0, "outgoing on the right: {right:?}");

    // Done: only the incoming clip, untouched by the transition.
    comp.tick(3.5, 7.0);
    e.render(&comp, 3.5, &inputs(3.5), None);
    let m = mean(&e.read_target(e.output()));
    assert!(m[2] > 250.0 && m[0] < 2.0, "only the incoming clip: {m:?}");

    // On an empty layer the clip transitions in from a transparent picture.
    let mut comp2 = comp.clone();
    comp2.clear_layer(0, 4.0);
    comp2.tick(4.0, 8.0);
    comp2.trigger(0, 1, 4.0);
    e.render(&comp2, 5.0, &inputs(5.0), None);
    let px = e.read_target(e.output());
    let (left, right) = (mean_cols(&px, 32, 0, 14), mean_cols(&px, 32, 18, 32));
    assert!(left[0] < 2.0 && right.iter().all(|c| *c < 2.0), "nothing on the right yet: {left:?} {right:?}");

    // Without its file the transition is a crossfade of the same length.
    set_library(openvj_core::EffectLibrary::builtin());
    let mut comp3 = comp.clone();
    comp3.trigger(0, 0, 6.0);
    comp3.tick(6.5, 13.0);
    comp3.trigger(0, 1, 7.0);
    e.render(&comp3, 8.0, &inputs(8.0), None);
    let m = mean(&e.read_target(e.output()));
    assert!((m[0] - 127.5).abs() < 4.0 && (m[2] - 127.5).abs() < 4.0, "half and half: {m:?}");
}

/// Audio and tempo for the fosfora tests: a beat at 120 bpm with a kick on it and every
/// band moving, so the pieces that wait for sound have something to show.
fn lively(now: f64) -> ModInputs {
    let mut i = inputs(now);
    let pulse = (1.0 - i.beat.fract() as f32).powi(4);
    let wave = |k: f32| 0.5 + 0.4 * (now as f32 * (1.0 + k) * 1.7).sin();
    i.bands = [0.3 + 0.6 * pulse, wave(1.0), wave(2.0), wave(3.0)];
    i.overall.level = 0.4 + 0.4 * pulse;
    i.overall.hits = pulse;
    i.overall.presence = 0.6;
    i.detail.bands = std::array::from_fn(|k| if k < 2 { 0.3 + 0.6 * pulse } else { wave(k as f32) });
    i.detail.kick = pulse;
    i.detail.onset = pulse;
    i.detail.flux = 0.3;
    i.detail.brightness = wave(0.5);
    i.detail.noisiness = 0.3;
    i.detail.rolloff = 0.6;
    i.detail.bandwidth = 0.5;
    i.detail.chroma = std::array::from_fn(|k| if k % 4 == 0 { 0.8 } else { 0.1 });
    i.detail.key = Some(openvj_core::MusicalKey { tonic: 9, minor: true });
    i.detail.key_confidence = 0.8;
    i
}

/// Every piece of the bundled Fosfora pack compiles on the GPU and draws. Set
/// `OPENVJ_FOSFORA_SHOTS` to a folder to save a picture of each, and `OPENVJ_FOSFORA_ONLY`
/// to a comma-separated list of names to draw only those.
#[test]
fn fosfora_pack_renders() {
    use openvj_core::{effect_folders::Scanner, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let shots = std::env::var_os("OPENVJ_FOSFORA_SHOTS").map(std::path::PathBuf::from);
    let (w, h) = if shots.is_some() { (480, 270) } else { (96, 54) };
    let Some(mut e) = engine(w, h) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/fosfora");
    let r = Scanner::new(vec![dir], check_effect).scan().unwrap();
    assert!(r.errors.is_empty(), "{:#?}", r.errors);
    assert_eq!((r.generators.len(), r.effects.len()), (54, 3), "22 shader and 32 particle generators, 3 effects");
    // Few particles: the test draws on a CPU. `OPENVJ_FOSFORA_PARTICLES` raises it for pictures.
    e.assets.particle_cap =
        std::env::var("OPENVJ_FOSFORA_PARTICLES").ok().and_then(|n| n.parse().ok()).unwrap_or(20_000);
    let lib = r.into_library();
    let only = std::env::var("OPENVJ_FOSFORA_ONLY").ok();
    let pieces: Vec<_> = lib
        .generators()
        .iter()
        .chain(lib.all())
        .filter(|t| t.def.fosfora.is_some() && only.as_ref().is_none_or(|o| o.split(',').any(|o| t.id().contains(o))))
        .cloned()
        .collect();
    set_library(lib);
    // Something with edges and colour for the three that read the picture under them.
    let mut under = Composition::new(w, h, 1, 1);
    let img = under.set_clip(0, 0, ClipSource::Image { path: "under.png".into() }).unwrap();
    // It moves: Fluvid draws nothing over a still picture.
    let picture = |shift: u32| -> Vec<u8> {
        (0..64u32)
            .flat_map(|i| {
                let (x, y) = ((i + shift) % 8, i / 8);
                if (x / 2 + y / 2) % 2 == 0 { [230, 60 + 20 * x as u8, 40, 255] } else { [20, 40, 30 * y as u8, 255] }
            })
            .collect()
    };
    e.set_media_frame(img, 8, 8, &picture(0));
    under.trigger(0, 0, 0.0);
    let mut failed = Vec::new();
    // A simulation takes a while to fill in: `OPENVJ_FOSFORA_FRAMES` draws more of it (30 a second).
    let frames = std::env::var("OPENVJ_FOSFORA_FRAMES").ok().and_then(|n| n.parse().ok());
    let frames: u32 = frames.unwrap_or(if shots.is_some() { 90 } else { 12 });
    for t in &pieces {
        let id = t.id();
        let comp = if t.is_generator() {
            let mut c = Composition::new(w, h, 1, 1);
            c.set_clip(0, 0, ClipSource::isf(id));
            c.trigger(0, 0, 0.0);
            c
        } else {
            let mut c = under.clone();
            c.layers[0].effects = vec![Effect::new(id)];
            c
        };
        let scope = e.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        for frame in 0..frames {
            let now = 0.5 + frame as f64 / 30.0;
            // Sound to draw: a 110 Hz tone and a spectrum that leans on the bass.
            let tone: Vec<f32> = (0..1600)
                .map(|i| ((now * 48_000.0 + i as f64) * 110.0 / 48_000.0 * std::f64::consts::TAU).sin() as f32 * 0.6)
                .collect();
            e.set_audio_samples(&tone, 48_000, 1.0);
            let bins: Vec<[f32; 4]> = (0..SPECTRUM_BINS)
                .map(|b| {
                    [(1.0 - b as f32 / 200.0).max(0.0) * (0.5 + 0.5 * (now as f32 * 3.0 + b as f32 * 0.1).sin()); 4]
                })
                .collect();
            e.set_spectrum(Some(&bins));
            if !t.is_generator() {
                e.set_media_frame(img, 8, 8, &picture(frame / 4));
            }
            let now_inputs = lively(now);
            e.render(&comp, now, &now_inputs, None);
        }
        let gpu_error = pollster::block_on(scope.pop());
        let px = e.read_target(e.output());
        let m = mean(&px);
        if let Some(err) = e.effect_error(id).map(str::to_owned).or(gpu_error.map(|g| g.to_string())) {
            failed.push(format!("{id}: {}", err.lines().next().unwrap_or_default()));
        } else if m.iter().sum::<f32>() < 0.5 {
            failed.push(format!("{id}: draws black"));
        }
        if let Some(dir) = &shots {
            std::fs::create_dir_all(dir).unwrap();
            image::save_buffer(dir.join(format!("{}.png", t.name())), &px, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
    set_library(openvj_core::EffectLibrary::builtin());
    assert!(failed.is_empty(), "{failed:#?}");
}

/// A fosfora overlay lets the layer under it show wherever it draws nothing.
#[test]
fn fosfora_overlays_keep_their_transparency() {
    use openvj_core::{effect_folders::Scanner, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut e) = engine(96, 54) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/fosfora");
    set_library(Scanner::new(vec![dir], check_effect).scan().unwrap().into_library());
    let mut comp = Composition::new(96, 54, 2, 1);
    let img = comp.set_clip(0, 0, ClipSource::Image { path: "red.png".into() }).unwrap();
    e.set_media_frame(img, 1, 1, &[255, 0, 0, 255]);
    comp.set_clip(1, 0, ClipSource::isf("pfx-bezel"));
    comp.trigger(0, 0, 0.0);
    comp.trigger(1, 0, 0.0);
    for frame in 0..4 {
        let now = 0.5 + frame as f64 / 30.0;
        e.render(&comp, now, &lively(now), None);
    }
    let px = e.read_target(e.output());
    // Bezel frames the picture: the middle is untouched, the whole isn't.
    let middle = &px[(27 * 96 + 48) * 4..][..4];
    assert!(middle[0] > 240 && middle[1] < 10 && middle[2] < 10, "{middle:?}");
    let m = mean(&px);
    assert!(m[1] > 0.3, "the frame is drawn over the red: {m:?}");
    set_library(openvj_core::EffectLibrary::builtin());
}

/// Build-up, drop and the zero-crossing rate reach the fosfora pieces that read them.
#[test]
fn fosfora_pieces_read_buildup_drop_and_zero_crossings() {
    use openvj_core::{effect_folders::Scanner, set_library};
    let _lock = LIBRARY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if engine(96, 54).is_none() {
        eprintln!("skipping: no GPU adapter");
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/fosfora");
    set_library(Scanner::new(vec![dir], check_effect).scan().unwrap().into_library());
    // The picture after eight frames, the last ones with `tweak` applied to the audio.
    let shot = |id: &str, tweak: &dyn Fn(&mut ModInputs)| -> Vec<u8> {
        let mut e = engine(96, 54).unwrap();
        let mut comp = Composition::new(96, 54, 1, 1);
        comp.set_clip(0, 0, ClipSource::isf(id));
        comp.trigger(0, 0, 0.0);
        for frame in 0..8 {
            let now = 0.5 + frame as f64 / 30.0;
            let tone: Vec<f32> = (0..1600)
                .map(|i| ((now * 48_000.0 + i as f64) * 110.0 / 48_000.0 * std::f64::consts::TAU).sin() as f32 * 0.6)
                .collect();
            e.set_audio_samples(&tone, 48_000, 1.0);
            let mut i = lively(now);
            if frame >= 6 {
                tweak(&mut i);
            }
            e.render(&comp, now, &i, None);
        }
        assert!(e.effect_error(id).is_none(), "{id}: {:?}", e.effect_error(id));
        e.read_target(e.output())
    };
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 2).count();
    type Tweak<'a> = &'a dyn Fn(&mut ModInputs);
    let cases: [(&str, &str, Tweak); 4] = [
        ("pfx-tessera", "drop", &|i| i.detail.drop = 1.0),
        ("pfx-fenestra", "drop", &|i| i.detail.drop = 1.0),
        ("pfx-reticle", "build-up", &|i| i.detail.buildup = 1.0),
        ("pfx-beam", "zero-crossing rate", &|i| i.detail.zcr = 0.95),
    ];
    for (id, what, tweak) in cases {
        let plain = shot(id, &|_| {});
        assert_eq!(differ(&plain, &shot(id, &|_| {})), 0, "{id} draws the same picture twice");
        let changed = differ(&plain, &shot(id, tweak));
        assert!(changed > 50, "{id} should change with {what}: {changed} values differ");
    }
    set_library(openvj_core::EffectLibrary::builtin());
}
