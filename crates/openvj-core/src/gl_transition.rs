//! Transitions in the [gl-transitions](https://gl-transitions.com) format: a `.glsl` file
//! that defines `vec4 transition(vec2 uv)` and reads the two pictures through
//! `getFromColor(uv)` and `getToColor(uv)`, with `progress` running from 0 to 1.
//!
//! A file is read as written and turned into the same [`EffectDef`] an ISF transition gives
//! (image inputs `startImage` and `endImage`, a float `progress`), so one renderer draws
//! both. Its `uniform` lines become the settings:
//!
//! ```glsl
//! // @range(0, 1) Amount of perspective
//! uniform float persp; // = 0.7
//! // @color Color seen between the cards
//! uniform vec4 background; // = vec4(0.0, 0.0, 0.0, 1.0)
//! ```
//!
//! The default comes from the `= value` comment, the range from `@range` (a guess from the
//! default without one). `// Author:`, `// Description:` and `// Tags:` lines fill the
//! credit, description and categories.

use crate::isf::{EffectDef, InputDef, InputType, PassDef};
use crate::shadertoy::uses_word;

/// The image inputs and the progress input every transition has.
pub const START_IMAGE: &str = "startImage";
pub const END_IMAGE: &str = "endImage";
pub const PROGRESS: &str = "progress";

/// Prefix of the ids of gl-transitions files, which keeps them apart from effects with the
/// same file name (Mosaic, Ripple, Kaleidoscope…).
pub const ID_PREFIX: &str = "glt-";

/// Prefix of the GLSL name of a setting whose type ISF doesn't have (vec3, int, ivec2): the
/// file's own name is defined as a conversion of it.
const SHIM_PREFIX: &str = "glt_";

/// Whether `source` is a gl-transitions file.
pub fn is_gl_transition(source: &str) -> bool {
    uses_word(source, "transition")
        && (uses_word(source, "getFromColor") || uses_word(source, "getToColor"))
        && !uses_word(source, "mainImage")
        && !source.trim_start().starts_with("/*{")
}

/// Parses a gl-transitions file. `stem` is the file name without its extension.
pub fn parse(source: &str, stem: &str) -> Result<EffectDef, String> {
    let image = |name: &str| InputDef {
        name: name.to_owned(),
        label: name.to_owned(),
        ty: InputType::Image,
        unit: String::new(),
        wrap: false,
        resolume: None,
    };
    let mut inputs = vec![image(START_IMAGE), image(END_IMAGE)];
    inputs.push(InputDef {
        name: PROGRESS.to_owned(),
        label: "Progress".to_owned(),
        ty: InputType::Float { min: 0.0, max: 1.0, default: 0.0 },
        unit: String::new(),
        wrap: false,
        resolume: None,
    });
    let mut shims = String::new();
    let mut body = String::new();
    let (mut credit, mut description, mut categories) = (String::new(), String::new(), Vec::new());
    // The comment line just above, which may hold a setting's range.
    let mut above = "";
    for line in source.lines() {
        let t = line.trim();
        match t.strip_prefix("uniform ").map(str::trim_start) {
            Some(rest) => {
                let u = Uniform::parse(rest).ok_or_else(|| format!("can't read the line \"{t}\""))?;
                let range = annotation_range(above);
                let (input, shim) = u.input(range)?;
                inputs.push(input);
                shims += &shim;
                // Keeps the line numbers of compile errors.
                body.push('\n');
            }
            None => {
                if let Some(c) = t.strip_prefix("//") {
                    let c = c.trim();
                    let field = |key: &str| c.strip_prefix(key).map(|v| v.trim().to_owned());
                    if let Some(v) = field("Author:") {
                        credit = v;
                    } else if let Some(v) = field("Description:") {
                        description = v;
                    } else if let Some(v) = field("Tags:") {
                        categories = v.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
                    }
                }
                body += line;
                body.push('\n');
            }
        }
        above = t;
    }
    // gl-transitions puts the origin at the bottom left, openVJ at the top left.
    let glsl = format!(
        "#define ratio (RENDERSIZE.x / RENDERSIZE.y)\n\
         vec4 getFromColor(vec2 uv) {{ return IMG_NORM_PIXEL({START_IMAGE}, vec2(uv.x, 1.0 - uv.y)); }}\n\
         vec4 getToColor(vec2 uv) {{ return IMG_NORM_PIXEL({END_IMAGE}, vec2(uv.x, 1.0 - uv.y)); }}\n\
         {shims}#line 1\n{body}\n\
         void main() {{ gl_FragColor = transition(vec2(isf_FragNormCoord.x, 1.0 - isf_FragNormCoord.y)); }}\n"
    );
    Ok(EffectDef {
        id: format!("{ID_PREFIX}{stem}"),
        name: spaced(stem),
        description,
        credit,
        categories,
        inputs,
        passes: vec![PassDef::default()],
        resolume: Vec::new(),
        hidden: false,
        source: format!("https://gl-transitions.com/editor/{stem}"),
        imported: Vec::new(),
        glsl,
        vertex: None,
        fosfora: None,
    })
}

