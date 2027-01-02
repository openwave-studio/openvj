//! Effect files in [fosfora](https://github.com/kevinraymond/fosfora)'s format: a `.pfx`
//! file (JSON) that names its settings, a graph of render passes and a finish, and the WGSL
//! shaders those passes run.
//!
//! A file is read as written and turned into the same [`EffectDef`] an ISF file gives, with
//! a [`Pfx`] part holding what ISF has no word for. Everything above the renderer (the
//! library, mapping, presets) then treats it like any other effect; the renderer draws it
//! the way fosfora does (see openvj-render's `fosfora` module).
//!
//! * `inputs`: `Float`, `Bool`, `Color` and `Point2D`, packed into the shader's 16
//!   `param(i)` slots in file order.
//! * `passes`: each a shader drawn into its own picture at `scale` times the output size.
//!   `inputs` name earlier passes (this frame's picture), `prev_inputs` any feedback pass
//!   (last frame's). A `feedback` pass also reads its own last frame; `iterations` runs it
//!   several times a frame. A file without passes has one, its `shader`.
//! * The special input `@backdrop` is the picture under the effect. A file that reads it
//!   is an effect in openVJ; the others are generators and play as clips.
//! * `rates`: settings the shader uses as a speed. The host keeps each one's running total
//!   and hands it over in the slots after the packed settings.
//! * `postprocess`: the finish (bloom, colour fringe, vignette, grain, tone mapping).
//! * `particles`: a GPU particle system drawn over the passes. The section is kept as
//!   written, with the simulation shader it names; openvj-particles gives it its meaning.
//!   A pass that lists `@particles.velocity` reads the particles' velocity picture.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::isf::{EffectDef, InputDef, InputType, PassDef};

/// File extension of fosfora effect files.
pub const EXTENSION: &str = "pfx";

/// Prefix of the ids of fosfora files, which keeps them apart from ISF files of the same
/// name (Tunnel, Pulse, Prism…).
pub const ID_PREFIX: &str = "pfx-";

/// Where the format and the bundled pack come from.
pub const SOURCE: &str = "https://github.com/kevinraymond/fosfora";

/// Slots a file's settings and speed totals pack into (`param(0)` … `param(15)`).
pub const PARAM_SLOTS: usize = 16;

/// Name of the input that stands for the picture under an effect.
const BACKDROP: &str = "@backdrop";

/// Name of the input that stands for the particles' velocity picture.
const PARTICLE_VELOCITY: &str = "@particles.velocity";

/// How many particles a particle piece gets: a multiplier on the count its file asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParticleQuality {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

impl ParticleQuality {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Ultra];

    pub fn multiplier(self) -> f32 {
        match self {
            Self::Low => 0.25,
            Self::Medium => 0.5,
            Self::High => 1.0,
            Self::Ultra => 2.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }
}

/// What a `.pfx` file says beyond its name and settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Pfx {
    pub passes: Vec<Pass>,
    /// Where each packed setting goes: (index into [`EffectDef::inputs`], first slot).
    pub slots: Vec<(usize, usize)>,
    pub rates: Vec<Rate>,
    pub finish: Finish,
    /// Made as an overlay: its transparency is kept.
    pub alpha: bool,
    /// The shader files, for reloading when one changes.
    pub files: Vec<PathBuf>,
    pub particles: Option<Particles>,
}

/// A file's `particles` section.
#[derive(Debug, Clone, PartialEq)]
pub struct Particles {
    /// The section as the file has it.
    pub section: serde_json::Value,
    /// The simulation shader it names, if it names one.
    pub sim: Option<String>,
    /// The shader its reaction-diffusion or trail field names, if it has one.
    pub field: Option<String>,
    /// The folder its pictures are looked up in (under `images/`).
    pub assets: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pass {
    pub name: String,
    /// The shader's file name, for error messages.
    pub shader: String,
    pub wgsl: String,
    /// Size of its picture as a share of the output's.
    pub scale: f32,
    /// What it reads as `input0`, `input1`…
    pub inputs: Vec<PassInput>,
    pub iterations: u32,
    /// Reads its own last frame.
    pub feedback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PassInput {
    /// Another pass's picture: this frame's, or with `prev` last frame's.
    Pass { index: usize, prev: bool },
    /// The picture under the effect.
    Backdrop,
    /// How the particles move, as a picture (fosfora's `@particles.velocity`).
    ParticleVelocity,
}

/// A setting used as a speed (or with `period`, as seconds per cycle): the host adds
/// `value × dt` (or `dt / value`) to a running total each frame and writes it to `dst`.
#[derive(Debug, Clone, PartialEq)]
pub struct Rate {
    pub src: usize,
    pub dst: usize,
    /// 1 for a float, 2 for a point.
    pub width: usize,
    pub period: bool,
}

/// The finish fosfora puts on a piece, with fosfora's defaults.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Finish {
    pub enabled: bool,
    pub bloom_threshold: f32,
    pub bloom_intensity: f32,
    pub vignette: f32,
    /// Colour fringe (chromatic aberration), driven by onsets.
    pub ca_intensity: f32,
    pub grain_intensity: f32,
    /// Grain patterns per second; 0 changes it every frame.
    pub grain_rate: f32,
    pub bloom_enabled: bool,
    pub ca_enabled: bool,
    pub vignette_enabled: bool,
    pub grain_enabled: bool,
    /// "aces" or "linear".
    pub tonemap: String,
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            enabled: true,
            bloom_threshold: 0.8,
            bloom_intensity: 0.35,
            vignette: 0.3,
            ca_intensity: 0.5,
            grain_intensity: 0.5,
            grain_rate: 24.0,
            bloom_enabled: true,
            ca_enabled: true,
            vignette_enabled: true,
            grain_enabled: true,
            tonemap: "aces".to_owned(),
        }
    }
}

