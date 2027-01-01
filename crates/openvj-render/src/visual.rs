//! The Visual interface: one shape for everything that makes or changes a picture.
//!
//! A [`Visual`] is one use of a kind of visual (one effect in one chain, one clip's
//! generator). The engine keeps it between frames, so it owns whatever must survive a frame
//! (feedback buffers, a frame counter). Each frame it is handed its pictures and values in a
//! [`VisualIo`] and records its GPU work through a [`FrameCx`]: fullscreen passes, or custom
//! steps with their own render or compute passes.
//!
//! A Visual never sees the engine, the composition or another Visual. What it needs arrives
//! as data, which is what lets the engine move to another thread and a new kind be added
//! without touching the mixer: write the Visual and add a line to [`make`].

use std::collections::HashMap;

use openvj_core::shapes::SHAPES_ID;
use openvj_core::xray::{HeadFit, XRAY_ID};
use openvj_core::{Clip, ClipId, ClipSource, Effect, ModInputs, RouterInput};

use crate::pool::Pool;
use crate::shapes::PoolStrip;
use crate::{Assets, Gpu, MediaTexture, Pass, Target};

pub(crate) trait Visual: Send {
    /// Records this frame's work and returns the picture holding the result: `io.dst` when
    /// given, else a picture of its own or one leased from the pool (the caller releases
    /// it). `None` when there is nothing to show (a missing file, a shader that doesn't
    /// compile, no head to draw on); an effect's input then passes through.
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target>;

    /// The clip this instance should outlive its frames for: it is kept while that clip
    /// still has this kind of source, drawn or not. Others are dropped once a frame goes
    /// by without them.
    fn owner(&self) -> Option<ClipId> {
        None
    }

    /// Why it can't draw, to show the user.
    fn error(&self) -> Option<&str> {
        None
    }
}

/// What a Visual is given for one frame.
pub(crate) struct VisualIo<'a> {
    /// The picture in: an effect's input, a transparent texel for a generator.
    pub src: &'a Target,
    /// More pictures in, by the name the visual reads them under (an ISF image input): a
    /// transition's `startImage` and `endImage`. A named picture nobody hands in reads
    /// transparent.
    pub pictures: &'a [(&'a str, &'a Target)],
    /// How far a transition has got, 0 to 1. It drives the visual's `progress` input.
    pub progress: Option<f32>,
    /// Where the result must go, when the caller needs it in a picture of its own.
    pub dst: Option<&'a Target>,
    /// What to draw, as the composition holds it.
    pub what: What<'a>,
    /// The Visual's own clock in seconds: clip time for a source, composition time for an effect.
    pub time: f64,
    pub inputs: &'a ModInputs,
    /// The tracked head in `src`, and how the picture it was found in covers `src`.
    pub head: Option<(HeadFit, [f32; 2])>,
    /// Whether the picture is for a layer or the preview rather than a thumbnail.
    pub full: bool,
}

/// What a Visual draws: an effect or ISF generator (kind, parameter values, links), or a
/// clip whose source isn't one (a built-in generator, media, a Layer Router, MilkDrop).
#[derive(Clone, Copy)]
pub(crate) enum What<'a> {
    Effect(&'a Effect),
    Clip(&'a Clip),
}

impl<'a> VisualIo<'a> {
    pub fn fx(&self) -> Option<&'a Effect> {
        match self.what {
            What::Effect(fx) => Some(fx),
            What::Clip(_) => None,
        }
    }

    pub fn clip(&self) -> Option<&'a Clip> {
        match self.what {
            What::Clip(clip) => Some(clip),
            What::Effect(_) => None,
        }
    }
}

/// Names an instance in the engine's store.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    /// An effect's uid; for a clip's ISF generator, mixed with the slot it draws for
    /// (layer, preview, thumbnail), so each keeps its own feedback.
    Fx(u64),
    /// A clip's source that isn't an ISF file, and the kind of source it was made for.
    Clip(ClipId, std::mem::Discriminant<ClipSource>),
}

/// What a Visual records with.
pub(crate) struct FrameCx<'a> {
    pub gpu: &'a Gpu,
    /// Compiled shaders, loaded images and meshes, shared by every Visual of a kind.
    pub assets: &'a mut Assets,
    pub pool: &'a mut Pool,
    /// The frame's steps, in the order they will run.
    pub passes: &'a mut Vec<Pass>,
    /// This frame's audio as textures (see [`crate::Engine::set_spectrum`]).
    pub spectrum: &'a wgpu::TextureView,
    pub shadertoy_audio: &'a wgpu::TextureView,
    pub isf_audio: &'a crate::effects::IsfAudio,
    /// Pictures of layers, groups and the composition that a visual may read (see
    /// [`crate::Engine::keep_routes`]).
    pub routes: &'a HashMap<RouterInput, Target>,
    /// The composition's colour pools as textures, and which one is active.
    pub strips: &'a [PoolStrip],
    pub active_pool: usize,
    /// Uploaded frames of files and live inputs, by clip.
    pub media: &'a HashMap<ClipId, MediaTexture>,
    /// This frame's sound: mono samples, their rate and the Reactivity gain.
    pub pcm: &'a [f32],
    pub pcm_rate: u32,
    pub pcm_gain: f32,
    /// The composition clock, the frame's number and the composition's size.
    pub now: f64,
    pub frame_no: u64,
    pub size: (u32, u32),
}

/// A new instance of the kind of visual `what` names.
pub(crate) fn make(what: What<'_>) -> Box<dyn Visual> {
    match what {
        What::Effect(fx) if fx.kind == XRAY_ID => Box::new(crate::xray::XrayVisual),
        What::Effect(fx) if fx.kind == SHAPES_ID => Box::new(crate::shapes::ShapesVisual),
        What::Effect(fx) if fx.ty().is_some_and(|t| t.def.fosfora.is_some()) => {
            Box::<crate::fosfora::FosforaVisual>::default()
        }
        What::Effect(_) => Box::<crate::effects::IsfVisual>::default(),
        What::Clip(clip) => match clip.source {
            ClipSource::Router { .. } => Box::new(crate::media::RouterVisual),
            ClipSource::Milkdrop { .. } => Box::new(crate::milkdrop::MilkVisual::new(clip.id)),
            _ => Box::new(crate::media::ClipVisual),
        },
    }
}