/// `ButterflyWaveScrawler` → "Butterfly Wave Scrawler", `wipe_left` → "Wipe left".
pub(crate) fn spaced(stem: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in stem.chars() {
        if c == '_' || c == '-' {
            out.push(' ');
            prev = Some(' ');
            continue;
        }
        match prev {
            None => out.extend(c.to_uppercase()),
            Some(p) => {
                if (c.is_uppercase() && p.is_lowercase()) || (p != ' ' && c.is_ascii_digit() != p.is_ascii_digit()) {
                    out.push(' ');
                }
                out.push(c);
            }
        }
        prev = Some(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `// @range(0, 20) Gap between …` → `(0, 20)`.
fn annotation_range(comment: &str) -> Option<(f32, f32)> {
    let rest = comment.strip_prefix("//")?.trim().strip_prefix("@range(")?;
    let inner = &rest[..rest.find(')')?];
    let n = numbers(inner);
    (n.len() == 2 && n[1] > n[0]).then(|| (n[0], n[1]))
}

/// Every number in a default such as `vec2(-1.0, 0.)` or `3`.
fn numbers(text: &str) -> Vec<f32> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let numeric = |c: char| c.is_ascii_digit() || c == '.';
        // The digits of a name such as `vec2` aren't a number.
        let in_name = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        if in_name || !(numeric(chars[i]) || chars[i] == '-') {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < chars.len() && numeric(chars[i]) {
            i += 1;
        }
        let token: String = chars[start..i].iter().collect();
        if let Ok(v) = token.trim_end_matches('.').parse::<f32>() {
            out.push(v);
        }
    }
    out
}

struct Uniform<'a> {
    ty: &'a str,
    name: &'a str,
    /// The text after `=` in the line's comment.
    default: &'a str,
}

impl<'a> Uniform<'a> {
    /// Parses what follows `uniform `: `float persp; // = 0.7` or `vec3 c /* = vec3(1.) */;`.
    fn parse(rest: &'a str) -> Option<Self> {
        let (ty, rest) = rest.split_once(char::is_whitespace)?;
        let rest = rest.trim_start();
        let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
        let (name, tail) = rest.split_at(end);
        if name.is_empty() {
            return None;
        }
        let default = tail.split_once('=').map_or("", |(_, d)| d.split("*/").next().unwrap_or("").trim());
        Some(Self { ty, name, default })
    }

    /// The setting for this uniform, and the GLSL that gives the file its own name back when
    /// the setting is stored as another type.
    fn input(&self, range: Option<(f32, f32)>) -> Result<(InputDef, String), String> {
        let n = numbers(self.default);
        let at = |i: usize| n.get(i).or(n.first()).copied().unwrap_or(0.0);
        let name = self.name;
        let shim_name = format!("{SHIM_PREFIX}{name}");
        let (ty, shim) = match self.ty {
            "float" => {
                let (min, max) = range.unwrap_or_else(|| guess_range(&[at(0)]));
                (InputType::Float { min, max, default: at(0) }, None)
            }
            // A slider, rounded in the shader: ISF's own whole numbers are lists of choices.
            "int" => {
                let (min, max) = range.unwrap_or_else(|| guess_range(&[at(0)]));
                (
                    InputType::Float { min, max, default: at(0) },
                    Some(format!("#define {name} int(floor({shim_name} + 0.5))\n")),
                )
            }
            "bool" => (InputType::Bool { default: self.default.starts_with("true") }, None),
            "vec2" | "ivec2" => {
                let default = [at(0), at(1)];
                let (min, max) = range.unwrap_or_else(|| guess_range(&default));
                let ty = InputType::Point2D { min: [min; 2], max: [max; 2], default };
                let shim = (self.ty == "ivec2").then(|| format!("#define {name} ivec2(floor({shim_name} + 0.5))\n"));
                (ty, shim)
            }
            "vec3" => (
                InputType::Color { default: [at(0), at(1), at(2), 1.0] },
                Some(format!("#define {name} ({shim_name}.rgb)\n")),
            ),
            "vec4" => {
                let alpha = if n.len() >= 4 { n[3] } else { at(0) };
                (InputType::Color { default: [at(0), at(1), at(2), alpha] }, None)
            }
            "sampler2D" => return Err(format!("it needs a picture for \"{name}\", which openVJ can't supply yet")),
            other => return Err(format!("settings of type {other} (\"{name}\") aren't supported")),
        };
        let input = InputDef {
            name: if shim.is_some() { shim_name } else { name.to_owned() },
            label: spaced(name),
            ty,
            unit: String::new(),
            wrap: false,
            resolume: None,
        };
        Ok((input, shim.unwrap_or_default()))
    }
}

/// A range for a setting that doesn't give one: 0..1 (or -1..1) when the default fits, else
/// up to twice the default.
fn guess_range(default: &[f32]) -> (f32, f32) {
    let top = default.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let max = if top <= 1.0 { 1.0 } else { top * 2.0 };
    let min = if default.iter().any(|v| *v < 0.0) { -max } else { 0.0 };
    (min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUBE: &str = "// Author: gre\n// License: MIT\n// Description: A box turns\n// Tags: 3d, cube\n\
        // @range(0, 2) Amount of perspective\nuniform float persp; // = 0.7\n\
        uniform vec3 color /* = vec3(0.9, 0.4, 0.2) */;\n\
        // @range(1, 40) Tiles\nuniform ivec2 size; // = ivec2(10)\n\
        uniform int steps; // = 50\nuniform bool reverse; // = true\n\
        uniform vec2 direction; // = vec2(-1.0, 0.)\nuniform vec4 bg; // = vec4(0.0, 0.0, 0.0, 1.0)\n\
        vec4 transition(vec2 uv) { return mix(getFromColor(uv), getToColor(uv), progress); }\n";

    #[test]
    fn reads_header_and_uniforms() {
        assert!(is_gl_transition(CUBE));
        assert!(!is_gl_transition("void mainImage(out vec4 c, in vec2 f) { c = vec4(transition); getToColor; }"));
        let def = parse(CUBE, "CubeTurn").unwrap();
        assert_eq!((def.id.as_str(), def.name.as_str(), def.credit.as_str()), ("glt-CubeTurn", "Cube Turn", "gre"));
        assert_eq!(def.categories, ["3d", "cube"]);
        assert!(def.is_transition());
        let input = |name: &str| def.inputs.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(input("persp").ty, InputType::Float { min: 0.0, max: 2.0, default: 0.7 });
        assert_eq!(input("glt_color").ty, InputType::Color { default: [0.9, 0.4, 0.2, 1.0] });
        assert_eq!(input("glt_color").label, "Color");
        assert_eq!(input("glt_size").ty, InputType::Point2D { min: [1.0; 2], max: [40.0; 2], default: [10.0; 2] });
        assert_eq!(input("glt_steps").ty, InputType::Float { min: 0.0, max: 100.0, default: 50.0 });
        assert_eq!(input("reverse").ty, InputType::Bool { default: true });
        assert_eq!(input("direction").ty, InputType::Point2D { min: [-1.0; 2], max: [1.0; 2], default: [-1.0, 0.0] });
        assert_eq!(input("bg").ty, InputType::Color { default: [0.0, 0.0, 0.0, 1.0] });
        assert!(def.glsl.contains("#define color (glt_color.rgb)"));
        assert!(def.glsl.contains("#define size ivec2(floor(glt_size + 0.5))"));
        assert!(!def.glsl.contains("uniform"));
    }

    #[test]
    fn a_third_picture_is_an_error() {
        let err = parse("uniform sampler2D luma;\nvec4 transition(vec2 uv) { return getToColor(uv); }", "Luma");
        assert!(err.unwrap_err().contains("luma"));
    }

    #[test]
    fn names_get_spaces() {
        assert_eq!(spaced("ButterflyWaveScrawler"), "Butterfly Wave Scrawler");
        assert_eq!(spaced("wipe_left"), "Wipe left");
        assert_eq!(spaced("GlitchMemories2"), "Glitch Memories 2");
        assert_eq!(spaced("corner_radius"), "Corner radius");
    }
}
