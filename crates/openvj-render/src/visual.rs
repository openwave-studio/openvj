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
use openvj_core::{Effect, ModInputs, RouterInput};

use crate::pool::Pool;
use crate::shapes::PoolStrip;
use crate::{Assets, Gpu, Pass, Target};

pub(crate) trait Visual: Send {
    /// Records this frame's work and returns the picture holding the result: `io.dst` when
    /// given, else a picture of its own or one leased from the pool (the caller releases
    /// it). `None` when there is nothing to show (a missing file, a shader that doesn't
    /// compile, no head to draw on); an effect's input then passes through.
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target>;
}

/// What a Visual is given for one frame.
pub(crate) struct VisualIo<'a> {
    /// The picture in: an effect's input, a transparent texel for a generator.
    pub src: &'a Target,
    /// Where the result must go, when the caller needs it in a picture of its own.
    pub dst: Option<&'a Target>,
    /// The kind, parameter values and links as the composition holds them.
    pub fx: &'a Effect,
    /// The Visual's own clock in seconds: clip time for a source, composition time for an effect.
    pub time: f64,
    pub inputs: &'a ModInputs,
    /// The tracked head in `src`, and how the picture it was found in covers `src`.
    pub head: Option<(HeadFit, [f32; 2])>,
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
    /// Pictures of layers, groups and the composition that a visual may read (see
    /// [`crate::Engine::keep_routes`]).
    pub routes: &'a HashMap<RouterInput, Target>,
    /// The composition's colour pools as textures, and which one is active.
    pub strips: &'a [PoolStrip],
    pub active_pool: usize,
}

/// A new instance of the kind of visual `fx` names.
pub(crate) fn make(fx: &Effect) -> Box<dyn Visual> {
    if fx.kind == XRAY_ID {
        Box::new(crate::xray::XrayVisual)
    } else if fx.kind == SHAPES_ID {
        Box::new(crate::shapes::ShapesVisual)
    } else {
        Box::<crate::effects::IsfVisual>::default()
    }
}
