use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::playback::position;
use crate::{
    Autopilot, ClipTime, DEFAULT_CLIP_SECS, Effect, GeneratorKind, MidiMap, ModInputs, Modulation, PARAM_COUNT,
    PlayMode, Resolution, Span, TransitionStyle, TriggerStyle,
};

/// File extensions treated as still images.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];
/// File extensions treated as video (decoded by FFmpeg).
/// The clip parameter holding a MilkDrop clip's Sensitivity: 0..1, shown as 0..200 %,
/// default 0.5 (100 %, the preset as written).
pub const MILK_SENSITIVITY: usize = 0;

pub const VIDEO_EXTENSIONS: &[&str] = &["mov", "mp4", "m4v", "mkv", "webm", "avi", "mxf", "mpg", "mpeg"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ClipId(pub u64);

/// How a layer or group is mixed over what is below it. Names follow Resolume's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Add,
    Screen,
    Multiply,
    Overlay,
    Difference,
    Lighten,
    Darken,
    Subtract,
    SoftLight,
    HardLight,
    Dodge,
    Burn,
    Exclusion,
    /// Dark parts of the layer turn transparent.
    LumaKey,
    /// The layer's brightness decides how much of what is below shows (black hides it).
    Mask,
    MaskInverted,
    /// What is below shows only where the layer is opaque.
    Stencil,
    /// What is below is cut out where the layer is opaque.
    Silhouette,
}

/// The menu sections blend modes are listed under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendGroup {
    Mix,
    Light,
    Key,
}

impl BlendGroup {
    pub fn name(self) -> &'static str {
        match self {
            BlendGroup::Mix => "Mix",
            BlendGroup::Light => "Light",
            BlendGroup::Key => "Key",
        }
    }
}

impl BlendMode {
    /// Every mode, in menu order (grouped by [`BlendMode::group`]).
    pub const ALL: [BlendMode; 19] = [
        BlendMode::Normal,
        BlendMode::Add,
        BlendMode::Subtract,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Lighten,
        BlendMode::Darken,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Overlay,
        BlendMode::SoftLight,
        BlendMode::HardLight,
        BlendMode::Dodge,
        BlendMode::Burn,
        BlendMode::LumaKey,
        BlendMode::Mask,
        BlendMode::MaskInverted,
        BlendMode::Stencil,
        BlendMode::Silhouette,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BlendMode::Normal => "Normal",
            BlendMode::Add => "Add",
            BlendMode::Screen => "Screen",
            BlendMode::Multiply => "Multiply",
            BlendMode::Overlay => "Overlay",
            BlendMode::Difference => "Difference",
            BlendMode::Lighten => "Lighten",
            BlendMode::Darken => "Darken",
            BlendMode::Subtract => "Subtract",
            BlendMode::SoftLight => "Soft Light",
            BlendMode::HardLight => "Hard Light",
            BlendMode::Dodge => "Dodge",
            BlendMode::Burn => "Burn",
            BlendMode::Exclusion => "Exclusion",
            BlendMode::LumaKey => "Luma Key",
            BlendMode::Mask => "Mask",
            BlendMode::MaskInverted => "Mask Inverted",
            BlendMode::Stencil => "Stencil",
            BlendMode::Silhouette => "Silhouette",
        }
    }

    pub fn group(self) -> BlendGroup {
        match self {
            BlendMode::Overlay | BlendMode::SoftLight | BlendMode::HardLight | BlendMode::Dodge | BlendMode::Burn => {
                BlendGroup::Light
            }
            BlendMode::LumaKey
            | BlendMode::Mask
            | BlendMode::MaskInverted
            | BlendMode::Stencil
            | BlendMode::Silhouette => BlendGroup::Key,
            _ => BlendGroup::Mix,
        }
    }

    /// The section heading shown above this mode in the menu: the group's name on the
    /// first mode of each group, empty otherwise.
    pub fn menu_heading(self) -> &'static str {
        let i = self.index();
        if i == 0 || Self::ALL[i - 1].group() != self.group() { self.group().name() } else { "" }
    }

    /// Index the WGSL blend shader switches on. Must match `fs_blend`; stable, unlike menu order.
    pub fn shader_id(self) -> u32 {
        match self {
            BlendMode::Normal => 0,
            BlendMode::Add => 1,
            BlendMode::Screen => 2,
            BlendMode::Multiply => 3,
            BlendMode::Overlay => 4,
            BlendMode::Difference => 5,
            BlendMode::Lighten => 6,
            BlendMode::Darken => 7,
            BlendMode::Subtract => 8,
            BlendMode::SoftLight => 9,
            BlendMode::HardLight => 10,
            BlendMode::Dodge => 11,
            BlendMode::Burn => 12,
            BlendMode::Exclusion => 13,
            BlendMode::LumaKey => 14,
            BlendMode::Mask => 15,
            BlendMode::MaskInverted => 16,
            BlendMode::Stencil => 17,
            BlendMode::Silhouette => 18,
        }
    }

    /// Position in [`BlendMode::ALL`] (the menu).
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap()
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClipSource {
    Generator {
        kind: GeneratorKind,
    },
    /// An ISF generator file (bundled or from an effects folder), with its parameter values
    /// saved by name. Its `kind` is the generator's id.
    Isf {
        generator: Effect,
    },
    /// A MilkDrop preset, by its id in the [MilkDrop library](crate::milkdrop): its path
    /// inside a MilkDrop folder, or the full path of a file elsewhere.
    Milkdrop {
        preset: String,
    },
    Image {
        path: PathBuf,
    },
    Video {
        path: PathBuf,
    },
    /// A camera or capture device (webcam, capture card, OBS Virtual Camera), found by name.
    Camera {
        device: String,
        /// The OS's unique device id (AVFoundation `uniqueID` on macOS), when known. Used to
        /// tell apart two devices with the same name; the name wins if the id has changed.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        device_id: String,
    },
    /// A Syphon server on macOS, as Syphon names it: the app publishing it, plus the
    /// server's own name (often empty, or the same as the app).
    Syphon {
        app: String,
        #[serde(default)]
        server: String,
    },
    /// Another layer's, a group's or the whole composition's picture, like Resolume's Layer
    /// Router and Group Router. An input drawn later in the frame (above this clip's layer,
    /// or the composition) shows its previous frame, which makes feedback.
    Router {
        input: RouterInput,
    },
}

/// What a [`ClipSource::Router`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouterInput {
    /// A layer by index in [`Composition::layers`] (0 is the bottom one).
    Layer(usize),
    /// A layer group by index in [`Composition::groups`].
    Group(usize),
    /// The mix of all layers, after the composition's effects and before the master.
    Composition,
}

impl RouterInput {
    /// Every input a composition offers, in menu order: Composition, then groups, then
    /// layers from the top down (as the grid shows them).
    pub fn all(comp: &Composition) -> Vec<RouterInput> {
        let mut all = vec![RouterInput::Composition];
        all.extend((0..comp.groups.len()).map(RouterInput::Group));
        all.extend((0..comp.layers.len()).rev().map(RouterInput::Layer));
        all
    }

    pub fn label(self, comp: &Composition) -> String {
        match self {
            RouterInput::Composition => "Composition".into(),
            RouterInput::Group(g) => comp.groups.get(g).map_or_else(|| format!("Group {}", g + 1), |g| g.name.clone()),
            RouterInput::Layer(l) => comp.layers.get(l).map_or_else(|| format!("Layer {}", l + 1), |l| l.name.clone()),
        }
    }
}

impl ClipSource {
    /// Picks image or video by file extension.
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        if ext == crate::milkdrop::MILK_EXTENSION {
            Some(ClipSource::Milkdrop { preset: crate::milkdrop::milk_library().id_for_path(path) })
        } else if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
            Some(ClipSource::Image { path: path.to_owned() })
        } else if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
            Some(ClipSource::Video { path: path.to_owned() })
        } else {
            None
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match self {
            ClipSource::Generator { .. } | ClipSource::Isf { .. } | ClipSource::Milkdrop { .. } => "gen",
            ClipSource::Image { .. } => "image",
            ClipSource::Video { .. } => "video",
            ClipSource::Camera { .. } => "camera",
            ClipSource::Syphon { .. } => "syphon",
            ClipSource::Router { .. } => "router",
        }
    }

    pub fn media_path(&self) -> Option<&Path> {
        match self {
            ClipSource::Image { path } | ClipSource::Video { path } => Some(path),
            _ => None,
        }
    }

    /// An ISF generator with default values. Unknown ids give a clip that shows as missing.
    pub fn isf(id: &str) -> Self {
        ClipSource::Isf { generator: Effect::new(id) }
    }

    /// True for generators, built-in or ISF: drawn on the GPU, with live thumbnails.
    pub fn is_generator(&self) -> bool {
        matches!(self, ClipSource::Generator { .. } | ClipSource::Isf { .. } | ClipSource::Milkdrop { .. })
    }

    /// True for sources that stream from another device or app rather than a file.
    pub fn is_live(&self) -> bool {
        matches!(self, ClipSource::Camera { .. } | ClipSource::Syphon { .. })
    }

    /// Readable name of a live source, e.g. "FaceTime HD Camera" or "Synesthesia".
    pub fn live_name(&self) -> Option<String> {
        match self {
            ClipSource::Camera { device, .. } => Some(device.clone()),
            ClipSource::Syphon { app, server } => Some(syphon_display_name(app, server)),
            _ => None,
        }
    }

    /// The name a new clip with this source gets.
    pub fn default_name(&self) -> String {
        match self {
            ClipSource::Generator { kind } => kind.name().to_owned(),
            ClipSource::Isf { generator } => generator.name(),
            ClipSource::Milkdrop { preset } => {
                let file = preset.rsplit(['/', '\\']).next().unwrap_or(preset);
                file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_owned()
            }
            ClipSource::Image { path } | ClipSource::Video { path } => {
                path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "clip".into())
            }
            ClipSource::Camera { .. } | ClipSource::Syphon { .. } => self.live_name().unwrap_or_default(),
            ClipSource::Router { .. } => "Layer Router".into(),
        }
    }
}

/// How a Syphon server is shown: "App - Server", or just the app when the server has no
/// name of its own or repeats the app's (Synesthesia publishes "Synesthesia - Synesthesia").
pub fn syphon_display_name(app: &str, server: &str) -> String {
    if server.is_empty() || server == app {
        app.to_owned()
    } else if app.is_empty() {
        server.to_owned()
    } else {
        format!("{app} - {server}")
    }
}