impl Finish {
    pub fn linear(&self) -> bool {
        self.tonemap == "linear"
    }
}

#[derive(Deserialize)]
struct FileRepr {
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    shader: String,
    #[serde(default)]
    inputs: Vec<InputRepr>,
    #[serde(default)]
    rates: Vec<RateRepr>,
    #[serde(default)]
    passes: Vec<PassRepr>,
    #[serde(default)]
    postprocess: Option<Finish>,
    #[serde(default)]
    particles: Option<serde_json::Value>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    category: String,
    #[serde(default)]
    alpha: bool,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum InputRepr {
    Float { name: String, default: f32, min: f32, max: f32 },
    Color { name: String, default: [f32; 4] },
    Bool { name: String, default: bool },
    Point2D { name: String, default: [f32; 2], min: [f32; 2], max: [f32; 2] },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RateRepr {
    Name(String),
    Spec {
        param: String,
        #[serde(default)]
        period: bool,
    },
}

#[derive(Deserialize)]
struct PassRepr {
    name: String,
    shader: String,
    #[serde(default = "one")]
    scale: f32,
    #[serde(default)]
    inputs: Vec<String>,
    #[serde(default)]
    prev_inputs: Vec<String>,
    #[serde(default = "one_u")]
    iterations: u32,
    #[serde(default = "yes")]
    feedback: bool,
}

fn one() -> f32 {
    1.0
}

fn one_u() -> u32 {
    1
}

fn yes() -> bool {
    true
}

/// Where a shader a `.pfx` in `dir` names may be: fosfora's own layout (`effects/` beside
/// `shaders/`), a `shaders` folder next to the file, or next to the file.
fn shader_path(dir: &Path, rel: &str) -> PathBuf {
    let candidates = [dir.join("../shaders").join(rel), dir.join("shaders").join(rel)];
    candidates.into_iter().find(|p| p.is_file()).unwrap_or_else(|| dir.join(rel))
}

/// Where the pictures of a `.pfx` in `dir` are looked up: the folder that holds `images/`,
/// which is beside `effects/` in fosfora's own layout and beside the file otherwise.
fn assets_dir(dir: &Path) -> PathBuf {
    if dir.join("../images").is_dir() && !dir.join("images").is_dir() { dir.join("..") } else { dir.to_owned() }
}

/// The shader files a `.pfx` names, without loading them. Empty when it can't be read.
pub fn shader_files(path: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let Ok(file) = serde_json::from_str::<FileRepr>(&text) else { return Vec::new() };
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut names: Vec<&str> = file.passes.iter().map(|p| p.shader.as_str()).collect();
    if names.is_empty() {
        names.push(&file.shader);
    }
    if let Some(particles) = &file.particles {
        let named = [
            &particles["compute_shader"],
            &particles["reaction_diffusion"]["compute_shader"],
            &particles["trail_field"]["compute_shader"],
        ];
        names.extend(named.into_iter().filter_map(|n| n.as_str()));
    }
    names.into_iter().filter(|n| !n.is_empty()).map(|n| shader_path(dir, n)).collect()
}

/// Loads a `.pfx` file and the shaders it names.
pub fn load(path: &Path) -> Result<EffectDef, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("can't read the file: {e}"))?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut files = Vec::new();
    let mut def = parse(&text, &stem, &mut |rel| {
        let p = shader_path(dir, rel);
        let src = std::fs::read_to_string(&p).map_err(|e| format!("can't read its shader {rel}: {e}"))?;
        files.push(p);
        Ok(src)
    })?;
    if let Some(pfx) = &mut def.fosfora {
        pfx.files = files;
        if let Some(particles) = &mut pfx.particles {
            particles.assets = assets_dir(dir);
        }
    }
    Ok(def)
}

