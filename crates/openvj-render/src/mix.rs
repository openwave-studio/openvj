//! The frame: clips, layers, groups and the composition mixed into the output.

use super::*;

impl Engine {
    /// Draws a clip into `target`. `slot` tells apart the places one clip is drawn in a frame
    /// (layer, preview, thumbnail), so each keeps its own ISF feedback state.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn clip_passes(
        &mut self,
        passes: &mut Vec<Pass>,
        clip: &Clip,
        time: f64,
        inputs: &ModInputs,
        target: &Target,
        slot: u64,
    ) {
        // A generator at a lower Resolution is drawn into a smaller picture and scaled up.
        // MilkDrop sizes its own engine; thumbnails are small already.
        let small = clip.resolution.of((target.width, target.height));
        let scaled = slot != 2
            && clip.source.is_generator()
            && !matches!(clip.source, ClipSource::Milkdrop { .. })
            && small != (target.width, target.height);
        if scaled {
            let picture = self.pool.lease(&self.gpu.device, small.0, small.1, target.format);
            self.source_passes(passes, clip, time, inputs, &picture, slot);
            passes.push(Self::blend_pass(target, &picture, &picture, MODE_MIX, 1.0));
            self.pool.release(&picture);
        } else {
            self.source_passes(passes, clip, time, inputs, target, slot);
        }
    }

    /// Draws a clip's source into `target`, at `target`'s size.
    fn source_passes(
        &mut self,
        passes: &mut Vec<Pass>,
        clip: &Clip,
        time: f64,
        inputs: &ModInputs,
        target: &Target,
        slot: u64,
    ) {
        use visual::{Key, What};
        let (what, key, hdr_only) = match &clip.source {
            // ISF pipelines draw in HDR. Shapes draws into either format.
            ClipSource::Isf { generator } => (
                What::Effect(generator),
                Key::Fx(generator.uid ^ (slot << 56)),
                generator.kind != openvj_core::shapes::SHAPES_ID,
            ),
            source => (What::Clip(clip), Key::Clip(clip.id, std::mem::discriminant(source)), false),
        };
        let blank = self.gpu.blank.clone();
        // LDR targets (preview, thumbnails) get a same-size HDR stand-in and a copy.
        let dst = if target.format == HDR || !hdr_only {
            target.clone()
        } else {
            self.pool.lease(&self.gpu.device, target.width, target.height, HDR)
        };
        match self.run_visual(passes, what, key, &blank, Some(&dst), time, inputs, slot != 2, &[], None) {
            Some(out) if out.id != target.id => passes.push(Self::blend_pass(target, &out, &out, MODE_MIX, 1.0)),
            Some(_) => {}
            None => passes.push(Pass::clear(target, TRANSPARENT)),
        }
        self.pool.release(&dst);
    }

    /// Keeps a route texture for every input a playing (or previewed) Layer Router clip
    /// reads, and every one an effect or generator takes a picture from (a Shapes clip's
    /// colours, an ISF image input), and lets go of the rest.
    pub(crate) fn keep_routes(&mut self, comp: &Composition, preview: Option<ClipId>) {
        // Every chain that draws, and the sources of the clips that play.
        let mut chains: Vec<&[Effect]> = vec![&comp.effects];
        chains.extend(comp.groups.iter().map(|g| g.effects.as_slice()));
        chains.extend(comp.layers.iter().map(|l| l.effects.as_slice()));
        let mut wanted: HashSet<RouterInput> = HashSet::new();
        let ids = comp.live_clip_ids().into_iter().chain(preview);
        for clip in ids.filter_map(|id| comp.layers.iter().find_map(|l| l.clip_by_id(id))) {
            chains.push(&clip.effects);
            match &clip.source {
                ClipSource::Router { input } => {
                    wanted.insert(*input);
                }
                ClipSource::Isf { generator } => chains.push(std::slice::from_ref(generator)),
                _ => {}
            }
        }
        for link in chains.iter().flat_map(|c| c.iter()).filter(|fx| fx.enabled).flat_map(|fx| fx.links.values()) {
            if let openvj_core::Link::Router { input } = link {
                wanted.insert(*input);
            }
        }
        let size = self.size();
        self.routes.retain(|input, t| wanted.contains(input) && (t.width, t.height) == size);
        for input in wanted {
            let device = &self.gpu.device;
            self.routes.entry(input).or_insert_with(|| Target::new(device, "layer router", size.0, size.1, HDR));
        }
    }

    /// Copies an input's picture into its route, if a router reads it.
    pub(crate) fn write_route(&self, passes: &mut Vec<Pass>, input: RouterInput, src: &Target) {
        if let Some(route) = self.routes.get(&input) {
            passes.push(Self::blend_pass(route, src, src, MODE_MIX, 0.0));
        }
    }

    /// Copies a layer's or group's picture into its shared copy, if another app wants it.
    pub(crate) fn write_shared(&self, passes: &mut Vec<Pass>, what: Shared, src: &Target) {
        if let Some(shared) = self.shared.get(&what) {
            passes.push(Self::blend_pass(shared, src, src, MODE_MIX, 0.0));
        }
    }

    pub(crate) fn blend_pass(target: &Target, a: &Target, b: &Target, mode: u32, opacity: f32) -> Pass {
        let u = Uniforms { res: [target.width as f32, target.height as f32], mode, opacity, ..Default::default() };
        Pass::builtin(Some(Pipeline::Blend), target, TRANSPARENT, u, Some(a.view.clone()), Some(b.view.clone()))
    }

    /// A blend into the composition, whose base is opaque (it starts as black).
    pub(crate) fn comp_blend_pass(target: &Target, a: &Target, b: &Target, mode: u32, opacity: f32) -> Pass {
        let u = Uniforms {
            res: [target.width as f32, target.height as f32],
            mode,
            opacity,
            opaque_base: 1.0,
            ..Default::default()
        };
        Pass::builtin(Some(Pipeline::Blend), target, TRANSPARENT, u, Some(a.view.clone()), Some(b.view.clone()))
    }

    /// Records one frame of the visual `what` names: the instance `key`, made on first use and
    /// kept while it is used every frame. See [`visual::Visual::record`] for the result.
    /// `pictures` are more pictures in, by name, and `progress` a transition's progress
    /// (see [`visual::VisualIo`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_visual(
        &mut self,
        passes: &mut Vec<Pass>,
        what: visual::What<'_>,
        key: visual::Key,
        src: &Target,
        dst: Option<&Target>,
        time: f64,
        inputs: &ModInputs,
        full: bool,
        pictures: &[(&str, &Target)],
        progress: Option<f32>,
    ) -> Option<Target> {
        self.fx_seen.insert(key);
        let visual = self.instances.entry(key).or_insert_with(|| visual::make(what));
        let mut cx = visual::FrameCx {
            gpu: &self.gpu,
            assets: &mut self.assets,
            pool: &mut self.pool,
            passes,
            spectrum: &self.spectrum_view,
            shadertoy_audio: &self.shadertoy_audio_view,
            isf_audio: &self.isf_audio,
            routes: &self.routes,
            strips: &self.pool_strips,
            active_pool: self.active_pool,
            media: &self.media,
            pcm: &self.pcm,
            pcm_rate: self.pcm_rate,
            pcm_gain: self.pcm_gain,
            now: self.now,
            frame_no: self.frame_no,
            size: (self.targets.output.width, self.targets.output.height),
        };
        let head = self.head_now;
        visual.record(&mut cx, &visual::VisualIo { src, dst, pictures, progress, what, time, inputs, head, full })
    }

    /// Mixes `from` and `to` into `dst` with a shader transition at `progress`: the two are
    /// handed in as `startImage` and `endImage`. Without a transition, or when its file is
    /// missing or doesn't compile, they crossfade.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn transition_passes(
        &mut self,
        passes: &mut Vec<Pass>,
        transition: Option<&Effect>,
        layer: usize,
        from: &Target,
        to: &Target,
        dst: &Target,
        progress: f32,
        now: f64,
        inputs: &ModInputs,
    ) {
        use openvj_core::gl_transition::{END_IMAGE, START_IMAGE};
        let out = transition.and_then(|fx| {
            // One instance per layer, so a copied clip's transition can run on two at once.
            let key = visual::Key::Fx(fx.uid ^ ((layer as u64 + 1) << 40));
            let pictures = [(START_IMAGE, from), (END_IMAGE, to)];
            let what = visual::What::Effect(fx);
            self.run_visual(passes, what, key, from, Some(dst), now, inputs, true, &pictures, Some(progress))
        });
        match out {
            Some(out) if out.id == dst.id => {}
            Some(out) => {
                passes.push(Self::blend_pass(dst, &out, &out, MODE_MIX, 0.0));
                self.pool.release(&out);
            }
            None => passes.push(Self::blend_pass(dst, from, to, MODE_MIX, progress)),
        }
    }

    /// Runs `src` through the enabled effects of a chain and returns the target holding the
    /// result. Effects that are missing or don't compile pass their input through.
    ///
    /// The chain takes over `src`: if it was leased from the pool it is released once an
    /// effect has read it. The result may be leased too; the caller releases it once its
    /// own pass has read it ([`pool::Pool::release`] ignores pictures that aren't leased).
    pub(crate) fn effect_chain(
        &mut self,
        passes: &mut Vec<Pass>,
        mut src: Target,
        chain: &[Effect],
        now: f64,
        inputs: &ModInputs,
    ) -> Target {
        for fx in chain.iter().filter(|fx| fx.enabled) {
            let out = self.run_visual(
                passes,
                visual::What::Effect(fx),
                visual::Key::Fx(fx.uid),
                &src,
                None,
                now,
                inputs,
                true,
                &[],
                None,
            );
            let Some(out) = out else { continue };
            let mix = fx.mix.eval(inputs);
            let next = if mix >= 0.999 {
                out
            } else {
                let dst = self.pool.lease(&self.gpu.device, src.width, src.height, HDR);
                passes.push(Self::blend_pass(&dst, &src, &out, MODE_MIX, mix));
                self.pool.release(&out);
                dst
            };
            if next.id != src.id {
                self.pool.release(&src);
            }
            src = next;
        }
        src
    }

    /// Draws a clip into `target` through its Transform and effects, and copies the result
    /// into the preview when it is the previewed clip. `slot` is as for `clip_passes`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_clip(
        &mut self,
        passes: &mut Vec<Pass>,
        t: &Targets,
        clip: &Clip,
        time: f64,
        target: &Target,
        now: f64,
        inputs: &ModInputs,
        preview: Option<ClipId>,
        slot: u64,
    ) {
        self.clip_passes(passes, clip, time, inputs, target, slot);
        if clip_has_fx(clip) {
            self.heads_of(Some(clip.id), target);
            let mut src = target.clone();
            if !clip.transform.is_noop() {
                src = self.effect_chain(passes, src, std::slice::from_ref(&clip.transform), now, inputs);
            }
            src = self.effect_chain(passes, src, &clip.effects, now, inputs);
            self.heads_of(None, target);
            if src.id != target.id {
                passes.push(Self::blend_pass(target, &src, &src, MODE_MIX, 0.0));
                self.pool.release(&src);
            }
        }
        if preview == Some(clip.id) && !self.previewed {
            passes.push(Self::blend_pass(&t.preview, target, target, MODE_MIX, 0.0));
            self.previewed = true;
        }
    }

    /// Draws a layer's media overlay over `src`, through its colour look, and returns the
    /// leased picture holding the result. Takes over `src`, as an effect chain does.
    pub(crate) fn draw_overlay(
        &mut self,
        passes: &mut Vec<Pass>,
        t: &Targets,
        ov: &openvj_core::MediaOverlay,
        src: Target,
        now: f64,
        inputs: &ModInputs,
    ) -> Target {
        let Some(m) = self.media.get(&ov.clip.id) else { return src };
        let (mode, crop, view, chroma, size) = (m.mode, m.crop, m.view.clone(), m.chroma.clone(), (m.width, m.height));
        let (w, h) = (t.comp[0].width, t.comp[0].height);
        let target = &self.pool.lease(&self.gpu.device, w, h, HDR);
        let u = Uniforms {
            res: [target.width as f32, target.height as f32],
            uv_scale: ov.uv_scale(cover_scale(size.0, size.1, target.width, target.height), ov.scale.eval(inputs)),
            mode,
            crop,
            ..Default::default()
        };
        passes.push(Pass::builtin(Some(Pipeline::Media), target, TRANSPARENT, u, Some(view), chroma));
        let mut top = target.clone();
        if !ov.look.is_noop() {
            top = self.effect_chain(passes, top, std::slice::from_ref(&ov.look), now, inputs);
        }
        let dst = self.pool.lease(&self.gpu.device, w, h, HDR);
        passes.push(Self::blend_pass(&dst, &src, &top, ov.blend.shader_id(), ov.amount.eval(inputs).clamp(0.0, 1.0)));
        self.pool.release(&top);
        self.pool.release(&src);
        dst
    }

    /// Runs a finished group mix through the group's effects and blends it into the
    /// composition. Returns the composition's new ping-pong slot.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn close_group(
        &mut self,
        passes: &mut Vec<Pass>,
        t: &Targets,
        comp: &Composition,
        group: usize,
        slot: usize,
        cur: usize,
        now: f64,
        inputs: &ModInputs,
    ) -> usize {
        let Some(g) = comp.groups.get(group) else { return cur };
        let src = self.effect_chain(passes, t.group[slot].clone(), &g.effects, now, inputs);
        self.write_route(passes, RouterInput::Group(group), &src);
        self.write_shared(passes, Shared::Group(group), &src);
        passes.push(Self::comp_blend_pass(
            &t.comp[1 - cur],
            &t.comp[cur],
            &src,
            g.blend.shader_id(),
            g.opacity_value(inputs),
        ));
        self.pool.release(&src);
        1 - cur
    }

    /// Renders one frame.
    ///
    /// * `now`: composition clock in seconds (the same clock used to trigger clips).
    /// * `inputs`: beat position and audio levels that drive modulated parameters.
    /// * `preview`: a clip to render on its own into [`Engine::preview`].
    ///
    /// Every generator and live input clip in `comp` also refreshes its live thumbnail,
    /// at most every [`THUMB_INTERVAL`] (and right away when one is new).
    pub fn render(&mut self, comp: &Composition, now: f64, inputs: &ModInputs, preview: Option<ClipId>) {
        // An auditioned library item takes the Preview from the selected clip.
        let preview = if self.audition.is_some() { None } else { preview };
        self.show_pools(&comp.colours);
        let thumbs_before = self.thumbs.len();
        for clip in comp.all_clips() {
            if clip.source.is_generator() || clip.source.is_live() {
                self.thumb(clip.id);
            }
        }
        let refresh_thumbs =
            self.thumbs.len() != thumbs_before || self.thumbs_at.is_none_or(|t| now < t || now - t >= THUMB_INTERVAL);
        if refresh_thumbs {
            self.thumbs_at = Some(now);
        }

        let t = self.targets.clone();
        self.fx_seen.clear();
        self.frame_no += 1;
        self.now = now;
        let beat = inputs.beat;
        let mut passes = vec![Pass::clear(&t.comp[0], wgpu::Color::BLACK)];
        self.keep_routes(comp, preview);
        // A shared layer or group that doesn't draw this frame is sent transparent.
        for (what, shared) in &self.shared {
            if *what != Shared::Output {
                passes.push(Pass::clear(shared, TRANSPARENT));
            }
        }
        self.previewed = false;
        let mut cur = 0;
        // The group being mixed (index, ping-pong slot), if any. A group's layers are mixed
        // on their own, from transparent, then blended into the composition as one.
        let mut open: Option<(usize, usize)> = None;
        // Layers that drew this frame; routes from the others are cleared below.
        let mut drawn = HashSet::new();
        for (layer_index, layer) in comp.visible_layers() {
            let Some(frame) = layer.frame(now, beat) else { continue };
            drawn.insert(layer_index);
            if open.map(|(g, _)| g) != layer.group {
                if let Some((g, slot)) = open.take() {
                    cur = self.close_group(&mut passes, &t, comp, g, slot, cur, now, inputs);
                }
                if let Some(g) = layer.group {
                    passes.push(Pass::clear(&t.group[0], TRANSPARENT));
                    open = Some((g, 0));
                }
            }
            let layer_opacity = comp.layer_opacity(layer, inputs);
            // Clip modulation that restarts on launch counts from each clip's own launch.
            let inc_inputs = ModInputs { launch_beat: frame.launch_beats.0, ..*inputs };
            let out_inputs = ModInputs { launch_beat: frame.launch_beats.1, ..*inputs };
            // A transition that isn't a crossfade shows one clip at a time, each with its weight.
            let (incoming, outgoing) = match (frame.incoming, frame.outgoing) {
                (Some(_), Some(_)) if !frame.crossfade && frame.weights.0 <= 0.0 => (frame.incoming, None),
                (Some(_), Some(_)) if !frame.crossfade => (None, frame.outgoing),
                pair => pair,
            };
            let (src, opacity) = match (incoming, outgoing) {
                // A shader transition mixes the two clips itself; a clip coming in on an
                // empty layer transitions from a transparent picture.
                (Some((inc, inc_t)), out) if frame.shader.is_some() && frame.crossfade && frame.mix < 1.0 => {
                    let from = match out {
                        Some((out, out_t)) => {
                            self.draw_clip(&mut passes, &t, out, out_t, &t.clip_a, now, &out_inputs, preview, 0);
                            t.clip_a.clone()
                        }
                        None => self.gpu.blank.clone(),
                    };
                    self.draw_clip(&mut passes, &t, inc, inc_t, &t.clip_b, now, &inc_inputs, preview, 0);
                    self.transition_passes(
                        &mut passes,
                        frame.shader,
                        layer_index,
                        &from,
                        &t.clip_b,
                        &t.layer_mix,
                        frame.mix,
                        now,
                        &inc_inputs,
                    );
                    let gain = frame.gains.1 + (frame.gains.0 - frame.gains.1) * frame.mix;
                    (&t.layer_mix, layer_opacity * gain)
                }
                (Some((clip, time)), None) => {
                    self.draw_clip(&mut passes, &t, clip, time, &t.clip_a, now, &inc_inputs, preview, 0);
                    (&t.clip_a, layer_opacity * frame.weights.1 * frame.gains.0)
                }
                (None, Some((clip, time))) => {
                    self.draw_clip(&mut passes, &t, clip, time, &t.clip_a, now, &out_inputs, preview, 0);
                    (&t.clip_a, layer_opacity * frame.weights.0 * frame.gains.1)
                }
                (Some((inc, inc_t)), Some((out, out_t))) => {
                    self.draw_clip(&mut passes, &t, out, out_t, &t.clip_a, now, &out_inputs, preview, 0);
                    self.draw_clip(&mut passes, &t, inc, inc_t, &t.clip_b, now, &inc_inputs, preview, 0);
                    passes.push(Self::blend_pass(&t.layer_mix, &t.clip_a, &t.clip_b, MODE_MIX, frame.mix));
                    let gain = frame.gains.1 + (frame.gains.0 - frame.gains.1) * frame.mix;
                    (&t.layer_mix, layer_opacity * gain)
                }
                (None, None) => continue,
            };
            let mut src = src.clone();
            if !layer.transform.is_noop() {
                src = self.effect_chain(&mut passes, src, std::slice::from_ref(&layer.transform), now, inputs);
            }
            // A layer's X-Ray follows the head of the clip it is showing.
            let showing = incoming.or(outgoing).map(|(clip, _)| clip.id);
            self.heads_of(showing, &t.clip_a);
            let mut src = self.effect_chain(&mut passes, src, &layer.effects, now, inputs);
            self.heads_of(None, &t.clip_a);
            if let Some(ov) = layer.overlay.as_ref().filter(|o| o.visible()) {
                src = self.draw_overlay(&mut passes, &t, ov, src, now, inputs);
            }
            // META (Synthesis): one pass, only when something is set.
            if !layer.look.is_noop() {
                src = self.effect_chain(&mut passes, src, std::slice::from_ref(&layer.look), now, inputs);
            }
            let src = &src;
            self.write_route(&mut passes, RouterInput::Layer(layer_index), src);
            self.write_shared(&mut passes, Shared::Layer(layer_index), src);
            let mode = layer.blend.shader_id();
            match &mut open {
                Some((_, slot)) => {
                    passes.push(Self::blend_pass(&t.group[1 - *slot], &t.group[*slot], src, mode, opacity));
                    *slot = 1 - *slot;
                }
                None => {
                    passes.push(Self::comp_blend_pass(&t.comp[1 - cur], &t.comp[cur], src, mode, opacity));
                    cur = 1 - cur;
                }
            }
            self.pool.release(src);
        }
        if let Some((g, slot)) = open {
            cur = self.close_group(&mut passes, &t, comp, g, slot, cur, now, inputs);
        }
        for (input, route) in &self.routes {
            if matches!(input, RouterInput::Layer(l) if !drawn.contains(l)) {
                passes.push(Pass::clear(route, TRANSPARENT));
            }
        }
        let mixed = self.effect_chain(&mut passes, t.comp[cur].clone(), &comp.effects, now, inputs);
        self.write_route(&mut passes, RouterInput::Composition, &mixed);
        passes.push(Self::blend_pass(&t.output, &mixed, &mixed, MODE_MASTER, comp.master_value(inputs)));
        self.pool.release(&mixed);
        self.write_shared(&mut passes, Shared::Output, &t.output);
        // A clip that is on screen was copied into the preview, with its effects, as it was
        // drawn. Any other previewed clip is drawn here, through its own effects.
        if let Some((clip, started)) = self.audition.take() {
            let started = started.unwrap_or(now);
            let time = (now - started).max(0.0) * clip.speed as f64;
            self.draw_clip(&mut passes, &t, &clip, time, &t.clip_a, now, inputs, None, 1);
            passes.push(Self::blend_pass(&t.preview, &t.clip_a, &t.clip_a, MODE_MIX, 0.0));
            self.audition = Some((clip, Some(started)));
        } else if !self.previewed {
            match preview.and_then(|id| comp.find_clip(id)).and_then(|(l, c)| comp.clip(l, c)) {
                Some(clip) => {
                    let time = clip_time(comp, clip, now, inputs.beat);
                    if clip_has_fx(clip) {
                        self.draw_clip(&mut passes, &t, clip, time, &t.clip_a, now, inputs, None, 1);
                        passes.push(Self::blend_pass(&t.preview, &t.clip_a, &t.clip_a, MODE_MIX, 0.0));
                    } else {
                        self.clip_passes(&mut passes, clip, time, inputs, &t.preview, 1);
                    }
                }
                None => passes.push(Pass::clear(&t.preview, wgpu::Color::BLACK)),
            }
        }
        let thumbnail_done = self.thumbnail_step(&mut passes, &t);
        for clip in comp.all_clips().filter(|_| refresh_thumbs) {
            if let Some(thumb) = self.thumbs.get(&clip.id).cloned() {
                let time = clip_time(comp, clip, now, inputs.beat);
                self.clip_passes(&mut passes, clip, time, inputs, &thumb, 2);
            }
        }
        // Effects and generators that didn't run this frame lose their feedback buffers.
        let seen = std::mem::take(&mut self.fx_seen);
        // A visual with an owner (a MilkDrop engine) lives as long as its clip plays it.
        let job = self.thumbnails.job_clip();
        let audition = self.audition.as_ref().map(|(c, _)| c.id);
        self.instances.retain(|key, v| {
            seen.contains(key)
                || v.owner().is_some_and(|id| {
                    Some(id) == job
                        || Some(id) == audition
                        || comp.find_clip(id).and_then(|(l, c)| comp.clip(l, c)).is_some_and(
                            |c| matches!(key, visual::Key::Clip(_, d) if *d == std::mem::discriminant(&c.source)),
                        )
                })
        });
        self.pcm.clear();

        self.submit(passes);
        if let Some(key) = thumbnail_done {
            self.thumbnail_readback(key);
        }
    }
}

/// Local time of a clip: its playing position if it's live on its layer, otherwise
/// free-running from the start of the composition clock.
/// Whether a clip's Transform or effects change what it draws.
pub(crate) fn clip_has_fx(clip: &Clip) -> bool {
    !clip.transform.is_noop() || clip.effects.iter().any(|fx| fx.enabled)
}

pub(crate) fn clip_time(comp: &Composition, clip: &Clip, now: f64, beat: f64) -> f64 {
    match comp.layers.iter().find_map(|l| l.active.filter(|p| p.clip_id == clip.id)) {
        Some(p) => p.time(clip, now, beat).secs,
        None => clip.time_at(now, beat).secs,
    }
}

/// UV scale that makes a `sw`×`sh` source cover a `tw`×`th` target, cropping the excess.
pub(crate) fn cover_scale(sw: u32, sh: u32, tw: u32, th: u32) -> [f32; 2] {
    let src = sw as f32 / sh as f32;
    let dst = tw as f32 / th as f32;
    if src > dst { [dst / src, 1.0] } else { [1.0, src / dst] }
}