impl ClipSource {
    /// A Syphon source from an "App - Server" label, as Resolume saves it.
    pub fn syphon_from_label(label: &str) -> Self {
        let (app, server) = label.split_once(" - ").unwrap_or((label, ""));
        ClipSource::Syphon { app: app.trim().to_owned(), server: server.trim().to_owned() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    pub name: String,
    pub source: ClipSource,
    /// Generator parameters, normalised 0..1. Unused for media clips.
    pub params: [f32; PARAM_COUNT],
    /// Playback speed multiplier (1.0 = normal).
    pub speed: f32,
    /// One modulator per generator parameter.
    #[serde(default)]
    pub mods: [Modulation; PARAM_COUNT],
    /// What happens at the end of the clip.
    #[serde(default)]
    pub play_mode: PlayMode,
    /// Beat sync: one pass through the clip lasts this many beats, whatever the media's own
    /// length, and `speed` is ignored. `None` plays at the media's own pace (times `speed`).
    #[serde(default)]
    pub sync_beats: Option<f32>,
    /// Length in seconds of a still image or generator clip, for the play modes that need an
    /// end. `None` uses [`DEFAULT_CLIP_SECS`]. Videos use their own length.
    #[serde(default)]
    pub duration: Option<f32>,
    /// Length of the video file in seconds, once known (from the file or an import).
    #[serde(default)]
    pub media_secs: Option<f64>,
    /// The fixed Transform, applied before the clip's effects.
    #[serde(default = "default_transform")]
    pub transform: Effect,
    /// Applied to the clip alone, top to bottom, before it reaches its layer.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// Knobs that move several parameters at once (see [`crate::Macro`]). Empty until one is used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<crate::Macro>,
    /// What to launch when the clip finishes a pass.
    #[serde(default, skip_serializing_if = "is_default")]
    pub autopilot: Autopilot,
    /// How launching the clip behaves.
    #[serde(default, skip_serializing_if = "is_default")]
    pub trigger: TriggerStyle,
    /// Volume and pan of the clip's sound (Resolume's clip Audio Track).
    #[serde(default, skip_serializing_if = "is_default")]
    pub audio: crate::ClipAudio,
    /// In point, in seconds into the video file: playback starts here. `None` = the start.
    /// Only videos use it, like Resolume's In/Out points on the clip timeline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_secs: Option<f64>,
    /// Out point, in seconds into the video file: playback ends or loops here. `None` = the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_secs: Option<f64>,
    /// Cue points, in seconds into the video file, like Resolume's clip Cue Points.
    #[serde(default, skip_serializing_if = "is_default")]
    pub cues: [Option<f64>; CUE_COUNT],
    /// How the clip comes in when launched: the layer's transition or its own.
    #[serde(default, skip_serializing_if = "is_default")]
    pub transition: ClipTransition,
    /// A colour from the grid menu's palette (1-based), as Resolume's clip colours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
    /// The size a generator clip is drawn at. Media clips ignore it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub resolution: Resolution,
}

/// Cue points per clip.
pub const CUE_COUNT: usize = 8;

/// The shortest In..Out range, in seconds.
pub const MIN_RANGE_SECS: f64 = 0.05;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// A fresh META look for a layer.
pub fn default_look() -> Effect {
    Effect::new(crate::effect::LOOK)
}

/// A fresh fixed Transform for a clip or layer.
pub fn default_transform() -> Effect {
    Effect::new(crate::effect::TRANSFORM)
}

impl Clip {
    pub fn param_names(&self) -> [&'static str; PARAM_COUNT] {
        match self.source {
            ClipSource::Generator { kind } => kind.params().map(|p| p.name),
            _ => [""; PARAM_COUNT],
        }
    }

    /// Generator parameters with their modulators applied.
    pub fn param_values(&self, inputs: &ModInputs) -> [f32; PARAM_COUNT] {
        std::array::from_fn(|i| self.mods[i].apply(self.params[i], inputs))
    }

    pub(crate) fn new(id: ClipId, source: ClipSource) -> Self {
        let params = match source {
            ClipSource::Generator { kind } => kind.default_params(),
            ClipSource::Milkdrop { .. } => {
                let mut p = [0.0; PARAM_COUNT];
                p[MILK_SENSITIVITY] = 0.5;
                p
            }
            _ => [0.0; PARAM_COUNT],
        };
        Self {
            id,
            name: source.default_name(),
            source,
            params,
            speed: 1.0,
            mods: Default::default(),
            play_mode: PlayMode::Loop,
            sync_beats: None,
            duration: None,
            media_secs: None,
            transform: default_transform(),
            effects: Vec::new(),
            macros: Vec::new(),
            autopilot: Autopilot::Off,
            trigger: TriggerStyle::Normal,
            resolution: Resolution::Full,
            audio: crate::ClipAudio::default(),
            in_secs: None,
            out_secs: None,
            cues: [None; CUE_COUNT],
            transition: ClipTransition::Layer,
            color: None,
        }
    }

    /// Whether the clip has a timeline with In/Out and cue points: a video whose length is known.
    pub fn has_timeline(&self) -> bool {
        matches!(self.source, ClipSource::Video { .. }) && self.length().is_some()
    }

    /// The part of the clip that plays, as (in, out) in seconds into the media. Without In/Out
    /// points, or for clips other than videos, the whole clip. `None` without a length.
    pub fn range(&self) -> Option<(f64, f64)> {
        let len = self.length()?;
        if !matches!(self.source, ClipSource::Video { .. }) {
            return Some((0.0, len));
        }
        let min = MIN_RANGE_SECS.min(len);
        let start = self.in_secs.unwrap_or(0.0).clamp(0.0, len - min);
        let end = self.out_secs.unwrap_or(len).clamp(start + min, len);
        Some((start, end))
    }

    /// Sets the In and Out points (seconds into the media), keeping them in order and inside
    /// the clip. A point at the media's start or end is stored as unset.
    pub fn set_range(&mut self, start: f64, end: f64) {
        let Some(len) = self.length() else { return };
        let min = MIN_RANGE_SECS.min(len);
        let start = start.clamp(0.0, len - min);
        let end = end.clamp(start + min, len);
        self.in_secs = (start > 1e-6).then_some(start);
        self.out_secs = (end < len - 1e-6).then_some(end);
    }

    /// Where `secs` (seconds into the media) falls in the In..Out range, as a pass fraction 0..1.
    pub fn pass_at(&self, secs: f64) -> Option<f64> {
        let (start, end) = self.range()?;
        Some(((secs - start) / (end - start)).clamp(0.0, 1.0))
    }

    /// The clip's length at normal speed, in seconds, or `None` for a live input or a video
    /// whose length isn't known yet.
    pub fn length(&self) -> Option<f64> {
        match self.source {
            ClipSource::Video { .. } => self.media_secs.filter(|s| *s > 0.0),
            // Live inputs have no length; they just run.
            ClipSource::Camera { .. } | ClipSource::Syphon { .. } | ClipSource::Router { .. } => None,
            _ => Some(self.duration.unwrap_or(DEFAULT_CLIP_SECS).max(0.01) as f64),
        }
    }

    /// Passes through the clip after playing for `secs` seconds, or `beats` beats (1.0 = one
    /// full length), or `None` for a clip without a length (live inputs).
    pub fn passes(&self, secs: f64, beats: f64) -> Option<f64> {
        let (start, end) = self.range()?;
        let len = end - start;
        Some(match self.sync_beats {
            Some(b) if b > 0.0 => beats / b as f64,
            _ => secs * self.speed as f64 / len,
        })
    }

    /// Where the clip is after playing for `secs` seconds, or `beats` beats. `secs` in the
    /// result is seconds into the media, so it starts at the In point.
    pub fn time_at(&self, secs: f64, beats: f64) -> ClipTime {
        self.time_from(0.0, secs, beats)
    }

    /// Like [`time_at`](Self::time_at), for playback that started `start` passes in (a cue
    /// jump or a scrub).
    pub fn time_from(&self, start: f64, secs: f64, beats: f64) -> ClipTime {
        let speed = self.speed as f64;
        let (Some((from, to)), Some(cycles)) = (self.range(), self.passes(secs, beats)) else {
            return ClipTime { secs: secs.max(0.0) * speed, ended: false };
        };
        let wrap = !self.source.is_generator();
        let t = position(self.play_mode, start + cycles, beats, to - from, wrap, self.id.0);
        ClipTime { secs: from + t.secs, ..t }
    }
}

/// Which side of the crossfader a layer is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrossfadeSide {
    /// Not affected by the crossfader.
    #[default]
    None,
    A,
    B,
}

impl CrossfadeSide {
    pub const ALL: [CrossfadeSide; 3] = [CrossfadeSide::A, CrossfadeSide::None, CrossfadeSide::B];

    pub fn label(self) -> &'static str {
        match self {
            CrossfadeSide::None => "–",
            CrossfadeSide::A => "A",
            CrossfadeSide::B => "B",
        }
    }
}

/// How the two sides fade as the crossfader moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrossfadeCurve {
    /// A fades out as B fades in: half and half in the middle.
    #[default]
    Linear,
    /// Both sides stay at full strength until the fader passes the middle, like a DJ mixer.
    FullCentre,
}

impl CrossfadeCurve {
    pub const ALL: [CrossfadeCurve; 2] = [CrossfadeCurve::Linear, CrossfadeCurve::FullCentre];

    pub fn name(self) -> &'static str {
        match self {
            CrossfadeCurve::Linear => "Linear",
            CrossfadeCurve::FullCentre => "Full in the middle",
        }
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap()
    }
}

/// The composition's A/B crossfader. Layers assigned to a side fade with it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crossfader {
    /// 0 = all A, 1 = all B.
    pub position: f32,
    #[serde(default)]
    pub position_mod: Modulation,
    #[serde(default)]
    pub curve: CrossfadeCurve,
}

impl Default for Crossfader {
    fn default() -> Self {
        Self { position: 0.5, position_mod: Modulation::default(), curve: CrossfadeCurve::Linear }
    }
}

impl Crossfader {
    pub fn position_value(&self, inputs: &ModInputs) -> f32 {
        self.position_mod.apply(self.position, inputs)
    }

    /// Opacity multiplier for a layer on `side`.
    pub fn gain(&self, side: CrossfadeSide, inputs: &ModInputs) -> f32 {
        let p = self.position_value(inputs);
        let towards = match side {
            CrossfadeSide::None => return 1.0,
            CrossfadeSide::A => 1.0 - p,
            CrossfadeSide::B => p,
        };
        match self.curve {
            CrossfadeCurve::Linear => towards,
            CrossfadeCurve::FullCentre => (towards * 2.0).min(1.0),
        }
    }
}

/// Layers mixed together first, then blended into the composition as one, with their own
/// opacity, blend mode and effects. A group's layers sit next to each other in the stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerGroup {
    pub name: String,
    pub opacity: f32,
    #[serde(default)]
    pub opacity_mod: Modulation,
    pub blend: BlendMode,
    pub bypass: bool,
    pub solo: bool,
    /// Applied to the group's mix before it is blended.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// The group's layers are hidden in the clip grid. View state: saved, not an undo step.
    #[serde(default, skip_serializing_if = "is_false")]
    pub folded: bool,
    /// Sent to other apps as its own Syphon output, before the group's fader and blend.
    #[serde(default, skip_serializing_if = "is_false")]
    pub syphon: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl LayerGroup {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            opacity: 1.0,
            opacity_mod: Modulation::default(),
            blend: BlendMode::Normal,
            bypass: false,
            solo: false,
            effects: Vec::new(),
            folded: false,
            syphon: false,
        }
    }

    pub fn opacity_value(&self, inputs: &ModInputs) -> f32 {
        self.opacity_mod.apply(self.opacity, inputs)
    }
}

/// A clip that is currently running on a layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    pub clip_id: ClipId,
    /// Time (seconds, composition clock) the clip was launched.
    pub started_at: f64,
    /// Beat (tempo clock) the clip was launched on, for beat-synced clips.
    pub started_beat: f64,
    /// Opacity from the launch: a Piano clip's note velocity, otherwise 1.
    pub gain: f32,
    /// Passes added to the elapsed time, so a cue jump or scrub moves the playhead without
    /// restarting the launch clocks (modulation and autopilot keep their beat grid).
    pub start: f64,
}

impl Playing {
    pub fn new(clip_id: ClipId, started_at: f64, started_beat: f64) -> Self {
        Self { clip_id, started_at, started_beat, gain: 1.0, start: 0.0 }
    }

    /// How far into `clip` this playback is at `now` / `beat`.
    pub fn time(&self, clip: &Clip, now: f64, beat: f64) -> ClipTime {
        clip.time_from(self.start, now - self.started_at, beat - self.started_beat)
    }

    /// Passes through `clip` since launch, counting the jump offset.
    pub fn passes(&self, clip: &Clip, now: f64, beat: f64) -> Option<f64> {
        Some(self.start + clip.passes(now - self.started_at, beat - self.started_beat)?)
    }

    /// Moves the playhead to `secs` (seconds into the media, kept inside In..Out) at `now`.
    pub fn seek(&mut self, clip: &Clip, secs: f64, now: f64, beat: f64) {
        let (Some(at), Some(passes)) =
            (clip.pass_at(secs), clip.passes(now - self.started_at, beat - self.started_beat))
        else {
            return;
        };
        // Stay just inside the end so Play once doesn't end on a jump to the Out point.
        self.start = at.min(1.0 - 1e-6) - passes;
    }
}

/// A transition in progress on a layer. `from == None` fades in from nothing,
/// and a layer with `active == None` fades out to nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fade {
    pub from: Option<Playing>,
    pub started_at: f64,
    /// Beat (tempo clock) the transition started on, for lengths in bars.
    pub started_beat: f64,
    /// Length in seconds, or in beats when `in_beats`.
    pub duration: f64,
    pub in_beats: bool,
    pub style: TransitionStyle,
    /// The incoming clip's shader transition mixes the two clips (see [`LayerFrame::shader`]).
    pub shader: bool,
}

impl Fade {
    /// A crossfade over `secs` seconds, starting at `now` / `beat`.
    pub fn crossfade(from: Option<Playing>, now: f64, beat: f64, secs: f64) -> Self {
        Self {
            from,
            started_at: now,
            started_beat: beat,
            duration: secs,
            in_beats: false,
            style: TransitionStyle::Crossfade,
            shader: false,
        }
    }

    /// How far the transition has got, 0 at the start and 1 at the end or later.
    pub fn progress(&self, now: f64, beat: f64) -> f32 {
        let done = if self.in_beats { beat - self.started_beat } else { now - self.started_at };
        if self.duration <= 0.0 { 1.0 } else { (done / self.duration).clamp(0.0, 1.0) as f32 }
    }
}

/// How a clip comes in when it is launched: with its layer's transition, or its own
/// (Resolume 7.25's individual clip transitions).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipTransition {
    /// The layer's transition.
    #[default]
    Layer,
    Own {
        style: TransitionStyle,
        length: Span,
    },
    /// A shader transition (a wipe, a cube turn…): a transition file that mixes the
    /// outgoing and incoming clips, with its settings.
    Shader {
        visual: Box<Effect>,
        length: Span,
    },
}