/// Parses a `.pfx` file. `stem` is its file name without the extension and `read` returns a
/// shader's source by the name the file gives it.
pub fn parse(
    json: &str,
    stem: &str,
    read: &mut dyn FnMut(&str) -> Result<String, String>,
) -> Result<EffectDef, String> {
    let file: FileRepr = serde_json::from_str(json).map_err(|e| format!("fosfora file: {e}"))?;
    // The passes, and whether one of them reads the picture underneath.
    let mut reprs = file.passes;
    if reprs.is_empty() {
        if file.shader.is_empty() {
            return Err("names no shader".into());
        }
        reprs.push(PassRepr {
            name: "main".into(),
            shader: file.shader.clone(),
            scale: 1.0,
            inputs: Vec::new(),
            prev_inputs: Vec::new(),
            iterations: 1,
            feedback: true,
        });
    }
    let mut passes: Vec<Pass> = Vec::with_capacity(reprs.len());
    let mut backdrop = false;
    for (i, p) in reprs.iter().enumerate() {
        let mut inputs = Vec::new();
        for name in &p.inputs {
            if name == BACKDROP {
                backdrop = true;
                inputs.push(PassInput::Backdrop);
            } else if name == PARTICLE_VELOCITY && file.particles.is_some() {
                inputs.push(PassInput::ParticleVelocity);
            } else if name.starts_with('@') {
                return Err(format!("pass \"{}\": the input \"{name}\" isn't supported", p.name));
            } else {
                let index = reprs[..i]
                    .iter()
                    .position(|q| q.name == *name)
                    .ok_or_else(|| format!("pass \"{}\": input \"{name}\" doesn't name an earlier pass", p.name))?;
                inputs.push(PassInput::Pass { index, prev: false });
            }
        }
        for name in &p.prev_inputs {
            let index = reprs
                .iter()
                .position(|q| q.name == *name)
                .ok_or_else(|| format!("pass \"{}\": prev_input \"{name}\" names no pass", p.name))?;
            if !reprs[index].feedback {
                return Err(format!("pass \"{}\": prev_input \"{name}\" must name a feedback pass", p.name));
            }
            inputs.push(PassInput::Pass { index, prev: true });
        }
        if !(p.scale > 0.0 && p.scale <= 4.0) {
            return Err(format!("pass \"{}\": scale {} is out of range", p.name, p.scale));
        }
        passes.push(Pass {
            name: p.name.clone(),
            shader: p.shader.clone(),
            wgsl: read(&p.shader)?,
            scale: p.scale,
            inputs,
            iterations: if p.feedback { p.iterations.clamp(1, 256) } else { 1 },
            feedback: p.feedback,
        });
    }

    // The settings, and the slot each starts at.
    let mut inputs = Vec::new();
    if backdrop {
        inputs.push(input("inputImage", InputType::Image));
    }
    let mut slots = Vec::new();
    let mut next = 0;
    for repr in file.inputs {
        let (name, ty, width) = match repr {
            InputRepr::Float { name, default, min, max } => {
                (name, InputType::Float { min, max, default: default.clamp(min.min(max), max.max(min)) }, 1)
            }
            InputRepr::Color { name, default } => (name, InputType::Color { default }, 4),
            InputRepr::Bool { name, default } => (name, InputType::Bool { default }, 1),
            InputRepr::Point2D { name, default, min, max } => (name, InputType::Point2D { min, max, default }, 2),
        };
        if next + width > PARAM_SLOTS {
            return Err(format!("the setting \"{name}\" doesn't fit: a fosfora file has {PARAM_SLOTS} value slots"));
        }
        if inputs.iter().any(|i: &InputDef| i.name == name) {
            return Err(format!("two settings are named \"{name}\""));
        }
        slots.push((inputs.len(), next));
        next += width;
        inputs.push(input(&name, ty));
    }

    let mut rates: Vec<Rate> = Vec::new();
    for repr in &file.rates {
        let (name, period) = match repr {
            RateRepr::Name(n) => (n, false),
            RateRepr::Spec { param, period } => (param, *period),
        };
        let found = slots.iter().find(|(i, _)| inputs[*i].name == *name);
        let (src, width) = match found.map(|(i, slot)| (&inputs[*i].ty, *slot)) {
            Some((InputType::Float { .. }, slot)) => (slot, 1),
            Some((InputType::Point2D { .. }, slot)) => (slot, 2),
            _ => return Err(format!("\"rates\" names \"{name}\", which isn't a float or point setting")),
        };
        if rates.iter().any(|r| r.src == src) {
            return Err(format!("\"rates\" lists \"{name}\" twice"));
        }
        if next + width > PARAM_SLOTS {
            return Err(format!("the speed total of \"{name}\" doesn't fit in the {PARAM_SLOTS} value slots"));
        }
        rates.push(Rate { src, dst: next, width, period });
        next += width;
    }

    let particles = match file.particles {
        Some(section) => {
            let sim = match section["compute_shader"].as_str() {
                Some(name) if !name.is_empty() => Some(read(name)?),
                _ => None,
            };
            let named = |key: &str| section[key]["compute_shader"].as_str().filter(|n| !n.is_empty());
            let field = match named("reaction_diffusion").or(named("trail_field")) {
                Some(name) => Some(read(name)?),
                None => None,
            };
            Some(Particles { section, sim, field, assets: PathBuf::new() })
        }
        None => None,
    };

    let categories = match file.category.as_str() {
        "" | "effect" => Vec::new(),
        "3d" => vec!["3D".to_owned()],
        c => vec![title_case(c)],
    };
    Ok(EffectDef {
        id: format!("{ID_PREFIX}{stem}"),
        name: file.name,
        description: file.description,
        credit: credit(&file.author),
        categories,
        inputs,
        passes: vec![PassDef::default()],
        resolume: Vec::new(),
        hidden: file.hidden,
        // Left empty: the app shows `source` as a link to a Shadertoy page.
        source: String::new(),
        imported: Vec::new(),
        glsl: String::new(),
        vertex: None,
        fosfora: Some(Pfx {
            passes,
            slots,
            rates,
            finish: file.postprocess.unwrap_or_default(),
            alpha: file.alpha,
            files: Vec::new(),
            particles,
        }),
    })
}

