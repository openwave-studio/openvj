# Design

## The Visual interface

```rust
/// One use of a kind of visual (one effect in one chain, one clip's generator), kept by
/// the engine between frames.
pub trait Visual: Send {
    /// Records this frame's work and returns the picture holding the result, or `None`
    /// when there is nothing to show (an effect's input then passes through).
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target>;
}

pub struct VisualIo<'a> {
    pub src: &'a Target,          // an effect's input; a transparent texel for a generator
    pub dst: Option<&'a Target>,  // where the result must go, when the caller needs that
    pub what: What<'a>,           // an Effect (effect or ISF generator) or a Clip (any other source)
    pub time: f64,                // clip time for a source, composition time for an effect
    pub inputs: &'a ModInputs,
    pub head: Option<(HeadFit, [f32; 2])>, // the first signal: the tracked head in `src`
}

pub struct FrameCx<'a> {
    pub gpu: &'a Gpu,             // device, queue, samplers, the shared shader module
    pub assets: &'a mut Assets,   // compiled effects, imported images, meshes
    pub pool: &'a mut Pool,       // pictures leased while the frame is recorded
    pub passes: &'a mut Vec<Pass>, // the frame's ordered steps
    pub spectrum: &'a wgpu::TextureView,
    pub shadertoy_audio: &'a wgpu::TextureView,
}
```

A Visual never sees `App`, Slint, the `Composition` or another Visual. What it needs arrives as data. That is what makes the engine `Send` and lets the output thread own it later.

The core describes what to draw as it does today (`ClipSource`, `Effect`); nothing in saved files changes. openvj-render maps each to a kind through a registry of factories: ISF file, built-in generator, media, Layer Router, MilkDrop preset, Shapes, X-ray. A later kind (fosfora effect, particle system) adds one module and one registry line and doesn't touch the mixer.

## Instances

`HashMap<InstanceKey, Instance>` replaces `fx_state`, `milk` and the per-kind maps. The key is what it is now: the effect's uid, mixed with the slot (output, preview, thumbnail) for sources. An instance is dropped when it wasn't used in a frame, as feedback buffers are today, or when its type's version changes (a file was edited). MilkDrop keeps its two-second hold by saying so through the instance.

## Steps

The recorder holds an ordered list of steps, encoded into one command buffer and submitted once, as now.

- **Fullscreen**: today's `Pass`. Uniforms for all of them are still written in one buffer upload, so the common path costs what it costs today.
- **Custom**: a closure given the encoder. It may open render passes with a depth attachment (X-ray, 3D) or compute passes (particles). This is today's `Draw::Milk`, made general.

Ordering is by position in the list. A Visual that reads a picture written earlier in the frame just records after it.

## Picture pool

`Pool::lease(width, height, format) -> Target` hands out pictures for the frame and takes them back when the frame is recorded. It replaces `Targets::fx`, `overlay_targets` and `hdr_stand_ins`. Effect chains ask for a free picture instead of searching three scratch targets, which also removes the aliasing rules around them. Pictures that must survive the frame (feedback buffers, Layer Router routes, thumbnails, the output) are owned, not leased.

A pool sized by what is in use makes per-clip resolution cheap: a Half-resolution generator leases a half-size picture and the blend that follows samples it up.

## Threads

`Rc<CompiledEffect>` becomes `Arc`, and `Engine` gets a compile-time `Send` check. `Engine::render` keeps its signature: a `Composition`, `ModInputs` and the preview clip. Thumbnail and Syphon readbacks are already polled; `read_target` stays blocking and is documented as tests-only.

## What stays the same

Blend modes, the crossfader, groups, the Layer Router's one-frame feedback, the preview and thumbnail paths, output mapping. The mixer code moves to `mix.rs` but keeps its order of operations. `last_pass_count` and every existing render test are the guard.

## Alternatives considered

- **A full render graph** (declare resources and passes, let a scheduler order and alias them). More general, but the mixer's order is already fixed by the composition, and a scheduler would be a second large change at once. The recorder can grow into one if Visuals ever need reordering.
- **Adopt fosfora's engine** as the renderer. It is built around one effect per layer with its own compositor; openVJ's clips, groups, routers and Resolume model don't fit it. Its effects come in as a Visual kind instead.
- **Keep adding draw kinds.** Works for one more kind, not for five, and leaves the engine tied to the UI thread.