impl ClipTransition {
    /// The choices in the Clip tab's Transition picker.
    pub const STYLE_NAMES: [&'static str; 4] = ["Layer", "Cut", "Crossfade", "Fade out, then in"];
    /// The choices in the Clip tab's Length picker.
    pub const LENGTHS: [Span; 10] = [
        Span::Seconds(0.5),
        Span::Seconds(1.0),
        Span::Seconds(2.0),
        Span::Seconds(4.0),
        Span::Seconds(8.0),
        Span::Bars(0.25),
        Span::Bars(0.5),
        Span::Bars(1.0),
        Span::Bars(2.0),
        Span::Bars(4.0),
    ];
    /// The length a clip gets when it first picks a style with one.
    pub const DEFAULT_LENGTH: Span = Span::Seconds(2.0);

    /// A shader transition of the kind `id` (an [`EffectType`](crate::EffectType) id) with
    /// its default settings, keeping this transition's length.
    pub fn with_shader(&self, id: &str) -> Self {
        let length = self.length().unwrap_or(Self::DEFAULT_LENGTH);
        match self {
            Self::Shader { visual, .. } if visual.kind == id => self.clone(),
            _ => Self::Shader { visual: Box::new(Effect::new(id)), length },
        }
    }

    /// The shader transition, if this is one.
    pub fn shader(&self) -> Option<&Effect> {
        match self {
            Self::Shader { visual, .. } => Some(visual),
            _ => None,
        }
    }

    pub fn shader_mut(&mut self) -> Option<&mut Effect> {
        match self {
            Self::Shader { visual, .. } => Some(visual),
            _ => None,
        }
    }

    /// Index into [`Self::STYLE_NAMES`]; `None` for a shader transition.
    pub fn style_index(&self) -> Option<usize> {
        Some(match self {
            Self::Shader { .. } => return None,
            Self::Layer => 0,
            Self::Own { style: TransitionStyle::Cut, .. } => 1,
            Self::Own { style: TransitionStyle::Crossfade, .. } => 2,
            Self::Own { style: TransitionStyle::FadeThroughBlack, .. } => 3,
        })
    }

    /// The same transition with style `index` from [`Self::STYLE_NAMES`], keeping its length.
    pub fn with_style(&self, index: usize) -> Self {
        let length = self.length().unwrap_or(Self::DEFAULT_LENGTH);
        let style = match index {
            1 => TransitionStyle::Cut,
            2 => TransitionStyle::Crossfade,
            3 => TransitionStyle::FadeThroughBlack,
            _ => return Self::Layer,
        };
        Self::Own { style, length }
    }

    pub fn length(&self) -> Option<Span> {
        match self {
            Self::Layer => None,
            Self::Own { length, .. } | Self::Shader { length, .. } => Some(*length),
        }
    }

    /// The same transition with a new length (a clip on Layer stays on Layer).
    pub fn with_length(&self, length: Span) -> Self {
        match self {
            Self::Layer => Self::Layer,
            Self::Own { style, .. } => Self::Own { style: *style, length },
            Self::Shader { visual, .. } => Self::Shader { visual: visual.clone(), length },
        }
    }

    /// Whether the Length picker means anything for this transition.
    pub fn has_length(&self) -> bool {
        match self {
            Self::Layer => false,
            Self::Own { style, .. } => *style != TransitionStyle::Cut,
            Self::Shader { .. } => true,
        }
    }
}

/// Label for a transition length, e.g. "2 s" or "1/4 bar".
pub fn length_label(span: Span) -> String {
    let trim = |v: f32| if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v}") };
    match span {
        Span::Seconds(s) => format!("{} s", trim(s)),
        Span::Bars(0.25) => "1/4 bar".into(),
        Span::Bars(0.5) => "1/2 bar".into(),
        Span::Bars(1.0) => "1 bar".into(),
        Span::Bars(b) => format!("{} bars", trim(b)),
        Span::Song => "Song".into(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    pub opacity: f32,
    pub blend: BlendMode,
    pub bypass: bool,
    pub solo: bool,
    /// Crossfade time when switching clips, in seconds. 0 = cut.
    pub transition_secs: f32,
    #[serde(default)]
    pub opacity_mod: Modulation,
    /// The fixed Transform, applied before the layer's effects.
    #[serde(default = "default_transform")]
    pub transform: Effect,
    /// Applied to whatever the layer plays, top to bottom, before it is blended.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// The fixed META look (Synthesis layout), applied after the effects. It belongs to the
    /// layer, so it stays when the layer switches clips. Not saved while at its defaults.
    #[serde(default = "default_look", skip_serializing_if = "Effect::is_default")]
    pub look: Effect,
    /// An image, video or camera over whatever the layer plays (Synthesis layout).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<crate::MediaOverlay>,
    /// Index into [`Composition::groups`].
    #[serde(default)]
    pub group: Option<usize>,
    #[serde(default)]
    pub crossfade: CrossfadeSide,
    /// Volume of the layer's sound in dB (Resolume's layer Audio Track). The opacity fader
    /// doesn't change the sound.
    #[serde(default, skip_serializing_if = "is_default")]
    pub volume_db: f32,
    /// Shown as a thin row in the clip grid. View state: saved, not an undo step.
    #[serde(default, skip_serializing_if = "is_false")]
    pub folded: bool,
    /// A colour from the grid menu's palette (1-based).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
    /// Sent to other apps as its own Syphon output, before the layer's fader and blend.
    #[serde(default, skip_serializing_if = "is_false")]
    pub syphon: bool,
    /// One slot per composition column.
    pub clips: Vec<Option<Clip>>,
    #[serde(skip)]
    pub active: Option<Playing>,
    #[serde(skip)]
    pub fade: Option<Fade>,
    /// Copies of clips from other decks that are still playing or fading on this layer.
    /// Switching decks doesn't cut what's on screen, the same as in Resolume.
    #[serde(skip)]
    pub held: Vec<Clip>,
}

/// What a layer should draw this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerFrame<'a> {
    /// The clip being faded to (or simply playing), with its local time in seconds.
    pub incoming: Option<(&'a Clip, f64)>,
    /// The clip being faded away from, with its local time in seconds.
    pub outgoing: Option<(&'a Clip, f64)>,
    /// Beats the incoming and outgoing clips were launched on, for modulation that restarts
    /// on launch.
    pub launch_beats: (f64, f64),
    /// Opacity of the incoming and outgoing clips from their launch (Piano velocity).
    pub gains: (f32, f32),
    /// Transition progress: 0 at the start, 1 when done (or when nothing is fading).
    pub mix: f32,
    /// Opacity of the outgoing and incoming clips from the transition's style at `mix`.
    /// For a crossfade this is `(1 - mix, mix)`.
    pub weights: (f32, f32),
    /// Whether the two clips are mixed together (a crossfade) rather than each drawn on
    /// its own with its weight.
    pub crossfade: bool,
    /// The shader transition that mixes the two clips, while the incoming clip's own
    /// transition is one. `mix` is its progress. Without its file the clips crossfade.
    pub shader: Option<&'a Effect>,
}

impl Layer {
    pub fn new(name: impl Into<String>, columns: usize) -> Self {
        Self {
            name: name.into(),
            opacity: 1.0,
            blend: BlendMode::Normal,
            bypass: false,
            solo: false,
            transition_secs: 0.0,
            opacity_mod: Modulation::default(),
            transform: default_transform(),
            effects: Vec::new(),
            look: default_look(),
            overlay: None,
            group: None,
            crossfade: CrossfadeSide::None,
            volume_db: 0.0,
            folded: false,
            syphon: false,
            color: None,
            clips: vec![None; columns],
            active: None,
            fade: None,
            held: Vec::new(),
        }
    }

    pub fn opacity_value(&self, inputs: &ModInputs) -> f32 {
        self.opacity_mod.apply(self.opacity, inputs)
    }

    pub fn clip_by_id(&self, id: ClipId) -> Option<&Clip> {
        self.clips.iter().flatten().chain(&self.held).find(|c| c.id == id)
    }

    /// Ids of the clips this layer is drawing (playing or fading out).
    fn live_ids(&self) -> impl Iterator<Item = ClipId> {
        self.active.map(|p| p.clip_id).into_iter().chain(self.fade.and_then(|f| f.from).map(|p| p.clip_id))
    }

    pub fn column_of(&self, id: ClipId) -> Option<usize> {
        self.clips.iter().position(|c| c.as_ref().is_some_and(|c| c.id == id))
    }

    /// Column of the clip currently playing (the incoming one during a fade).
    pub fn playing_column(&self) -> Option<usize> {
        self.active.and_then(|p| self.column_of(p.clip_id))
    }

    fn launch(&mut self, clip_id: ClipId, now: f64, beat: f64) {
        self.launch_playing(Playing::new(clip_id, now, beat), now, beat);
    }

    /// The transition `clip_id` comes in with: its own, or else the layer's crossfade.
    /// `None` is a cut.
    fn transition_into(&self, clip_id: ClipId, now: f64, beat: f64) -> Option<Fade> {
        let own = self.clip_by_id(clip_id).map(|c| &c.transition);
        let fade = match own {
            None | Some(ClipTransition::Layer) => Fade::crossfade(self.active, now, beat, self.transition_secs as f64),
            Some(ClipTransition::Own { style: TransitionStyle::Cut, .. }) => return None,
            Some(own) => {
                // A shader transition fades like a crossfade; `frame` hands its shader out.
                let (style, length) = match own {
                    ClipTransition::Own { style, length } => (*style, *length),
                    _ => (TransitionStyle::Crossfade, own.length().unwrap_or(ClipTransition::DEFAULT_LENGTH)),
                };
                let (duration, in_beats) = match length {
                    Span::Bars(b) => (b as f64 * crate::playlist::BEATS_PER_BAR, true),
                    Span::Seconds(s) => (s as f64, false),
                    Span::Song => (0.0, false),
                };
                let shader = own.shader().is_some();
                Fade { from: self.active, started_at: now, started_beat: beat, duration, in_beats, style, shader }
            }
        };
        (fade.duration > 0.0).then_some(fade)
    }

    fn launch_playing(&mut self, next: Playing, now: f64, beat: f64) {
        let clip_id = next.clip_id;
        let retrigger = self.active.is_some_and(|p| p.clip_id == clip_id);
        self.fade = if retrigger { None } else { self.transition_into(clip_id, now, beat) };
        self.active = Some(next);
    }

    pub fn clear(&mut self, now: f64) {
        if self.active.is_none() {
            return;
        }
        if self.transition_secs > 0.0 {
            self.fade = Some(Fade::crossfade(self.active, now, 0.0, self.transition_secs as f64));
        } else {
            self.fade = None;
        }
        self.active = None;
    }

    /// Ends finished fades, clears the layer when a play-once-and-clear clip ends, and lets
    /// go of held clips that are no longer on screen.
    fn tick(&mut self, now: f64, beat: f64) {
        if self.fade.is_some_and(|f| f.progress(now, beat) >= 1.0) {
            self.fade = None;
        }
        if self.autopilot(now, beat) {
            // Launched the next clip.
        } else if self.active.is_some_and(|p| {
            self.clip_by_id(p.clip_id).is_some_and(|c| c.play_mode == PlayMode::OnceClear && p.time(c, now, beat).ended)
        }) {
            self.clear(now);
        }
        if !self.held.is_empty() {
            let live: Vec<ClipId> = self.live_ids().collect();
            self.held.retain(|c| live.contains(&c.id));
        }
    }

    /// Launches the playing clip's Autopilot target once it has finished a pass. Returns
    /// whether it launched one.
    fn autopilot(&mut self, now: f64, beat: f64) -> bool {
        let Some(p) = self.active else { return false };
        let Some(clip) = self.clips.iter().flatten().find(|c| c.id == p.clip_id) else { return false };
        if clip.autopilot == Autopilot::Off {
            return false;
        }
        let Some(passes) = p.passes(clip, now, beat) else { return false };
        if passes < 1.0 {
            return false;
        }
        let Some(current) = self.column_of(p.clip_id) else { return false };
        let filled: Vec<usize> = (0..self.clips.len()).filter(|&c| self.clips[c].is_some()).collect();
        let pick = crate::playback::random_unit(p.clip_id.0, (p.started_at * 1000.0) as u64);
        let Some(col) = clip.autopilot.target(current, &filled, pick) else { return false };
        // A beat-synced clip ends on an exact beat; start the next one there so the set stays
        // on the grid.
        let started_beat = match clip.sync_beats {
            Some(b) if b > 0.0 => p.started_beat + (1.0 - p.start) * b as f64,
            _ => beat,
        };
        let Some(next) = self.clips[col].as_ref().map(|c| c.id) else { return false };
        self.launch_playing(Playing { started_beat, ..Playing::new(next, now, beat) }, now, beat);
        true
    }

    fn local_time(&self, p: Playing, now: f64, beat: f64) -> Option<(&Clip, f64)> {
        let clip = self.clip_by_id(p.clip_id)?;
        Some((clip, p.time(clip, now, beat).secs))
    }

    /// What to draw at `now` (seconds) and `beat` (tempo clock), or `None` if the layer is empty.
    pub fn frame(&self, now: f64, beat: f64) -> Option<LayerFrame<'_>> {
        let incoming = self.active.and_then(|p| self.local_time(p, now, beat));
        let (outgoing, mix, style) = match self.fade {
            Some(f) => (f.from.and_then(|p| self.local_time(p, now, beat)), f.progress(now, beat), f.style),
            None => (None, 1.0, TransitionStyle::Crossfade),
        };
        let weights = style.weights(mix);
        let crossfade = style == TransitionStyle::Crossfade;
        if incoming.is_none() && outgoing.is_none() {
            return None;
        }
        let launch_beats = (
            self.active.map_or(0.0, |p| p.started_beat),
            self.fade.and_then(|f| f.from).map_or(0.0, |p| p.started_beat),
        );
        let gains = (self.active.map_or(1.0, |p| p.gain), self.fade.and_then(|f| f.from).map_or(1.0, |p| p.gain));
        let shader =
            self.fade.filter(|f| f.shader).and(incoming).and_then(|(clip, _)| clip.transition.shader());
        Some(LayerFrame { incoming, outgoing, launch_beats, gains, mix, weights, crossfade, shader })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    /// A colour from the grid menu's palette (1-based).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
}

/// How many colours the grid menus offer (see `Theme.palette` in the app).
pub const PALETTE_SIZE: u8 = 8;

impl Column {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), color: None }
    }
}

impl Clip {
    /// A copy for another slot: its own id, and effects with their own GPU state.
    fn copy_as(&self, id: ClipId) -> Clip {
        Clip {
            id,
            transform: self.transform.duplicate(),
            effects: self.effects.iter().map(Effect::duplicate).collect(),
            ..self.clone()
        }
    }
}

/// A page of clips. Every deck shares the composition's layers and effects but has its own
/// columns and clips, like Resolume's decks.
///
/// The open deck's columns and clips live in [`Composition::columns`] and [`Layer::clips`],
/// so its entry here holds only the name. Other decks keep theirs here until opened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    pub name: String,
    #[serde(default)]
    pub columns: Vec<Column>,
    /// One row of slots per layer, bottom of the mix first.
    #[serde(default)]
    pub clips: Vec<Vec<Option<Clip>>>,
}