/// The pieces fosfora ships name the app as their author; credit the person behind it.
fn credit(author: &str) -> String {
    match author.trim() {
        "" | "Fosfora" | "Phosphor" => "Kevin Raymond (fosfora)".to_owned(),
        other => other.to_owned(),
    }
}

fn input(name: &str, ty: InputType) -> InputDef {
    InputDef { name: name.to_owned(), label: title_case(name), ty, unit: String::new(), wrap: false, resolume: None }
}

/// `curtain_speed` → "Curtain Speed".
fn title_case(name: &str) -> String {
    name.split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_with(json: &str) -> Result<EffectDef, String> {
        parse(json, "test", &mut |name| Ok(format!("// {name}")))
    }

    const TUNNEL: &str = r#"{
        "name": "Tunnel", "author": "Fosfora", "description": "A flythrough", "category": "3d", "shader": "",
        "passes": [
            { "name": "phase", "shader": "tunnel_phase.wgsl", "scale": 0.015625, "feedback": true },
            { "name": "main", "shader": "tunnel.wgsl", "inputs": ["phase"], "feedback": true }
        ],
        "inputs": [
            { "type": "Float", "name": "twist_amount", "default": 0.5, "min": 0.0, "max": 1.0 },
            { "type": "Point2D", "name": "drift", "default": [0.0, 0.0], "min": [-1.0, -1.0], "max": [1.0, 1.0] },
            { "type": "Color", "name": "tint", "default": [1.0, 0.5, 0.0, 1.0] },
            { "type": "Bool", "name": "ribs", "default": true },
            { "type": "Float", "name": "speed", "default": 0.4, "min": 0.0, "max": 2.0 }
        ],
        "rates": ["speed", { "param": "drift" }],
        "postprocess": { "bloom_threshold": 0.6, "tonemap": "linear", "grain_enabled": false }
    }"#;

    #[test]
    fn reads_settings_passes_rates_and_finish() {
        let def = parse_with(TUNNEL).unwrap();
        assert_eq!((def.id.as_str(), def.name.as_str()), ("pfx-test", "Tunnel"));
        assert_eq!(def.credit, "Kevin Raymond (fosfora)");
        assert_eq!(def.categories, ["3D"]);
        assert_eq!(def.inputs[0].label, "Twist Amount");
        let pfx = def.fosfora.as_ref().unwrap();
        assert_eq!(pfx.slots, [(0, 0), (1, 1), (2, 3), (3, 7), (4, 8)]);
        // Totals go after the packed settings, in the order "rates" lists them.
        assert_eq!(pfx.rates[0], Rate { src: 8, dst: 9, width: 1, period: false });
        assert_eq!(pfx.rates[1], Rate { src: 1, dst: 10, width: 2, period: false });
        assert_eq!(pfx.passes.len(), 2);
        assert_eq!(pfx.passes[0].scale, 0.015625);
        assert_eq!(pfx.passes[1].inputs, [PassInput::Pass { index: 0, prev: false }]);
        assert_eq!(pfx.passes[1].wgsl, "// tunnel.wgsl");
        assert!(pfx.finish.linear() && !pfx.finish.grain_enabled && pfx.finish.bloom_enabled);
        assert_eq!(pfx.finish.bloom_intensity, 0.35, "what the file leaves out keeps fosfora's default");
        // Channels are what the rest of openVJ maps and saves.
        let keys: Vec<String> = def.channels().into_iter().map(|c| c.key).collect();
        assert_eq!(keys.len(), 9);
        assert_eq!(keys[1], "drift.x");
        assert_eq!(def.channels()[8].default, 0.2, "0.4 on a 0 to 2 range");
    }

    #[test]
    fn single_shader_files_get_one_feedback_pass() {
        let def = parse_with(r#"{"name": "Iris", "shader": "iris.wgsl", "inputs": []}"#).unwrap();
        let pfx = def.fosfora.unwrap();
        assert_eq!(pfx.passes.len(), 1);
        assert!(pfx.passes[0].feedback);
        assert!(pfx.finish.enabled, "no postprocess section means fosfora's default finish");
    }

    #[test]
    fn a_backdrop_reader_is_an_effect() {
        let json = r#"{"name": "Limn", "shader": "", "alpha": true, "inputs": [],
            "passes": [{ "name": "main", "shader": "limn.wgsl", "inputs": ["@backdrop"], "feedback": false }]}"#;
        let def = parse_with(json).unwrap();
        assert_eq!(def.inputs[0].name, "inputImage");
        assert!(!crate::EffectType::new(def.clone(), None).is_generator());
        let pfx = def.fosfora.unwrap();
        assert!(pfx.alpha);
        assert_eq!(pfx.passes[0].inputs, [PassInput::Backdrop]);
        assert!(crate::EffectType::new(parse_with(TUNNEL).unwrap(), None).is_generator());
    }

    #[test]
    fn prev_inputs_may_name_a_later_feedback_pass() {
        let json = r#"{"name": "Sumi", "shader": "", "inputs": [], "passes": [
            { "name": "divergence", "shader": "d.wgsl", "prev_inputs": ["velocity"], "feedback": false },
            { "name": "pressure", "shader": "p.wgsl", "inputs": ["divergence"], "iterations": 24 },
            { "name": "velocity", "shader": "v.wgsl", "inputs": ["pressure"] }]}"#;
        let pfx = parse_with(json).unwrap().fosfora.unwrap();
        assert_eq!(pfx.passes[0].inputs, [PassInput::Pass { index: 2, prev: true }]);
        assert_eq!(pfx.passes[1].iterations, 24);
        assert!(
            parse_with(&json.replace(r#""inputs": ["pressure"]"#, r#""inputs": ["pressure"], "feedback": false"#))
                .unwrap_err()
                .contains("feedback pass")
        );
    }

    #[test]
    fn refuses_what_it_cannot_draw() {
        let velocity = r#"{"name": "Flux", "shader": "", "inputs": [],
            "passes": [{ "name": "bg", "shader": "bg.wgsl", "inputs": ["@particles.velocity"] }]}"#;
        assert!(parse_with(velocity).unwrap_err().contains("isn't supported"));
        let forward = r#"{"name": "X", "shader": "", "inputs": [], "passes": [
            { "name": "a", "shader": "a.wgsl", "inputs": ["b"] }, { "name": "b", "shader": "b.wgsl" }]}"#;
        assert!(parse_with(forward).unwrap_err().contains("earlier pass"));
        let colours: String =
            (0..5).map(|i| format!(r#"{{"type":"Color","name":"c{i}","default":[0,0,0,1]}},"#)).collect();
        let full = format!(r#"{{"name": "X", "shader": "x.wgsl", "inputs": [{}]}}"#, colours.trim_end_matches(','));
        assert!(parse_with(&full).unwrap_err().contains("doesn't fit"));
        let rate = r#"{"name": "X", "shader": "x.wgsl", "rates": ["nope"], "inputs": []}"#;
        assert!(parse_with(rate).unwrap_err().contains("nope"));
        assert!(parse_with(r#"{"name": "X", "inputs": []}"#).unwrap_err().contains("no shader"));
    }
}