impl Deck {
    fn named(name: impl Into<String>) -> Self {
        Self { name: name.into(), columns: Vec::new(), clips: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Composition {
    /// Bumped whenever the file format changes incompatibly.
    pub version: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub master: f32,
    #[serde(default)]
    pub master_mod: Modulation,
    pub bpm: f32,
    pub columns: Vec<Column>,
    /// Index 0 is the bottom of the mix.
    pub layers: Vec<Layer>,
    /// Applied to the whole mix before the master fader.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// MIDI controller mappings, saved with the composition.
    #[serde(default, skip_serializing_if = "MidiMap::is_empty")]
    pub midi: MidiMap,
    /// Every deck, in tab order. See [`Deck`] for where the open deck's clips are kept.
    #[serde(default)]
    pub decks: Vec<Deck>,
    /// Index into `decks` of the deck shown in the grid.
    #[serde(default)]
    pub current_deck: usize,
    /// Layer groups, referenced by [`Layer::group`].
    #[serde(default)]
    pub groups: Vec<LayerGroup>,
    #[serde(default)]
    pub crossfader: Crossfader,
    /// Scales every audio-driven value (mappings, shader audio, the audio clocks' speed),
    /// 0..[`MAX_REACTIVITY`], like Synesthesia's Reactivity. 1 leaves them as analysed.
    #[serde(default = "default_reactivity")]
    pub reactivity: f32,
    /// Master volume of all clip sound in dB (Resolume's composition Audio Track).
    #[serde(default, skip_serializing_if = "is_default")]
    pub volume_db: f32,
    /// Colour pools that sources pick their colours from, and the active one.
    #[serde(default)]
    pub colours: crate::ColourPools,
    next_id: u64,
    /// Clock reading from the last [`Composition::tick`]: (seconds, beat).
    #[serde(skip)]
    clock: (f64, f64),
}

/// Upper end of [`Composition::reactivity`] (200%).
pub const MAX_REACTIVITY: f32 = 2.0;

fn default_reactivity() -> f32 {
    1.0
}

impl Default for Composition {
    fn default() -> Self {
        Self::new(1280, 720, 4, 8)
    }
}

impl Composition {
    pub const VERSION: u32 = 1;

    pub fn new(width: u32, height: u32, layers: usize, columns: usize) -> Self {
        let mut comp = Self {
            version: Self::VERSION,
            name: "Untitled".into(),
            width,
            height,
            master: 1.0,
            master_mod: Modulation::default(),
            bpm: 120.0,
            columns: Vec::new(),
            layers: Vec::new(),
            effects: Vec::new(),
            midi: MidiMap::default(),
            decks: vec![Deck::named("Deck 1")],
            current_deck: 0,
            groups: Vec::new(),
            crossfader: Crossfader::default(),
            reactivity: 1.0,
            volume_db: 0.0,
            colours: crate::ColourPools::default(),
            next_id: 1,
            clock: (0.0, 0.0),
        };
        for _ in 0..columns {
            comp.add_column();
        }
        for _ in 0..layers {
            comp.add_layer();
        }
        comp
    }

    /// A composition pre-filled with generators so there is something to play on first launch.
    pub fn demo() -> Self {
        use GeneratorKind::*;
        let mut comp = Self::new(1280, 720, 4, 8);
        comp.name = "Demo".into();
        // (layer, column, generator); layer 0 is the bottom of the mix.
        let clips = [
            (0, 0, Plasma),
            (0, 1, Gradient),
            (0, 2, Noise),
            (0, 3, Tunnel),
            (0, 4, Checker),
            (1, 0, Rings),
            (1, 1, Kaleido),
            (1, 2, Bars),
            (1, 4, Tunnel),
            (2, 1, Bars),
            (2, 3, Rings),
            (2, 4, Strobe),
        ];
        for (layer, col, kind) in clips {
            comp.set_clip(layer, col, ClipSource::Generator { kind });
        }
        comp.set_clip(0, 5, ClipSource::Isf { generator: crate::Effect::new(crate::shapes::SHAPES_ID) });
        comp.layers[1].blend = BlendMode::Multiply;
        comp.layers[1].opacity = 0.6;
        comp.layers[2].blend = BlendMode::Add;
        comp.layers[2].opacity = 0.4;
        comp.layers[3].name = "Media".into();

        // Show off modulation and effects: the plasma warps with the bass, the base layer
        // cycles its hue over four bars, and the top generator layer splits on the bass.
        use crate::{Effect, ModSource};
        let bass = Modulation { source: ModSource::Bass, amount: 0.6, beats: 1.0, ..Default::default() };
        comp.clip_mut(0, 0).expect("demo clip").mods[3] = bass;
        let mut color = Effect::new("color");
        color.params.get_mut("hue").expect("hue").modulation =
            Modulation { source: ModSource::Saw, amount: 1.0, beats: 16.0, ..Default::default() };
        comp.layers[0].effects.push(color);
        let mut split = Effect::new("rgb_split");
        let amount = split.params.get_mut("amount").expect("amount");
        amount.value = 0.1;
        amount.modulation = bass;
        comp.layers[2].effects.push(split);
        comp
    }

    /// Puts `source` on `layer` as its media overlay, keeping the overlay's settings if it
    /// had one. Returns the overlay clip's id (new for every source, so media reloads).
    pub fn set_overlay(&mut self, layer: usize, source: ClipSource) -> Option<ClipId> {
        if layer >= self.layers.len() {
            return None;
        }
        let id = self.next_clip_id();
        let l = &mut self.layers[layer];
        match &mut l.overlay {
            Some(o) => {
                let old = std::mem::replace(&mut o.clip, Clip::new(id, source));
                o.clip.speed = old.speed;
                o.clip.play_mode = old.play_mode;
                o.transport = crate::Transport::default();
            }
            None => l.overlay = Some(crate::MediaOverlay::new(id, source)),
        }
        Some(id)
    }

    /// Every layer's overlay clip.
    pub fn overlay_clips(&self) -> impl Iterator<Item = &Clip> {
        self.layers.iter().filter_map(|l| l.overlay.as_ref().map(|o| &o.clip))
    }

    fn next_clip_id(&mut self) -> ClipId {
        let id = ClipId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Adds a layer on top of the stack and returns its index.
    pub fn add_layer(&mut self) -> usize {
        let name = format!("Layer {}", self.layers.len() + 1);
        self.layers.push(Layer::new(name, self.columns.len()));
        for deck in self.other_decks_mut() {
            deck.clips.push(vec![None; deck.columns.len()]);
        }
        self.layers.len() - 1
    }

    pub fn remove_layer(&mut self, layer: usize) {
        if layer < self.layers.len() && self.layers.len() > 1 {
            self.layers.remove(layer);
            for deck in self.other_decks_mut() {
                if layer < deck.clips.len() {
                    deck.clips.remove(layer);
                }
            }
            self.prune_groups();
        }
    }

    /// Puts `layer` in a group. Joining a group moves the layer next to the group's other
    /// layers (just above them), keeping groups together in the stack. Returns the layer's
    /// new index.
    pub fn set_layer_group(&mut self, layer: usize, group: Option<usize>) -> usize {
        if layer >= self.layers.len() || group.is_some_and(|g| g >= self.groups.len()) {
            return layer;
        }
        let mut layer = layer;
        self.layers[layer].group = None;
        if let Some(g) = group {
            let members: Vec<usize> = (0..self.layers.len()).filter(|&i| self.layers[i].group == Some(g)).collect();
            if let (Some(&lo), Some(&hi)) = (members.first(), members.last())
                && !(lo.saturating_sub(1)..=hi + 1).contains(&layer)
            {
                let at = if layer < lo { hi } else { hi + 1 };
                self.move_layer(layer, at);
                layer = at;
            }
            self.layers[layer].group = Some(g);
        }
        self.prune_groups();
        layer
    }

    /// Makes a new group holding `layers` (indices) and returns the group's index.
    /// The layers should be next to each other.
    pub fn group_layers(&mut self, layers: &[usize]) -> Option<usize> {
        let layers: Vec<usize> = layers.iter().copied().filter(|&l| l < self.layers.len()).collect();
        if layers.is_empty() {
            return None;
        }
        let g = self.groups.len();
        self.groups.push(LayerGroup::new(format!("Group {}", g + 1)));
        for l in layers {
            self.layers[l].group = Some(g);
        }
        self.prune_groups();
        self.layers.iter().filter_map(|l| l.group).max()
    }

    /// Moves a layer to another place in the stack (in every deck), shifting the ones between.
    pub fn move_layer(&mut self, from: usize, to: usize) {
        if from >= self.layers.len() || to >= self.layers.len() || from == to {
            return;
        }
        let l = self.layers.remove(from);
        self.layers.insert(to, l);
        for deck in self.other_decks_mut() {
            if from < deck.clips.len() && to < deck.clips.len() {
                let row = deck.clips.remove(from);
                deck.clips.insert(to, row);
            }
        }
    }

    /// Indices of the layers in a group, bottom first.
    pub fn group_members(&self, group: usize) -> Vec<usize> {
        (0..self.layers.len()).filter(|&i| self.layers[i].group == Some(group)).collect()
    }

    /// Drops groups without layers and renumbers the rest, keeping their order.
    fn prune_groups(&mut self) {
        let used: Vec<bool> = (0..self.groups.len()).map(|g| self.layers.iter().any(|l| l.group == Some(g))).collect();
        if used.iter().all(|u| *u) {
            return;
        }
        let mut remap = vec![None; self.groups.len()];
        let mut kept = Vec::new();
        for (g, group) in std::mem::take(&mut self.groups).into_iter().enumerate() {
            if used[g] {
                remap[g] = Some(kept.len());
                kept.push(group);
            }
        }
        self.groups = kept;
        for l in &mut self.layers {
            l.group = l.group.and_then(|g| remap.get(g).copied().flatten());
        }
    }

    // ------------------------------------------------------------ decks

    fn other_decks_mut(&mut self) -> impl Iterator<Item = &mut Deck> {
        let current = self.current_deck;
        self.decks.iter_mut().enumerate().filter(move |(i, _)| *i != current).map(|(_, d)| d)
    }

    pub fn deck_name(&self) -> &str {
        self.decks.get(self.current_deck).map_or("", |d| d.name.as_str())
    }

    /// Shows another deck in the grid. Clips that are playing keep playing until something
    /// else is launched on their layer.
    pub fn switch_deck(&mut self, index: usize) {
        if index == self.current_deck || index >= self.decks.len() {
            return;
        }
        // Hold on to whatever is on screen from the deck being closed.
        for layer in &mut self.layers {
            let live: Vec<ClipId> = layer.live_ids().collect();
            let keep: Vec<Clip> = layer.clips.iter().flatten().filter(|c| live.contains(&c.id)).cloned().collect();
            layer.held.extend(keep);
        }
        let closing = self.current_deck;
        self.decks[closing].columns = std::mem::take(&mut self.columns);
        self.decks[closing].clips = self.layers.iter_mut().map(|l| std::mem::take(&mut l.clips)).collect();

        let opening = &mut self.decks[index];
        self.columns = std::mem::take(&mut opening.columns);
        let mut rows = std::mem::take(&mut opening.clips);
        self.current_deck = index;
        if self.columns.is_empty() {
            self.columns.push(Column::new("1"));
        }
        rows.resize_with(self.layers.len(), Vec::new);
        let cols = self.columns.len();
        for (layer, mut row) in self.layers.iter_mut().zip(rows) {
            row.resize(cols, None);
            layer.clips = row;
            // A clip that's back in the grid no longer needs its held copy.
            let back: Vec<ClipId> = layer.clips.iter().flatten().map(|c| c.id).collect();
            layer.held.retain(|c| !back.contains(&c.id));
        }
    }

    /// Adds an empty deck after the others, with as many columns as the open one, and opens it.
    pub fn add_deck(&mut self) -> usize {
        let cols = self.columns.len().max(1);
        let mut deck = Deck::named(format!("Deck {}", self.decks.len() + 1));
        deck.columns = (0..cols).map(|i| Column::new((i + 1).to_string())).collect();
        deck.clips = vec![vec![None; cols]; self.layers.len()];
        self.decks.push(deck);
        let index = self.decks.len() - 1;
        self.switch_deck(index);
        index
    }

    pub fn rename_deck(&mut self, index: usize, name: &str) {
        if let Some(deck) = self.decks.get_mut(index)
            && !name.trim().is_empty()
        {
            deck.name = name.trim().to_owned();
        }
    }

    /// Removes a deck and its clips. The last deck can't be removed.
    pub fn remove_deck(&mut self, index: usize) {
        if index >= self.decks.len() || self.decks.len() <= 1 {
            return;
        }
        if index == self.current_deck {
            self.switch_deck(if index == 0 { 1 } else { index - 1 });
        }
        self.decks.remove(index);
        if self.current_deck > index {
            self.current_deck -= 1;
        }
    }

    pub fn add_column(&mut self) -> usize {
        self.columns.push(Column::new((self.columns.len() + 1).to_string()));
        for layer in &mut self.layers {
            layer.clips.push(None);
        }
        self.columns.len() - 1
    }

    pub fn remove_column(&mut self, col: usize) {
        if col >= self.columns.len() || self.columns.len() <= 1 {
            return;
        }
        self.columns.remove(col);
        for layer in &mut self.layers {
            if let Some(clip) = layer.clips.remove(col)
                && layer.active.is_some_and(|p| p.clip_id == clip.id)
            {
                layer.active = None;
                layer.fade = None;
            }
        }
    }

    /// Puts an empty column before `col`, moving that column and the ones after it one to
    /// the right with their clips. Columns still named by their number are renumbered.
    pub fn insert_column(&mut self, col: usize) {
        if col > self.columns.len() {
            return;
        }
        let numbered: Vec<bool> = self.columns.iter().enumerate().map(|(i, c)| c.name == (i + 1).to_string()).collect();
        self.columns.insert(col, Column::new((col + 1).to_string()));
        for layer in &mut self.layers {
            layer.clips.insert(col, None);
        }
        for (i, was_numbered) in numbered.into_iter().enumerate().skip(col) {
            if was_numbered {
                self.columns[i + 1].name = (i + 2).to_string();
            }
        }
    }

    /// Removes every clip in a column and keeps the column. A clip that was playing stops
    /// with its layer's transition.
    pub fn clear_column(&mut self, col: usize, now: f64) {
        if col >= self.columns.len() {
            return;
        }
        for layer in &mut self.layers {
            if let Some(clip) = layer.clips[col].take()
                && layer.active.is_some_and(|p| p.clip_id == clip.id)
            {
                layer.clear(now);
                layer.held.push(clip);
            }
        }
    }

    /// Puts a copy of `clip` in a slot, replacing what was there, and returns its new id.
    /// Used by paste: the copy has its own id and its effects their own GPU state.
    pub fn paste_clip(&mut self, layer: usize, col: usize, clip: &Clip) -> Option<ClipId> {
        if layer >= self.layers.len() || col >= self.columns.len() {
            return None;
        }
        let id = self.next_clip_id();
        let l = &mut self.layers[layer];
        if let Some(old) = l.clips[col].take()
            && l.active.is_some_and(|p| p.clip_id == old.id)
        {
            l.active = None;
            l.fade = None;
        }
        l.clips[col] = Some(clip.copy_as(id));
        Some(id)
    }

    /// Adds a copy of a layer just above it, with the same clips (in every deck), effects
    /// and settings and nothing playing, as Resolume's Duplicate does. Returns its index.
    pub fn duplicate_layer(&mut self, layer: usize) -> Option<usize> {
        let src = self.layers.get(layer)?.clone();
        let copy_row = |comp: &mut Self, row: &[Option<Clip>]| -> Vec<Option<Clip>> {
            row.iter().map(|c| c.as_ref().map(|c| c.copy_as(comp.next_clip_id()))).collect()
        };
        let clips = copy_row(self, &src.clips);
        let overlay = src.overlay.clone().map(|mut o| {
            o.clip = o.clip.copy_as(self.next_clip_id());
            o
        });
        let copy = Layer {
            name: format!("{} copy", src.name),
            solo: false,
            // The copy isn't sent to Syphon until asked.
            syphon: false,
            transform: src.transform.duplicate(),
            effects: src.effects.iter().map(Effect::duplicate).collect(),
            look: src.look.duplicate(),
            overlay,
            clips,
            active: None,
            fade: None,
            held: Vec::new(),
            ..src
        };
        let at = layer + 1;
        self.layers.insert(at, copy);
        let current = self.current_deck;
        for d in 0..self.decks.len() {
            if d != current && layer < self.decks[d].clips.len() {
                let row = self.decks[d].clips[layer].clone();
                let row = copy_row(self, &row);
                self.decks[d].clips.insert(at, row);
            }
        }
        Some(at)
    }

    /// Adds a copy of a deck right after it, with the same columns and clips, without
    /// opening it. Returns the new deck's index.
    pub fn duplicate_deck(&mut self, index: usize) -> Option<usize> {
        let name = format!("{} copy", self.decks.get(index)?.name);
        // The open deck's columns and clips live in the composition, not in its entry.
        let (columns, rows) = if index == self.current_deck {
            (self.columns.clone(), self.layers.iter().map(|l| l.clips.clone()).collect::<Vec<_>>())
        } else {
            (self.decks[index].columns.clone(), self.decks[index].clips.clone())
        };
        let clips = rows
            .iter()
            .map(|row| row.iter().map(|c| c.as_ref().map(|c| c.copy_as(self.next_clip_id()))).collect())
            .collect();
        self.decks.insert(index + 1, Deck { name, columns, clips });
        if self.current_deck > index {
            self.current_deck += 1;
        }
        Some(index + 1)
    }

    pub fn clip(&self, layer: usize, col: usize) -> Option<&Clip> {
        self.layers.get(layer)?.clips.get(col)?.as_ref()
    }

    pub fn clip_mut(&mut self, layer: usize, col: usize) -> Option<&mut Clip> {
        self.layers.get_mut(layer)?.clips.get_mut(col)?.as_mut()
    }

    pub fn find_clip(&self, id: ClipId) -> Option<(usize, usize)> {
        self.layers.iter().enumerate().find_map(|(l, layer)| layer.column_of(id).map(|c| (l, c)))
    }

    /// Puts a new clip in a slot (replacing what was there) and returns its id.
    pub fn set_clip(&mut self, layer: usize, col: usize, source: ClipSource) -> Option<ClipId> {
        if layer >= self.layers.len() || col >= self.columns.len() {
            return None;
        }
        self.remove_clip(layer, col);
        let id = self.next_clip_id();
        self.layers[layer].clips[col] = Some(Clip::new(id, source));
        Some(id)
    }

    pub fn remove_clip(&mut self, layer: usize, col: usize) -> Option<Clip> {
        let l = self.layers.get_mut(layer)?;
        let clip = l.clips.get_mut(col)?.take()?;
        if l.active.is_some_and(|p| p.clip_id == clip.id) {
            l.active = None;
        }
        if l.fade.is_some_and(|f| f.from.is_some_and(|p| p.clip_id == clip.id)) {
            l.fade = None;
        }
        Some(clip)
    }

    /// Moves a clip between slots, swapping with whatever is at the destination.
    pub fn move_clip(&mut self, from: (usize, usize), to: (usize, usize)) {
        if from == to || self.clip(from.0, from.1).is_none() || to.0 >= self.layers.len() || to.1 >= self.columns.len()
        {
            return;
        }
        let a = self.layers[from.0].clips[from.1].take();
        let b = self.layers[to.0].clips[to.1].take();
        // Clips keep their ids but playback state belongs to the layer they leave.
        for (layer, clip) in [(from.0, &a), (to.0, &b)] {
            if let Some(clip) = clip
                && from.0 != to.0
                && self.layers[layer].active.is_some_and(|p| p.clip_id == clip.id)
            {
                self.layers[layer].active = None;
                self.layers[layer].fade = None;
            }
        }
        self.layers[to.0].clips[to.1] = a;
        self.layers[from.0].clips[from.1] = b;
    }

    /// The tempo clock's beat at `now`, extrapolated from the last [`Composition::tick`].
    pub fn beat_at(&self, now: f64) -> f64 {
        let (secs, beat) = self.clock;
        beat + crate::beats(now - secs, self.bpm)
    }

    /// Launches the clip in a slot, following its trigger style. Empty slots do nothing.
    pub fn trigger(&mut self, layer: usize, col: usize, now: f64) {
        self.trigger_velocity(layer, col, now, 1.0);
    }

    /// Like [`trigger`](Self::trigger), from a note with this velocity (0..1), which sets a
    /// Piano clip's opacity.
    pub fn trigger_velocity(&mut self, layer: usize, col: usize, now: f64, velocity: f32) {
        let beat = self.beat_at(now);
        let Some((id, style)) = self.clip(layer, col).map(|c| (c.id, c.trigger)) else { return };
        let l = &mut self.layers[layer];
        let playing = l.active.is_some_and(|p| p.clip_id == id);
        match style {
            TriggerStyle::Toggle if playing => l.clear(now),
            TriggerStyle::Piano => {
                l.launch_playing(Playing { gain: velocity.clamp(0.0, 1.0), ..Playing::new(id, now, beat) }, now, beat)
            }
            _ => l.launch(id, now, beat),
        }
    }

    /// The note, key or mouse button that launched the clip in a slot was let go: a Piano
    /// clip that is still playing clears its layer.
    pub fn release(&mut self, layer: usize, col: usize, now: f64) {
        let Some((id, style)) = self.clip(layer, col).map(|c| (c.id, c.trigger)) else { return };
        let l = &mut self.layers[layer];
        if style == TriggerStyle::Piano && l.active.is_some_and(|p| p.clip_id == id) {
            l.clear(now);
        }
    }

    /// Where the clip in a slot is now, in seconds into its media, if it is playing.
    pub fn playhead(&self, layer: usize, col: usize, now: f64) -> Option<f64> {
        let clip = self.clip(layer, col)?;
        let p = self.layers[layer].active.filter(|p| p.clip_id == clip.id)?;
        Some(p.time(clip, now, self.beat_at(now)).secs)
    }

    /// Moves the playing clip in a slot to `secs` into its media (scrubbing the timeline).
    /// Does nothing if the clip isn't playing.
    pub fn seek(&mut self, layer: usize, col: usize, secs: f64, now: f64) {
        let beat = self.beat_at(now);
        let Some(clip) = self.layers.get(layer).and_then(|l| l.clips.get(col)?.as_ref()) else { return };
        let l = &self.layers[layer];
        let Some(mut p) = l.active.filter(|p| p.clip_id == clip.id) else { return };
        p.seek(clip, secs, now, beat);
        self.layers[layer].active = Some(p);
    }

    /// Sets a cue point of the clip in a slot at its playhead, or at its In point if it isn't
    /// playing.
    pub fn set_cue(&mut self, layer: usize, col: usize, cue: usize, now: f64) {
        let at = self.playhead(layer, col, now);
        let Some(clip) = self.clip_mut(layer, col).filter(|c| c.has_timeline() && cue < CUE_COUNT) else { return };
        let at = at.or_else(|| clip.range().map(|r| r.0)).unwrap_or(0.0);
        clip.cues[cue] = Some(at);
    }

    pub fn clear_cue(&mut self, layer: usize, col: usize, cue: usize) {
        if let Some(c) = self.clip_mut(layer, col).and_then(|c| c.cues.get_mut(cue)) {
            *c = None;
        }
    }

    /// Triggers a cue point of the clip in a slot, as Resolume does: a set cue jumps there,
    /// launching the clip if it isn't playing; an unset cue is set at the playhead.
    /// Returns whether a cue was set (so the caller can save the change).
    pub fn trigger_cue(&mut self, layer: usize, col: usize, cue: usize, now: f64) -> bool {
        let Some(clip) = self.clip(layer, col).filter(|c| c.has_timeline() && cue < CUE_COUNT) else { return false };
        let Some(at) = clip.cues[cue] else {
            self.set_cue(layer, col, cue, now);
            return true;
        };
        let id = clip.id;
        let beat = self.beat_at(now);
        let l = &mut self.layers[layer];
        if !l.active.is_some_and(|p| p.clip_id == id) {
            l.launch(id, now, beat);
        }
        self.seek(layer, col, at, now);
        false
    }

    /// Triggers a cue point on whatever clip a layer plays (MIDI "Jump to cue N").
    pub fn trigger_layer_cue(&mut self, layer: usize, cue: usize, now: f64) -> bool {
        let Some(col) = self.layers.get(layer).and_then(|l| l.playing_column()) else { return false };
        self.trigger_cue(layer, col, cue, now)
    }

    /// Launches every clip in a column. Layers with an empty slot in that column are cleared.
    pub fn trigger_column(&mut self, col: usize, now: f64) {
        if col >= self.columns.len() {
            return;
        }
        let beat = self.beat_at(now);
        for layer in &mut self.layers {
            match layer.clips[col].as_ref().map(|c| c.id) {
                Some(id) => layer.launch(id, now, beat),
                None => layer.clear(now),
            }
        }
    }

    /// Launches a column on one group's layers only, clearing those whose slot is empty,
    /// as Resolume's group column triggers do. Other layers keep playing.
    pub fn trigger_group_column(&mut self, group: usize, col: usize, now: f64) {
        if col >= self.columns.len() {
            return;
        }
        let beat = self.beat_at(now);
        for layer in self.layers.iter_mut().filter(|l| l.group == Some(group)) {
            match layer.clips[col].as_ref().map(|c| c.id) {
                Some(id) => layer.launch(id, now, beat),
                None => layer.clear(now),
            }
        }
    }

    /// Stops every layer in a group.
    pub fn clear_group(&mut self, group: usize, now: f64) {
        for layer in self.layers.iter_mut().filter(|l| l.group == Some(group)) {
            layer.clear(now);
        }
    }

    pub fn clear_layer(&mut self, layer: usize, now: f64) {
        if let Some(l) = self.layers.get_mut(layer) {
            l.clear(now);
        }
    }

    /// Takes the saved part of `model` (as an undo step holds it) and keeps what is playing:
    /// each layer keeps its playing clip, fade and held clips, and effects keep their GPU
    /// state. A playing clip that `model` no longer has fades out with the layer's transition.
    pub fn restore_model(&mut self, mut model: Composition) {
        let now = self.clock.0;
        model.clock = self.clock;
        fn keep_uids(new: &mut [crate::Effect], old: &[crate::Effect]) {
            for (fx, prev) in new.iter_mut().zip(old) {
                if fx.kind == prev.kind {
                    fx.uid = prev.uid;
                }
            }
        }
        keep_uids(&mut model.effects, &self.effects);
        for (g, old) in model.groups.iter_mut().zip(&self.groups) {
            keep_uids(&mut g.effects, &old.effects);
        }
        for (layer, old) in model.layers.iter_mut().zip(&mut self.layers) {
            layer.active = old.active.take();
            layer.fade = old.fade.take();
            layer.held = std::mem::take(&mut old.held);
            keep_uids(&mut layer.effects, &old.effects);
            if let (Some(o), Some(prev)) = (layer.overlay.as_mut(), old.overlay.as_ref()) {
                o.transport = prev.transport;
            }
            let live: Vec<ClipId> = layer.live_ids().collect();
            let mut removed = false;
            for id in live {
                if layer.clip_by_id(id).is_none() {
                    if let Some(c) = old.clips.iter().flatten().find(|c| c.id == id) {
                        layer.held.push(c.clone());
                    }
                    removed |= layer.active.is_some_and(|p| p.clip_id == id);
                }
            }
            if removed {
                layer.clear(now);
            }
        }
        *self = model;
    }

    pub fn clear_all(&mut self, now: f64) {
        for l in &mut self.layers {
            l.clear(now);
        }
    }

    /// Advances playback state (finishes fades and play-once clips). Call once per frame
    /// with the composition clock in seconds and the tempo clock in beats.
    pub fn tick(&mut self, now: f64, beat: f64) {
        self.clock = (now, beat);
        for l in &mut self.layers {
            l.tick(now, beat);
        }
    }

    pub fn group_of(&self, layer: &Layer) -> Option<&LayerGroup> {
        layer.group.and_then(|g| self.groups.get(g))
    }

    /// Layers that contribute to the mix, bottom to top, honouring bypass and solo on layers
    /// and their groups. Soloing a group solos all of its layers.
    pub fn visible_layers(&self) -> impl Iterator<Item = (usize, &Layer)> {
        let soloed = |l: &Layer| l.solo || self.group_of(l).is_some_and(|g| g.solo);
        let any_solo = self.layers.iter().any(soloed);
        self.layers
            .iter()
            .enumerate()
            .filter(move |(_, l)| !l.bypass && !self.group_of(l).is_some_and(|g| g.bypass) && (!any_solo || soloed(l)))
    }

    /// A layer's opacity after modulation and the crossfader.
    pub fn layer_opacity(&self, layer: &Layer, inputs: &ModInputs) -> f32 {
        layer.opacity_value(inputs) * self.crossfader.gain(layer.crossfade, inputs)
    }

    /// Ids of clips that are currently audible/visible (playing or fading).
    pub fn live_clip_ids(&self) -> Vec<ClipId> {
        self.layers.iter().flat_map(Layer::live_ids).collect()
    }

    pub fn master_value(&self, inputs: &ModInputs) -> f32 {
        self.master_mod.apply(self.master, inputs)
    }

    /// Clips in the open deck, plus clips from other decks still playing. These are the ones
    /// that can be drawn this frame.
    pub fn all_clips(&self) -> impl Iterator<Item = &Clip> {
        self.layers.iter().flat_map(|l| l.clips.iter().flatten().chain(&l.held))
    }

    /// Every clip in every deck, once each. Use it for media loading and file paths.
    pub fn every_clip(&self) -> impl Iterator<Item = &Clip> {
        let open = self.layers.iter().flat_map(|l| l.clips.iter().flatten());
        let others = self.decks.iter().flat_map(|d| d.clips.iter().flatten().flatten());
        open.chain(others)
    }

    pub fn every_clip_mut(&mut self) -> impl Iterator<Item = &mut Clip> {
        let open = self.layers.iter_mut().flat_map(|l| l.clips.iter_mut().flatten().chain(l.held.iter_mut()));
        let others = self.decks.iter_mut().flat_map(|d| d.clips.iter_mut().flatten().flatten());
        open.chain(others)
    }

    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut comp: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if comp.version > Self::VERSION {
            return Err(format!("composition version {} is newer than this openVJ supports", comp.version));
        }
        comp.version = Self::VERSION;
        if comp.columns.is_empty() {
            comp.add_column();
        }
        if comp.layers.is_empty() {
            comp.add_layer();
        }
        let cols = comp.columns.len();
        let groups = comp.groups.len();
        for l in &mut comp.layers {
            l.clips.resize(cols, None);
            l.group = l.group.filter(|g| *g < groups);
        }
        comp.prune_groups();
        // Files from before decks have none: their grid becomes the first deck.
        if comp.decks.is_empty() {
            comp.decks.push(Deck::named("Deck 1"));
        }
        comp.current_deck = comp.current_deck.min(comp.decks.len() - 1);
        let (layers, current) = (comp.layers.len(), comp.current_deck);
        for (i, deck) in comp.decks.iter_mut().enumerate() {
            if i == current {
                deck.columns.clear();
                deck.clips.clear();
                continue;
            }
            if deck.columns.is_empty() {
                deck.columns.push(Column::new("1"));
            }
            deck.clips.resize_with(layers, Vec::new);
            for row in &mut deck.clips {
                row.resize(deck.columns.len(), None);
            }
        }
        let max_id = comp.every_clip().chain(comp.overlay_clips()).map(|c| c.id.0).max().unwrap_or(0);
        comp.next_id = comp.next_id.max(max_id + 1);
        Ok(comp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_modes_have_unique_shader_ids_and_names() {
        let mut ids: Vec<u32> = BlendMode::ALL.iter().map(|m| m.shader_id()).collect();
        ids.sort();
        assert_eq!(ids, (0..BlendMode::ALL.len() as u32).collect::<Vec<_>>());
        for (i, m) in BlendMode::ALL.iter().enumerate() {
            assert_eq!(BlendMode::from_index(i), *m);
            assert_eq!(m.index(), i);
        }
        let headings: Vec<&str> = BlendMode::ALL.iter().map(|m| m.menu_heading()).filter(|h| !h.is_empty()).collect();
        assert_eq!(headings, ["Mix", "Light", "Key"], "each group is listed once, together");
    }

    #[test]
    fn blend_modes_save_by_name() {
        assert_eq!(serde_json::to_string(&BlendMode::MaskInverted).unwrap(), "\"mask_inverted\"");
        let m: BlendMode = serde_json::from_str("\"subtract\"").unwrap();
        assert_eq!(m, BlendMode::Subtract);
    }

    #[test]
    fn isf_generator_clips_save_by_name() {
        let mut c = Composition::new(64, 36, 1, 1);
        let mut source = ClipSource::isf("some_folder_generator");
        if let ClipSource::Isf { generator } = &mut source {
            generator.params.insert("zoom".into(), crate::Param::new(0.75));
        }
        c.set_clip(0, 0, source.clone());
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains(r#""type":"isf""#) && json.contains("some_folder_generator"), "{json}");
        let back: Composition = serde_json::from_str(&json).unwrap();
        let clip = back.clip(0, 0).unwrap();
        assert_eq!(clip.source, source);
        assert!(clip.source.is_generator());
        // Not installed here: the name falls back to the id.
        assert_eq!(clip.name, "some_folder_generator");
    }

    fn generator(kind: GeneratorKind) -> ClipSource {
        ClipSource::Generator { kind }
    }

    #[test]
    fn trigger_plays_and_empty_slot_is_ignored() {
        let mut c = Composition::new(640, 360, 2, 3);
        let id = c.set_clip(0, 1, generator(GeneratorKind::Plasma)).unwrap();
        c.trigger(0, 1, 1.0);
        assert_eq!(c.layers[0].active.map(|p| p.clip_id), Some(id));
        assert_eq!(c.layers[0].playing_column(), Some(1));
        c.trigger(0, 2, 2.0);
        assert_eq!(c.layers[0].playing_column(), Some(1));
    }

    #[test]
    fn column_trigger_clears_layers_with_empty_slots() {
        let mut c = Composition::new(640, 360, 2, 2);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.set_clip(1, 0, generator(GeneratorKind::Rings));
        c.set_clip(0, 1, generator(GeneratorKind::Bars));
        c.trigger_column(0, 0.0);
        assert!(c.layers.iter().all(|l| l.active.is_some()));
        c.trigger_column(1, 1.0);
        assert_eq!(c.layers[0].playing_column(), Some(1));
        assert!(c.layers[1].active.is_none());
    }

    #[test]
    fn crossfade_reports_mix_and_finishes() {
        let mut c = Composition::new(640, 360, 1, 2);
        let a = c.set_clip(0, 0, generator(GeneratorKind::Plasma)).unwrap();
        let b = c.set_clip(0, 1, generator(GeneratorKind::Rings)).unwrap();
        c.layers[0].transition_secs = 2.0;
        c.trigger(0, 0, 0.0);
        c.tick(5.0, 0.0);
        c.trigger(0, 1, 10.0);
        let f = c.layers[0].frame(11.0, 0.0).unwrap();
        assert_eq!(f.incoming.unwrap().0.id, b);
        assert_eq!(f.outgoing.unwrap().0.id, a);
        assert!((f.mix - 0.5).abs() < 1e-6);
        assert_eq!(f.incoming.unwrap().1, 1.0);
        c.tick(12.5, 0.0);
        let f = c.layers[0].frame(12.5, 0.0).unwrap();
        assert!(f.outgoing.is_none());
        assert_eq!(f.mix, 1.0);
    }

    #[test]
    fn clip_transition_overrides_the_layer() {
        let mut c = Composition::new(640, 360, 1, 3);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.set_clip(0, 1, generator(GeneratorKind::Rings));
        c.set_clip(0, 2, generator(GeneratorKind::Plasma));
        c.layers[0].transition_secs = 1.0;
        c.clip_mut(0, 1).unwrap().transition =
            ClipTransition::Own { style: TransitionStyle::Crossfade, length: Span::Seconds(4.0) };
        c.clip_mut(0, 2).unwrap().transition = ClipTransition::Layer.with_style(1); // Cut
        c.trigger(0, 0, 0.0);
        c.tick(5.0, 0.0);
        c.trigger(0, 1, 10.0);
        let f = c.layers[0].frame(11.0, 0.0).unwrap();
        assert!((f.mix - 0.25).abs() < 1e-6, "4 s, not the layer's 1 s");
        assert!(f.crossfade);
        assert!((f.weights.0 - 0.75).abs() < 1e-6 && (f.weights.1 - 0.25).abs() < 1e-6);
        c.trigger(0, 2, 11.0);
        let f = c.layers[0].frame(11.0, 0.0).unwrap();
        assert!(f.outgoing.is_none(), "a cut, even mid-fade");
        // Back to clip 0, on Layer: the layer's 1 s.
        c.trigger(0, 0, 20.0);
        assert!((c.layers[0].frame(20.5, 0.0).unwrap().mix - 0.5).abs() < 1e-6);
    }

    #[test]
    fn clip_transition_in_bars_follows_the_tempo() {
        let mut c = Composition::new(640, 360, 1, 2);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.set_clip(0, 1, generator(GeneratorKind::Rings));
        c.clip_mut(0, 1).unwrap().transition =
            ClipTransition::Own { style: TransitionStyle::Crossfade, length: Span::Bars(1.0) };
        c.tick(0.0, 0.0);
        c.trigger(0, 0, 0.0);
        c.tick(10.0, 8.0);
        c.trigger(0, 1, 10.0);
        // Progress counts beats, whatever the seconds say.
        let f = c.layers[0].frame(100.0, 10.0).unwrap();
        assert!((f.mix - 0.5).abs() < 1e-6);
        c.tick(100.0, 12.0);
        assert!(c.layers[0].fade.is_none());
    }

    #[test]
    fn fade_out_then_in_shows_one_clip_at_a_time() {
        let mut c = Composition::new(640, 360, 1, 2);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.set_clip(0, 1, generator(GeneratorKind::Rings));
        c.clip_mut(0, 1).unwrap().transition = ClipTransition::Layer.with_style(3).with_length(Span::Seconds(2.0));
        c.trigger(0, 0, 0.0);
        c.trigger(0, 1, 10.0);
        let f = c.layers[0].frame(10.5, 0.0).unwrap();
        assert!(!f.crossfade);
        assert!((f.weights.0 - 0.5).abs() < 1e-6 && f.weights.1 == 0.0);
        let f = c.layers[0].frame(11.5, 0.0).unwrap();
        assert!(f.weights.0 == 0.0 && (f.weights.1 - 0.5).abs() < 1e-6);
    }

    #[test]
    fn shader_transition_fades_like_a_crossfade_and_hands_its_shader_out() {
        let mut c = Composition::new(640, 360, 1, 2);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.set_clip(0, 1, generator(GeneratorKind::Rings));
        c.layers[0].transition_secs = 1.0;
        let clip = c.clip_mut(0, 1).unwrap();
        clip.transition = ClipTransition::Layer.with_style(2).with_length(Span::Bars(1.0)).with_shader("glt-Cube");
        assert_eq!(clip.transition.length(), Some(Span::Bars(1.0)), "the length carries over");
        assert!(clip.transition.has_length() && clip.transition.style_index().is_none());
        // Saved with its settings, and read back.
        clip.transition.shader_mut().unwrap().params.insert("persp".into(), crate::Param::new(0.25));
        let back: Clip = serde_json::from_str(&serde_json::to_string(&*clip).unwrap()).unwrap();
        assert_eq!(back.transition, clip.transition);
        assert_eq!(back.transition.shader().and_then(|fx| fx.param("persp")).map(|p| p.value), Some(0.25));

        c.trigger(0, 0, 0.0);
        c.tick(1.0, 2.0);
        c.trigger(0, 1, 1.0);
        // One bar is four beats: two beats in is halfway.
        let f = c.layers[0].frame(1.5, 4.0).unwrap();
        assert_eq!(f.shader.map(|fx| fx.kind.as_str()), Some("glt-Cube"));
        assert!(f.crossfade && (f.mix - 0.5).abs() < 1e-6, "sound crossfades: {f:?}");
        assert!(f.outgoing.is_some());
        // Done: only the incoming clip, no shader.
        c.tick(3.0, 8.0);
        let f = c.layers[0].frame(3.0, 8.0).unwrap();
        assert!(f.shader.is_none() && f.outgoing.is_none());
        // Picking another transition mid-fade falls back to the crossfade for the rest of it.
        c.trigger(0, 0, 4.0);
        c.tick(6.0, 12.0);
        c.trigger(0, 1, 6.0);
        c.clip_mut(0, 1).unwrap().transition = ClipTransition::Layer;
        let f = c.layers[0].frame(6.1, 13.0).unwrap();
        assert!(f.shader.is_none() && f.crossfade);
        // Clearing the layer uses the layer's transition, not the clip's shader.
        c.tick(20.0, 40.0);
        c.clip_mut(0, 1).unwrap().transition = ClipTransition::Layer.with_shader("glt-Cube");
        c.clear_layer(0, 20.0);
        assert!(c.layers[0].frame(20.5, 41.0).unwrap().shader.is_none());
    }

    #[test]
    fn clip_transition_saved_only_when_set() {
        let mut clip = Clip::new(ClipId(1), generator(GeneratorKind::Plasma));
        let json = serde_json::to_string(&clip).unwrap();
        assert!(!json.contains("transition"));
        clip.transition = ClipTransition::Layer.with_style(2);
        let back: Clip = serde_json::from_str(&serde_json::to_string(&clip).unwrap()).unwrap();
        assert_eq!(
            back.transition,
            ClipTransition::Own { style: TransitionStyle::Crossfade, length: Span::Seconds(2.0) }
        );
        assert_eq!(ClipTransition::Layer.with_length(Span::Bars(1.0)), ClipTransition::Layer);
        assert!(!ClipTransition::Layer.with_style(1).has_length());
    }

    #[test]
    fn clear_with_transition_fades_out() {
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.layers[0].transition_secs = 1.0;
        c.trigger(0, 0, 0.0);
        c.tick(2.0, 0.0);
        c.clear_layer(0, 2.0);
        let f = c.layers[0].frame(2.25, 0.0).unwrap();
        assert!(f.incoming.is_none());
        assert!(f.outgoing.is_some());
        assert!((f.mix - 0.25).abs() < 1e-6);
        c.tick(3.5, 0.0);
        assert!(c.layers[0].frame(3.5, 0.0).is_none());
    }

    #[test]
    fn speed_scales_clip_time() {
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.clip_mut(0, 0).unwrap().speed = 2.0;
        c.trigger(0, 0, 1.0);
        assert_eq!(c.layers[0].frame(2.0, 0.0).unwrap().incoming.unwrap().1, 2.0);
    }

    #[test]
    fn removing_a_playing_clip_stops_the_layer() {
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.trigger(0, 0, 0.0);
        c.remove_clip(0, 0);
        assert!(c.layers[0].frame(1.0, 0.0).is_none());
    }

    #[test]
    fn solo_and_bypass_filter_visible_layers() {
        let mut c = Composition::new(640, 360, 3, 1);
        c.layers[0].bypass = true;
        assert_eq!(c.visible_layers().map(|(i, _)| i).collect::<Vec<_>>(), vec![1, 2]);
        c.layers[2].solo = true;
        assert_eq!(c.visible_layers().map(|(i, _)| i).collect::<Vec<_>>(), vec![2]);
    }

    #[test]
    fn columns_and_layers_stay_rectangular() {
        let mut c = Composition::new(640, 360, 2, 2);
        c.add_column();
        assert!(c.layers.iter().all(|l| l.clips.len() == 3));
        let id = c.set_clip(1, 2, generator(GeneratorKind::Noise)).unwrap();
        c.trigger(1, 2, 0.0);
        c.remove_column(2);
        assert!(c.layers.iter().all(|l| l.clips.len() == 2));
        assert!(c.find_clip(id).is_none());
        assert!(c.layers[1].active.is_none());
    }

    #[test]
    fn move_clip_swaps_slots() {
        let mut c = Composition::new(640, 360, 2, 2);
        let a = c.set_clip(0, 0, generator(GeneratorKind::Plasma)).unwrap();
        let b = c.set_clip(1, 1, generator(GeneratorKind::Rings)).unwrap();
        c.move_clip((0, 0), (1, 1));
        assert_eq!(c.find_clip(a), Some((1, 1)));
        assert_eq!(c.find_clip(b), Some((0, 0)));
    }

    #[test]
    fn json_round_trip_keeps_ids_unique() {
        let mut c = Composition::demo();
        c.trigger(0, 0, 0.0);
        let json = c.to_json().unwrap();
        let mut back = Composition::from_json(&json).unwrap();
        assert_eq!(back.layers.len(), c.layers.len());
        assert!(back.layers[0].active.is_none(), "playback state is not saved");
        let new_id = back.set_clip(3, 7, generator(GeneratorKind::Plasma)).unwrap();
        assert!(c.all_clips().all(|clip| clip.id != new_id));
    }

    #[test]
    fn effects_and_modulation_survive_json() {
        use crate::ModSource;
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.clip_mut(0, 0).unwrap().mods[1].source = ModSource::Bass;
        c.layers[0].effects.push(Effect::new("blur"));
        c.layers[0].opacity_mod.source = ModSource::Pulse;
        c.effects.push(Effect::new("invert"));
        let back = Composition::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(back.clip(0, 0).unwrap().mods[1].source, ModSource::Bass);
        assert_eq!(back.layers[0].effects, c.layers[0].effects);
        assert_eq!(back.layers[0].opacity_mod.source, ModSource::Pulse);
        assert_eq!(back.effects, c.effects);
    }

    #[test]
    fn version_1_files_without_modulation_still_load() {
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        let mut v: serde_json::Value = serde_json::from_str(&c.to_json().unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("effects");
        v.as_object_mut().unwrap().remove("master_mod");
        v.as_object_mut().unwrap().remove("reactivity");
        let layer = v["layers"][0].as_object_mut().unwrap();
        layer.remove("effects");
        layer.remove("opacity_mod");
        v["layers"][0]["clips"][0].as_object_mut().unwrap().remove("mods");
        let back = Composition::from_json(&v.to_string()).unwrap();
        assert!(back.layers[0].effects.is_empty());
        assert!(!back.clip(0, 0).unwrap().mods[0].is_active());
        assert_eq!(back.reactivity, 1.0);
    }

    #[test]
    fn modulated_values() {
        use crate::ModSource;
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        let clip = c.clip_mut(0, 0).unwrap();
        clip.params = [0.0; PARAM_COUNT];
        clip.mods[2] = Modulation { source: ModSource::Treble, amount: 0.5, beats: 1.0, ..Default::default() };
        let inputs = ModInputs { beat: 0.0, bands: [0.0, 0.0, 0.0, 1.0], ..Default::default() };
        assert_eq!(c.clip(0, 0).unwrap().param_values(&inputs), [0.0, 0.0, 0.5, 0.0]);
        c.layers[0].opacity = 0.2;
        c.layers[0].opacity_mod =
            Modulation { source: ModSource::Treble, amount: -1.0, beats: 1.0, ..Default::default() };
        assert_eq!(c.layers[0].opacity_value(&inputs), 0.0);
        assert_eq!(c.master_value(&inputs), 1.0);
    }

    #[test]
    fn decks_keep_their_own_columns_and_clips() {
        let mut c = Composition::new(640, 360, 2, 3);
        let a = c.set_clip(0, 0, generator(GeneratorKind::Plasma)).unwrap();
        let second = c.add_deck();
        assert_eq!((second, c.current_deck), (1, 1));
        assert_eq!(c.columns.len(), 3, "a new deck copies the open deck's column count");
        assert!(c.clip(0, 0).is_none());
        let b = c.set_clip(1, 2, generator(GeneratorKind::Rings)).unwrap();
        c.add_column();

        c.switch_deck(0);
        assert_eq!(c.columns.len(), 3);
        assert_eq!(c.clip(0, 0).map(|x| x.id), Some(a));
        assert!(c.find_clip(b).is_none());
        c.switch_deck(1);
        assert_eq!(c.columns.len(), 4);
        assert_eq!(c.find_clip(b), Some((1, 2)));
        let ids: Vec<ClipId> = c.every_clip().map(|x| x.id).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&a) && ids.contains(&b));
    }

    #[test]
    fn playing_clips_survive_a_deck_switch_until_replaced() {
        let mut c = Composition::new(640, 360, 1, 2);
        let a = c.set_clip(0, 0, generator(GeneratorKind::Plasma)).unwrap();
        c.trigger(0, 0, 0.0);
        c.add_deck();
        c.tick(1.0, 0.0);
        let frame = c.layers[0].frame(1.0, 0.0).expect("still playing after the switch");
        assert_eq!(frame.incoming.unwrap().0.id, a);
        assert!(c.all_clips().any(|x| x.id == a), "held clips are drawn");
        assert_eq!(c.layers[0].playing_column(), None, "but not shown in the new deck's grid");

        let b = c.set_clip(0, 1, generator(GeneratorKind::Rings)).unwrap();
        c.trigger(0, 1, 2.0);
        c.tick(2.0, 0.0);
        assert!(c.layers[0].held.is_empty());
        assert_eq!(c.layers[0].frame(2.0, 0.0).unwrap().incoming.unwrap().0.id, b);

        // Going back to a deck whose clip is still playing doesn't keep a duplicate.
        c.switch_deck(0);
        c.trigger(0, 0, 3.0);
        c.switch_deck(1);
        c.switch_deck(0);
        assert!(c.layers[0].held.is_empty());
        assert_eq!(c.all_clips().filter(|x| x.id == a).count(), 1);
    }

    #[test]
    fn layers_added_or_removed_apply_to_every_deck() {
        let mut c = Composition::new(640, 360, 2, 2);
        c.add_deck();
        c.set_clip(1, 0, generator(GeneratorKind::Bars));
        c.switch_deck(0);
        c.add_layer();
        c.remove_layer(0);
        c.switch_deck(1);
        assert_eq!(c.layers.len(), 2);
        assert!(c.layers.iter().all(|l| l.clips.len() == 2));
        assert!(c.clip(0, 0).is_some(), "layer 2's clip moved down with its layer");
    }

    #[test]
    fn removing_decks() {
        let mut c = Composition::new(640, 360, 1, 1);
        c.remove_deck(0);
        assert_eq!(c.decks.len(), 1, "the last deck stays");
        c.add_deck();
        c.add_deck();
        c.rename_deck(2, " Encore ");
        c.remove_deck(2);
        assert_eq!(c.decks.len(), 2);
        assert_eq!(c.current_deck, 1);
        c.switch_deck(0);
        c.remove_deck(1);
        assert_eq!((c.decks.len(), c.current_deck), (1, 0));
    }

    #[test]
    fn decks_survive_json_and_old_files_get_one() {
        let mut c = Composition::new(640, 360, 1, 2);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        c.add_deck();
        c.rename_deck(1, "Encore");
        let b = c.set_clip(0, 1, generator(GeneratorKind::Rings)).unwrap();
        c.switch_deck(0);
        let mut back = Composition::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(back.decks.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Deck 1", "Encore"]);
        assert_eq!(back.current_deck, 0);
        back.switch_deck(1);
        assert_eq!(back.find_clip(b), Some((0, 1)));
        let fresh = back.set_clip(0, 0, generator(GeneratorKind::Noise)).unwrap();
        assert!(c.every_clip().all(|x| x.id != fresh), "ids stay unique across decks");

        let mut v: serde_json::Value = serde_json::from_str(&c.to_json().unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("decks");
        v.as_object_mut().unwrap().remove("current_deck");
        let old = Composition::from_json(&v.to_string()).unwrap();
        assert_eq!(old.decks.len(), 1);
        assert!(old.clip(0, 0).is_some());
    }

    fn video() -> ClipSource {
        ClipSource::Video { path: "loop.mov".into() }
    }

    #[test]
    fn video_loops_over_its_length_at_speed() {
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, video());
        let clip = c.clip_mut(0, 0).unwrap();
        clip.media_secs = Some(4.0);
        clip.speed = 2.0;
        c.trigger(0, 0, 0.0);
        let t = c.layers[0].frame(3.0, 0.0).unwrap().incoming.unwrap().1;
        assert!((t - 2.0).abs() < 1e-9, "6 s of media wraps to 2 s, got {t}");
    }

    fn trimmed(media: f64, from: f64, to: f64) -> Composition {
        let mut c = Composition::new(640, 360, 1, 1);
        c.bpm = 120.0;
        c.set_clip(0, 0, video());
        let clip = c.clip_mut(0, 0).unwrap();
        clip.media_secs = Some(media);
        clip.set_range(from, to);
        c
    }

    fn at(c: &Composition, now: f64) -> f64 {
        c.layers[0].frame(now, c.beat_at(now)).unwrap().incoming.unwrap().1
    }

    #[test]
    fn in_and_out_points_trim_a_loop() {
        let mut c = trimmed(20.0, 4.0, 12.0);
        c.trigger(0, 0, 0.0);
        assert!((at(&c, 0.0) - 4.0).abs() < 1e-9, "starts at the In point");
        assert!((at(&c, 7.0) - 11.0).abs() < 1e-9);
        assert!((at(&c, 9.0) - 5.0).abs() < 1e-9, "loops back to the In point");
    }

    #[test]
    fn bounce_stays_inside_the_range() {
        let mut c = trimmed(20.0, 2.0, 6.0);
        c.clip_mut(0, 0).unwrap().play_mode = PlayMode::Bounce;
        c.trigger(0, 0, 0.0);
        assert!((at(&c, 5.0) - 5.0).abs() < 1e-9, "one second back from the Out point");
        assert!((at(&c, 9.0) - 3.0).abs() < 1e-9, "forward again");
    }

    #[test]
    fn beat_sync_fits_the_range_to_the_beats() {
        let mut c = trimmed(20.0, 3.0, 9.0);
        c.clip_mut(0, 0).unwrap().sync_beats = Some(8.0);
        c.trigger(0, 0, 0.0);
        // 8 beats at 120 BPM = 4 s for the 6 s range, so 1 s in is 1.5 s past the In point.
        assert!((at(&c, 1.0) - 4.5).abs() < 1e-9);
    }

    #[test]
    fn set_range_keeps_points_in_order_and_unsets_the_ends() {
        let c = trimmed(10.0, 0.0, 10.0);
        let clip = c.clip(0, 0).unwrap();
        assert_eq!((clip.in_secs, clip.out_secs), (None, None));
        let mut c = trimmed(10.0, 8.0, 3.0);
        let clip = c.clip_mut(0, 0).unwrap();
        let (a, b) = clip.range().unwrap();
        assert!(a == 8.0 && (b - 8.05).abs() < 1e-9, "out can't go before in: {a} {b}");
        clip.set_range(-5.0, 50.0);
        assert_eq!(clip.range(), Some((0.0, 10.0)));
    }

    #[test]
    fn cues_set_at_the_playhead_and_jump() {
        let mut c = trimmed(20.0, 0.0, 20.0);
        c.trigger(0, 0, 0.0);
        // An unset cue is set where the playhead is.
        assert!(c.trigger_cue(0, 0, 2, 3.0));
        assert_eq!(c.clip(0, 0).unwrap().cues[2], Some(3.0));
        // Later, triggering it jumps back there and plays on.
        assert!(!c.trigger_cue(0, 0, 2, 10.0));
        assert!((at(&c, 10.0) - 3.0).abs() < 1e-9);
        assert!((at(&c, 11.5) - 4.5).abs() < 1e-9);
        // The launch clock is untouched, so modulation keeps its grid.
        assert_eq!(c.layers[0].active.unwrap().started_at, 0.0);
    }

    #[test]
    fn a_cue_launches_a_stopped_clip_from_there() {
        let mut c = trimmed(60.0, 0.0, 60.0);
        c.clip_mut(0, 0).unwrap().cues[0] = Some(30.0);
        c.trigger_cue(0, 0, 0, 5.0);
        assert!((at(&c, 5.0) - 30.0).abs() < 1e-9);
        assert!((at(&c, 6.0) - 31.0).abs() < 1e-9);
    }

    #[test]
    fn a_cue_outside_the_range_lands_on_the_nearest_point() {
        let mut c = trimmed(20.0, 10.0, 15.0);
        c.clip_mut(0, 0).unwrap().cues[1] = Some(4.0);
        c.trigger_cue(0, 0, 1, 0.0);
        assert!((at(&c, 0.0) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn play_once_ends_a_pass_after_a_jump() {
        let mut c = trimmed(10.0, 0.0, 10.0);
        c.clip_mut(0, 0).unwrap().play_mode = PlayMode::OnceClear;
        c.trigger(0, 0, 0.0);
        c.seek(0, 0, 8.0, 1.0);
        c.tick(2.0, c.beat_at(2.0));
        assert!(c.layers[0].active.is_some(), "still 1 s to go");
        c.tick(3.5, c.beat_at(3.5));
        assert!(c.layers[0].active.is_none(), "cleared at the end");
    }

    #[test]
    fn layer_cue_acts_on_the_playing_clip() {
        let mut c = trimmed(20.0, 0.0, 20.0);
        c.clip_mut(0, 0).unwrap().cues[4] = Some(12.0);
        assert!(!c.trigger_layer_cue(0, 4, 0.0), "nothing playing: nothing happens");
        assert!(c.layers[0].active.is_none());
        c.trigger(0, 0, 0.0);
        c.trigger_layer_cue(0, 4, 1.0);
        assert!((at(&c, 1.0) - 12.0).abs() < 1e-9);
    }

    #[test]
    fn in_out_and_cues_survive_save_and_old_files_load() {
        let mut c = trimmed(20.0, 2.0, 9.0);
        c.clip_mut(0, 0).unwrap().cues[3] = Some(5.0);
        let back: Composition = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        let clip = back.clip(0, 0).unwrap();
        assert_eq!((clip.in_secs, clip.out_secs, clip.cues[3]), (Some(2.0), Some(9.0), Some(5.0)));
        let plain = serde_json::to_string(&trimmed(20.0, 0.0, 20.0)).unwrap();
        assert!(!plain.contains("cues") && !plain.contains("in_secs"), "unset values aren't saved");
    }

    #[test]
    fn beat_sync_stretches_a_clip_to_the_beat() {
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, video());
        let clip = c.clip_mut(0, 0).unwrap();
        clip.media_secs = Some(4.0);
        clip.sync_beats = Some(8.0);
        clip.speed = 3.0; // ignored while synced
        c.tick(10.0, 100.0);
        c.trigger(0, 0, 10.0);
        // Two beats in: a quarter of the way through the 4 s clip.
        let t = c.layers[0].frame(11.0, 102.0).unwrap().incoming.unwrap().1;
        assert!((t - 1.0).abs() < 1e-9, "got {t}");
        // The launch beat is extrapolated from the last tick at the composition's tempo.
        c.tick(20.0, 120.0);
        c.trigger(0, 0, 20.5);
        assert_eq!(c.layers[0].active.unwrap().started_beat, 121.0);
    }

    #[test]
    fn play_once_and_clear_empties_the_layer() {
        let mut c = Composition::new(640, 360, 1, 1);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        let clip = c.clip_mut(0, 0).unwrap();
        clip.play_mode = PlayMode::OnceClear;
        clip.duration = Some(2.0);
        c.trigger(0, 0, 0.0);
        c.tick(1.0, 2.0);
        assert!(c.layers[0].active.is_some());
        c.tick(2.5, 5.0);
        assert!(c.layers[0].active.is_none());

        c.clip_mut(0, 0).unwrap().play_mode = PlayMode::OnceHold;
        c.trigger(0, 0, 3.0);
        c.tick(10.0, 20.0);
        let t = c.layers[0].frame(10.0, 20.0).unwrap().incoming.unwrap().1;
        assert!(t > 1.99 && t < 2.0, "holds the last frame, got {t}");
    }

    #[test]
    fn insert_column_shifts_clips_and_renumbers_default_names() {
        let mut c = Composition::demo();
        c.columns[2].name = "Drop".into();
        let noise = c.clip(0, 2).unwrap().id;
        c.insert_column(1);
        assert_eq!(c.columns.len(), 9);
        assert!(c.clip(0, 1).is_none());
        assert_eq!(c.clip(0, 3).unwrap().id, noise);
        let names: Vec<&str> = c.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["1", "2", "3", "Drop", "5", "6", "7", "8", "9"]);
        assert!(c.layers.iter().all(|l| l.clips.len() == 9));
    }

    #[test]
    fn clear_column_removes_its_clips_only() {
        let mut c = Composition::demo();
        c.trigger_column(1, 0.0);
        c.clear_column(1, 1.0);
        assert_eq!(c.columns.len(), 8);
        assert!(c.layers.iter().all(|l| l.clips[1].is_none() && l.active.is_none()));
        assert!(c.clip(0, 0).is_some());
    }

    #[test]
    fn pasted_clip_is_its_own_clip() {
        let mut c = Composition::demo();
        c.clip_mut(0, 0).unwrap().effects.push(Effect::new("blur"));
        c.clip_mut(0, 0).unwrap().color = Some(3);
        let src = c.clip(0, 0).unwrap().clone();
        let id = c.paste_clip(3, 5, &src).unwrap();
        let pasted = c.clip(3, 5).unwrap();
        assert_ne!(id, src.id);
        assert_eq!((pasted.name.as_str(), pasted.color, pasted.params), (src.name.as_str(), Some(3), src.params));
        assert_ne!(pasted.effects[0].uid, src.effects[0].uid);
        assert!(c.paste_clip(9, 0, &src).is_none());
    }

    #[test]
    fn duplicated_layer_and_deck_get_fresh_clips() {
        let mut c = Composition::demo();
        c.add_deck();
        c.set_clip(1, 0, ClipSource::Generator { kind: GeneratorKind::Plasma });
        c.switch_deck(0);
        c.trigger(1, 0, 0.0);
        let at = c.duplicate_layer(1).unwrap();
        assert_eq!(at, 2);
        assert_eq!(c.layers.len(), 5);
        assert_eq!(c.layers[2].name, "Layer 2 copy");
        assert!(c.layers[2].active.is_none() && c.layers[1].active.is_some());
        assert_eq!(c.layers[2].blend, c.layers[1].blend);
        assert_ne!(c.clip(2, 0).unwrap().id, c.clip(1, 0).unwrap().id);
        assert_eq!(c.clip(2, 0).unwrap().name, c.clip(1, 0).unwrap().name);
        c.switch_deck(1);
        assert_eq!(c.layers.iter().map(|l| l.clips.len()).collect::<Vec<_>>(), vec![c.columns.len(); 5]);
        assert!(c.clip(1, 0).is_some() && c.clip(2, 0).is_some(), "the other deck's row is copied too");
        c.switch_deck(0);

        let d = c.duplicate_deck(0).unwrap();
        assert_eq!((d, c.decks.len(), c.current_deck), (1, 3, 0));
        assert_eq!(c.decks[1].name, format!("{} copy", c.decks[0].name));
        let original = c.clip(0, 0).unwrap().id;
        c.switch_deck(1);
        assert_ne!(c.clip(0, 0).unwrap().id, original);
        let mut ids: Vec<u64> = c.every_clip().map(|c| c.id.0).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "no two clips share an id");
    }

    #[test]
    fn group_column_and_clear_leave_other_layers_alone() {
        let mut c = Composition::demo();
        let g = c.group_layers(&[1, 2]).unwrap();
        c.trigger_column(0, 0.0);
        let below = c.layers[0].active.map(|p| p.clip_id);
        assert!(below.is_some());
        // Column 3: layer 2 has a clip there, layer 1 doesn't and is cleared.
        c.trigger_group_column(g, 3, 1.0);
        assert_eq!(c.layers[2].playing_column(), Some(3));
        assert!(c.layers[1].active.is_none());
        assert_eq!(c.layers[0].active.map(|p| p.clip_id), below, "outside the group nothing changes");
        c.clear_group(g, 2.0);
        assert!(c.layers[2].active.is_none());
        assert_eq!(c.layers[0].active.map(|p| p.clip_id), below);
        c.trigger_group_column(g, 99, 3.0);
    }

    #[test]
    fn folded_is_saved_only_when_set() {
        let mut c = Composition::demo();
        let g = c.group_layers(&[1, 2]).unwrap();
        let plain = serde_json::to_string(&c).unwrap();
        assert!(!plain.contains("folded"));
        c.layers[0].folded = true;
        c.groups[g].folded = true;
        let back: Composition = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(back.layers[0].folded && back.groups[g].folded && !back.layers[1].folded);
    }

    #[test]
    fn syphon_outputs_are_saved_and_follow_their_layer() {
        let mut c = Composition::demo();
        let g = c.group_layers(&[1, 2]).unwrap();
        assert!(!serde_json::to_string(&c).unwrap().contains("syphon"), "not saved while off");
        c.layers[0].syphon = true;
        c.groups[g].syphon = true;
        let mut back: Composition = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(back.layers[0].syphon && back.groups[g].syphon && !back.layers[1].syphon);

        // A copy isn't sent until asked, and a moved layer stays sent.
        let copy = back.duplicate_layer(0).unwrap();
        assert!(back.layers[0].syphon && !back.layers[copy].syphon);
        let name = back.layers[0].name.clone();
        back.move_layer(0, copy);
        let moved = back.layers.iter().find(|l| l.name == name).unwrap();
        assert!(moved.syphon);
        assert_eq!(back.layers.iter().filter(|l| l.syphon).count(), 1);
    }

    #[test]
    fn groups_bypass_and_solo_their_layers() {
        let mut c = Composition::new(640, 360, 4, 1);
        let g = c.group_layers(&[1, 2]).unwrap();
        assert_eq!(c.group_members(g), vec![1, 2]);
        c.groups[g].bypass = true;
        assert_eq!(c.visible_layers().map(|(i, _)| i).collect::<Vec<_>>(), vec![0, 3]);
        c.groups[g].bypass = false;
        c.groups[g].solo = true;
        assert_eq!(c.visible_layers().map(|(i, _)| i).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn joining_a_group_keeps_its_layers_together() {
        let mut c = Composition::new(640, 360, 5, 1);
        c.layers[4].name = "top".into();
        let g = c.group_layers(&[0, 1]).unwrap();
        let at = c.set_layer_group(4, Some(g));
        assert_eq!(at, 2);
        assert_eq!(c.layers[2].name, "top");
        assert_eq!(c.group_members(g), vec![0, 1, 2]);
        // Leaving the last layer of a group removes the group.
        for l in [0, 0, 0] {
            c.set_layer_group(c.group_members(0).first().copied().unwrap_or(l), None);
        }
        assert!(c.groups.is_empty());
        assert!(c.layers.iter().all(|l| l.group.is_none()));
    }

    #[test]
    fn moving_a_layer_moves_its_clips_in_other_decks() {
        let mut c = Composition::new(640, 360, 3, 1);
        c.add_deck();
        let id = c.set_clip(0, 0, generator(GeneratorKind::Bars)).unwrap();
        c.switch_deck(0);
        c.move_layer(0, 2);
        c.switch_deck(1);
        assert_eq!(c.find_clip(id), Some((2, 0)));
    }

    #[test]
    fn crossfader_fades_its_sides() {
        let mut c = Composition::new(640, 360, 3, 1);
        c.layers[0].crossfade = CrossfadeSide::A;
        c.layers[1].crossfade = CrossfadeSide::B;
        let inputs = ModInputs::default();
        c.crossfader.position = 0.25;
        let gains: Vec<f32> = c.layers.iter().map(|l| c.layer_opacity(l, &inputs)).collect();
        assert_eq!(gains, vec![0.75, 0.25, 1.0]);
        c.crossfader.curve = CrossfadeCurve::FullCentre;
        let gains: Vec<f32> = c.layers.iter().map(|l| c.layer_opacity(l, &inputs)).collect();
        assert_eq!(gains, vec![1.0, 0.5, 1.0]);
    }

    #[test]
    fn playback_groups_and_crossfader_survive_json() {
        let mut c = Composition::new(640, 360, 3, 1);
        c.set_clip(0, 0, generator(GeneratorKind::Plasma));
        let clip = c.clip_mut(0, 0).unwrap();
        clip.play_mode = PlayMode::Bounce;
        clip.sync_beats = Some(16.0);
        clip.duration = Some(12.0);
        let g = c.group_layers(&[1, 2]).unwrap();
        c.groups[g].name = "Visuals".into();
        c.groups[g].effects.push(Effect::new("blur"));
        c.layers[0].crossfade = CrossfadeSide::B;
        c.crossfader.position = 0.8;
        let back = Composition::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(back.clip(0, 0), c.clip(0, 0));
        assert_eq!(back.groups, c.groups);
        assert_eq!(back.layers[2].group, Some(g));
        assert_eq!(back.layers[0].crossfade, CrossfadeSide::B);
        assert_eq!(back.crossfader, c.crossfader);
    }

    #[test]
    fn media_detection_by_extension() {
        assert!(matches!(ClipSource::from_path(Path::new("a/b.PNG")), Some(ClipSource::Image { .. })));
        assert!(matches!(ClipSource::from_path(Path::new("loop.mov")), Some(ClipSource::Video { .. })));
        assert!(ClipSource::from_path(Path::new("notes.txt")).is_none());
    }

    #[test]
    fn live_sources_are_named_after_their_device_or_app() {
        let mut c = Composition::new(640, 360, 1, 3);
        let cam = ClipSource::Camera { device: "FaceTime HD Camera".into(), device_id: String::new() };
        c.set_clip(0, 0, cam.clone());
        c.set_clip(0, 1, ClipSource::Syphon { app: "Synesthesia".into(), server: "Synesthesia".into() });
        c.set_clip(0, 2, ClipSource::Syphon { app: "TouchDesigner".into(), server: "TDSyphonSpoutOut".into() });
        assert_eq!(c.clip(0, 0).unwrap().name, "FaceTime HD Camera");
        assert_eq!(c.clip(0, 1).unwrap().name, "Synesthesia");
        assert_eq!(c.clip(0, 2).unwrap().name, "TouchDesigner - TDSyphonSpoutOut");
        assert!(cam.is_live() && cam.media_path().is_none());

        let back = Composition::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(back.layers, c.layers);
        assert!(!c.to_json().unwrap().contains("device_id"), "an unknown id isn't saved");

        let isf = ClipSource::syphon_from_label("ISFEditor - ISF Test App");
        assert_eq!(isf, ClipSource::Syphon { app: "ISFEditor".into(), server: "ISF Test App".into() });
        assert_eq!(isf.live_name().unwrap(), "ISFEditor - ISF Test App");
        assert_eq!(ClipSource::syphon_from_label("Synesthesia").live_name().unwrap(), "Synesthesia");
    }

    #[test]
    fn autopilot_launches_the_next_clip_at_the_end_of_a_pass() {
        let mut c = Composition::new(64, 64, 1, 4);
        for col in [0, 1, 3] {
            c.set_clip(0, col, ClipSource::Generator { kind: GeneratorKind::ALL[0] });
            c.clip_mut(0, col).unwrap().duration = Some(2.0);
        }
        c.clip_mut(0, 1).unwrap().autopilot = Autopilot::Next;
        c.tick(0.0, 0.0);
        c.trigger(0, 1, 0.0);
        c.tick(1.9, 3.8);
        assert_eq!(c.layers[0].playing_column(), Some(1));
        c.tick(2.01, 4.02);
        assert_eq!(c.layers[0].playing_column(), Some(3));
        // Column 3 has no autopilot: it keeps looping.
        c.tick(10.0, 20.0);
        assert_eq!(c.layers[0].playing_column(), Some(3));
    }

    #[test]
    fn autopilot_keeps_beat_synced_clips_on_the_grid() {
        let mut c = Composition::new(64, 64, 1, 2);
        for col in [0, 1] {
            c.set_clip(0, col, ClipSource::Generator { kind: GeneratorKind::ALL[0] });
            c.clip_mut(0, col).unwrap().sync_beats = Some(4.0);
        }
        c.clip_mut(0, 0).unwrap().autopilot = Autopilot::Next;
        c.tick(0.0, 0.0);
        c.trigger(0, 0, 0.0);
        c.tick(2.01, 4.02);
        let p = c.layers[0].active.unwrap();
        assert_eq!(c.layers[0].column_of(p.clip_id), Some(1));
        assert_eq!(p.started_beat, 4.0);
    }

    #[test]
    fn autopilot_wins_over_play_once_and_clear() {
        let mut c = Composition::new(64, 64, 1, 2);
        for col in [0, 1] {
            c.set_clip(0, col, ClipSource::Generator { kind: GeneratorKind::ALL[0] });
            c.clip_mut(0, col).unwrap().duration = Some(1.0);
        }
        let first = c.clip_mut(0, 0).unwrap();
        first.play_mode = PlayMode::OnceClear;
        first.autopilot = Autopilot::Next;
        c.trigger(0, 0, 0.0);
        c.tick(1.5, 3.0);
        assert_eq!(c.layers[0].playing_column(), Some(1));
    }

    #[test]
    fn toggle_clips_clear_when_launched_again() {
        let mut c = Composition::new(64, 64, 1, 2);
        c.set_clip(0, 0, ClipSource::Generator { kind: GeneratorKind::ALL[0] });
        c.clip_mut(0, 0).unwrap().trigger = TriggerStyle::Toggle;
        c.trigger(0, 0, 0.0);
        assert_eq!(c.layers[0].playing_column(), Some(0));
        c.trigger(0, 0, 1.0);
        assert_eq!(c.layers[0].playing_column(), None);
        c.trigger(0, 0, 2.0);
        assert_eq!(c.layers[0].playing_column(), Some(0));
    }

    #[test]
    fn piano_clips_clear_on_release_and_keep_velocity() {
        let mut c = Composition::new(64, 64, 1, 2);
        for col in [0, 1] {
            c.set_clip(0, col, ClipSource::Generator { kind: GeneratorKind::ALL[0] });
        }
        c.clip_mut(0, 0).unwrap().trigger = TriggerStyle::Piano;
        c.trigger_velocity(0, 0, 0.0, 0.5);
        assert_eq!(c.layers[0].frame(0.0, 0.0).unwrap().gains.0, 0.5);
        // Releasing a clip that is no longer playing does nothing.
        c.trigger(0, 1, 0.5);
        c.release(0, 0, 1.0);
        assert_eq!(c.layers[0].playing_column(), Some(1));
        c.trigger_velocity(0, 0, 2.0, 1.0);
        c.release(0, 0, 3.0);
        assert_eq!(c.layers[0].playing_column(), None);
        // Saved only when set.
        let json = serde_json::to_string(c.clip(0, 1).unwrap()).unwrap();
        assert!(!json.contains("trigger") && !json.contains("autopilot"), "{json}");
        let json = serde_json::to_string(c.clip(0, 0).unwrap()).unwrap();
        assert!(json.contains("\"trigger\":\"piano\""), "{json}");
    }

    #[test]
    fn layer_router_inputs_save_and_list() {
        let mut c = Composition::new(64, 64, 2, 1);
        c.set_clip(1, 0, ClipSource::Router { input: RouterInput::Layer(0) });
        let back = Composition::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(back.clip(1, 0).unwrap().source, ClipSource::Router { input: RouterInput::Layer(0) });
        assert_eq!(back.clip(1, 0).unwrap().length(), None);
        let all = RouterInput::all(&c);
        assert_eq!(all, [RouterInput::Composition, RouterInput::Layer(1), RouterInput::Layer(0)]);
        assert_eq!(RouterInput::Layer(0).label(&c), c.layers[0].name);
    }
}
