//! The Shapes generator: many copies of one shape, placed by a layout, coloured from the
//! active colour pool and animated out of step by a tempo shape. The idea follows HYPE
//! Processing's drawable pools, layouts and behaviours.
//!
//! Its settings are an ISF-style input list, so it plays as an ISF generator clip and the
//! Clip tab, mappings, MIDI, OSC and presets work as for any other. The renderer draws it
//! with an instanced pipeline (`openvj-render/src/shapes.wgsl`) in place of a fragment
//! shader. Positions are worked out per copy in the vertex shader; [`position`] and
//! [`wave`] here are the same maths on the CPU, for tests.

use std::f32::consts::TAU;

use crate::{MOD_RATES, ModInputs};

/// Id of the Shapes generator's [`EffectType`](crate::EffectType).
pub const SHAPES_ID: &str = "shapes";

/// The Shape option that draws [`LINK_IMAGE`]'s picture.
pub const SHAPE_IMAGE: u32 = 6;

/// Names of the Shapes settings kept in [`Effect::links`](crate::Effect::links).
/// The picture drawn as the shape (a [`Link::File`](crate::Link::File), PNG with transparency for logos).
pub const LINK_IMAGE: &str = "image";
/// Where copies take their colour from at their place: an image file or a router input.
/// Without it they pick from a colour pool.
pub const LINK_PICTURE: &str = "picture";
/// The pool the copies pick from ([`Link::Pool`](crate::Link::Pool)). Without it, the active pool.
pub const LINK_POOL: &str = "pool";

/// Most copies Shapes draws.
pub const MAX_SHAPES: u32 = 4096;

/// The counts the Count setting steps through.
pub const COUNTS: [u32; 24] =
    [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048, 3072, 4096];

/// The settings, as an ISF header. The shader body is never compiled.
pub(crate) const SHAPES_ISF: &str = r#"/*{
  "DESCRIPTION": "Many copies of a shape or an image in a layout, animated out of step, coloured from a colour pool or a picture",
  "CREDIT": "openVJ, after HYPE Processing",
  "CATEGORIES": ["Generator", "Shapes"],
  "OPENVJ": {"ID": "shapes", "NAME": "Shapes"},
  "INPUTS": [
    {"NAME": "shape", "LABEL": "Shape", "TYPE": "long", "VALUES": [0, 1, 2, 3, 4, 5, 6],
     "LABELS": ["Rectangle", "Ellipse", "Triangle", "Hexagon", "Ring", "Cross", "Image"], "DEFAULT": 0},
    {"NAME": "layout", "LABEL": "Layout", "TYPE": "long", "VALUES": [0, 1, 2, 3, 4, 5],
     "LABELS": ["Grid", "Hex", "Circle", "Polar", "Spiral", "Sphere"], "DEFAULT": 0},
    {"NAME": "count", "LABEL": "Count", "TYPE": "long",
     "VALUES": [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048, 3072, 4096],
     "DEFAULT": 128},
    {"NAME": "size", "LABEL": "Size", "TYPE": "float", "MIN": 0.05, "MAX": 3.0, "DEFAULT": 0.8},
    {"NAME": "spacing", "LABEL": "Spacing", "TYPE": "float", "MIN": 0.2, "MAX": 3.0, "DEFAULT": 1.0},
    {"NAME": "rotation", "LABEL": "Rotation", "TYPE": "float", "MIN": 0.0, "MAX": 360.0, "DEFAULT": 0.0, "UNIT": "°", "WRAP": true},
    {"NAME": "turn", "LABEL": "Turn", "TYPE": "float", "MIN": -1.0, "MAX": 1.0, "DEFAULT": 0.0},
    {"NAME": "style", "LABEL": "Style", "TYPE": "long", "VALUES": [0, 1, 2], "LABELS": ["Fill", "Outline", "Both"], "DEFAULT": 0},
    {"NAME": "wave", "LABEL": "Wave", "TYPE": "long", "VALUES": [0, 1, 2, 3, 4, 5, 6],
     "LABELS": ["Sine", "Triangle", "Saw", "Square", "Pulse", "Random", "Noise loop"], "DEFAULT": 0},
    {"NAME": "rate", "LABEL": "Rate", "TYPE": "long", "VALUES": [0, 1, 2, 3, 4, 5, 6, 7, 8],
     "LABELS": ["¼ beat", "½ beat", "1 beat", "2 beats", "4 beats", "8 beats", "16 beats", "32 beats", "64 beats"], "DEFAULT": 4},
    {"NAME": "spread", "LABEL": "Spread", "TYPE": "long", "VALUES": [0, 1, 2, 3],
     "LABELS": ["By order", "From centre", "Left to right", "Random"], "DEFAULT": 1},
    {"NAME": "waves", "LABEL": "Waves", "TYPE": "float", "MIN": 0.0, "MAX": 4.0, "DEFAULT": 1.0},
    {"NAME": "scale_depth", "LABEL": "Scale depth", "TYPE": "float", "MIN": -1.0, "MAX": 1.0, "DEFAULT": 0.6},
    {"NAME": "spin_depth", "LABEL": "Spin depth", "TYPE": "float", "MIN": -1.0, "MAX": 1.0, "DEFAULT": 0.0},
    {"NAME": "fade_depth", "LABEL": "Fade depth", "TYPE": "float", "MIN": 0.0, "MAX": 1.0, "DEFAULT": 0.0},
    {"NAME": "push_depth", "LABEL": "Push depth", "TYPE": "float", "MIN": -1.0, "MAX": 1.0, "DEFAULT": 0.0},
    {"NAME": "tint", "LABEL": "Image tint", "TYPE": "float", "MIN": 0.0, "MAX": 1.0, "DEFAULT": 1.0}
  ]
}*/
void main() { gl_FragColor = vec4(0.0); }
"#;

/// Where the copies stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeLayout {
    Grid,
    Hex,
    Circle,
    Polar,
    Spiral,
    Sphere,
}

impl ShapeLayout {
    pub const ALL: [ShapeLayout; 6] = [Self::Grid, Self::Hex, Self::Circle, Self::Polar, Self::Spiral, Self::Sphere];
}

/// One frame of a Shapes clip, in the units the shader works in. The field order is the
/// input order of [`SHAPES_ISF`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapesFrame {
    pub shape: u32,
    pub layout: u32,
    pub count: u32,
    /// Shape size as a part of the room each copy has.
    pub size: f32,
    pub spacing: f32,
    /// Rotation of the whole layout in radians, the Turn so far included.
    pub rotation: f32,
    pub style: u32,
    pub wave: u32,
    pub spread: u32,
    /// Wave cycles across the layout.
    pub waves: f32,
    pub scale_depth: f32,
    pub spin_depth: f32,
    pub fade_depth: f32,
    pub push_depth: f32,
    /// How far an image shape takes on its copy's colour (0 keeps the image's own colours).
    pub tint: f32,
    /// Where the wave is in its cycle, 0..1, and which cycle it is (for Random).
    pub phase: f32,
    pub cycle: u32,
}

impl ShapesFrame {
    /// Reads a Shapes clip's settings: `values` are its generator's modulated channel
    /// values ([`Effect::values`](crate::Effect::values)), in input order.
    pub fn new(values: &[f32], inputs: &ModInputs) -> Self {
        let ty = crate::library().generator(SHAPES_ID).cloned();
        let real = |i: usize| match (&ty, values.get(i)) {
            (Some(t), Some(v)) => t.def.inputs[i].real(0, *v),
            _ => 0.0,
        };
        let choice = |i: usize| real(i).round().max(0.0) as u32;
        let beats = MOD_RATES[(choice(9) as usize).min(MOD_RATES.len() - 1)] as f64;
        let beat = inputs.beat - inputs.launch_beat;
        let x = beat / beats;
        // Turn: full turns of the layout every 16 beats.
        let turned = (real(6) as f64 * inputs.beat / 16.0).rem_euclid(1.0) as f32;
        Self {
            shape: choice(0),
            layout: choice(1),
            count: choice(2).clamp(1, MAX_SHAPES),
            size: real(3),
            spacing: real(4),
            rotation: real(5).to_radians() + turned * TAU,
            style: choice(7),
            wave: choice(8),
            spread: choice(10),
            waves: real(11),
            scale_depth: real(12),
            spin_depth: real(13),
            fade_depth: real(14),
            push_depth: real(15),
            tint: real(16),
            phase: x.rem_euclid(1.0) as f32,
            cycle: x.floor().rem_euclid(65_536.0) as u32,
        }
    }
}

/// Where copy `index` of `count` rests, before the layout's rotation: x and y in units of
/// half the picture's height (so y runs −1..1 and x −aspect..aspect), z towards the viewer
/// for Sphere, and the room the copy has (the side of its cell).
pub fn position(layout: ShapeLayout, index: u32, count: u32, aspect: f32, spacing: f32) -> ([f32; 3], f32) {
    let (i, n) = (index as f32, count.max(1) as f32);
    match layout {
        ShapeLayout::Grid | ShapeLayout::Hex => {
            let cols = (n * aspect).sqrt().ceil().max(1.0);
            let rows = (n / cols).ceil();
            let hex = layout == ShapeLayout::Hex;
            let row_step = if hex { 0.866_025_4 } else { 1.0 };
            let cell = (2.0 * aspect / (cols + if hex { 0.5 } else { 0.0 })).min(2.0 / (rows * row_step)) * spacing;
            let (col, row) = (i % cols, (i / cols).floor());
            let shift = if hex && row % 2.0 == 1.0 {
                0.25
            } else if hex {
                -0.25
            } else {
                0.0
            };
            let x = (col + 0.5 - cols / 2.0 + shift) * cell;
            let y = (rows / 2.0 - row - 0.5) * cell * row_step;
            ([x, y, 0.0], cell)
        }
        ShapeLayout::Circle => {
            let r = 0.7 * spacing;
            let a = i / n * TAU;
            // Many copies overlap into a band instead of shrinking to dots.
            ([r * a.sin(), r * a.cos(), 0.0], (TAU * r / n).clamp(0.12 * spacing, 0.5 * spacing))
        }
        ShapeLayout::Polar => {
            // One copy in the middle, then rings of 6, 12, 18…
            let ring = |i: f32| if i < 1.0 { 0.0 } else { ((-3.0 + (9.0 + 12.0 * i).sqrt()) / 6.0 - 1e-4).ceil() };
            let rings = ring(n - 1.0);
            let cell = 0.95 * spacing / (rings + 0.5);
            let k = ring(i);
            if k == 0.0 {
                return ([0.0, 0.0, 0.0], cell);
            }
            let a = (i - 1.0 - 3.0 * k * (k - 1.0)) / (6.0 * k) * TAU;
            ([k * cell * a.sin(), k * cell * a.cos(), 0.0], cell)
        }
        ShapeLayout::Spiral => {
            let r = ((i + 0.5) / n).sqrt() * 0.95 * spacing;
            let a = i * GOLDEN_ANGLE;
            ([r * a.cos(), r * a.sin(), 0.0], 1.6 * spacing / n.sqrt())
        }
        ShapeLayout::Sphere => {
            // A fibonacci sphere: even spacing for any count.
            let y = 1.0 - 2.0 * (i + 0.5) / n;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let a = i * GOLDEN_ANGLE;
            let radius = 0.8 * spacing;
            ([radius * r * a.cos(), radius * y, radius * r * a.sin()], 2.6 * spacing / n.sqrt())
        }
    }
}

const GOLDEN_ANGLE: f32 = 2.399_963_2;

/// The wave shapes Shapes offers, 0..1 for a phase 0..1: Sine, Triangle, Saw, Square,
/// Pulse. Random and Noise loop need a hash and live in the shader only.
pub fn wave(shape: u32, phase: f32) -> f32 {
    let p = phase.rem_euclid(1.0);
    match shape {
        0 => 0.5 - 0.5 * (p * TAU).cos(),
        1 => 1.0 - (2.0 * p - 1.0).abs(),
        2 => p,
        3 => (p < 0.5) as u8 as f32,
        _ => (1.0 - p).powi(4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isf::EffectDef;

    #[test]
    fn the_settings_parse_and_counts_match() {
        let def = EffectDef::parse(SHAPES_ISF, SHAPES_ID).unwrap();
        assert_eq!(def.inputs.len(), 17);
        let crate::isf::InputType::Long { values, .. } = &def.inputs[2].ty else { panic!() };
        assert_eq!(values.iter().map(|v| *v as u32).collect::<Vec<_>>(), COUNTS);
        assert_eq!(*COUNTS.last().unwrap(), MAX_SHAPES);
        let lib = crate::EffectLibrary::builtin();
        assert!(lib.generator(SHAPES_ID).is_some_and(|t| t.is_generator()));
    }

    #[test]
    fn a_frame_reads_the_defaults() {
        let fx = crate::Effect::new(SHAPES_ID);
        let inputs = ModInputs { beat: 9.0, ..Default::default() };
        let f = ShapesFrame::new(&fx.values(&inputs), &inputs);
        assert_eq!((f.shape, f.layout, f.count, f.style, f.wave, f.spread), (0, 0, 128, 0, 0, 1));
        assert!((f.size - 0.8).abs() < 1e-5 && (f.spacing - 1.0).abs() < 1e-5 && (f.scale_depth - 0.6).abs() < 1e-5);
        // 4 beats a cycle: beat 9 is a quarter into the third cycle.
        assert!((f.phase - 0.25).abs() < 1e-5);
        assert_eq!(f.cycle, 2);
        assert_eq!(f.rotation, 0.0);
    }

    #[test]
    fn layouts_place_every_copy_apart_and_in_reach() {
        let aspect = 16.0 / 9.0;
        for layout in ShapeLayout::ALL {
            for n in [1, 7, 128, 600, 4096] {
                let pts: Vec<_> = (0..n).map(|i| position(layout, i, n, aspect, 1.0)).collect();
                for (p, cell) in &pts {
                    assert!(p.iter().all(|v| v.is_finite()) && *cell > 0.0, "{layout:?} {n}");
                    assert!(p[0].abs() <= aspect + 1e-3 && p[1].abs() <= 1.0 + 1e-3, "{layout:?} {n}: {p:?}");
                }
                // No two copies share a place.
                let step = (n as usize / 64).max(1);
                for (a, _) in pts.iter().step_by(step) {
                    let same = pts.iter().filter(|(b, _)| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5)).count();
                    assert_eq!(same, 1, "{layout:?} {n}");
                }
            }
        }
    }

    #[test]
    fn hex_rows_interlock_and_polar_rings_fill() {
        let (a, cell) = position(ShapeLayout::Hex, 0, 600, 16.0 / 9.0, 1.0);
        let cols = (600.0f32 * 16.0 / 9.0).sqrt().ceil() as u32;
        let (b, _) = position(ShapeLayout::Hex, cols, 600, 16.0 / 9.0, 1.0);
        assert!(((b[0] - a[0]).abs() - cell / 2.0).abs() < 1e-4, "odd rows sit half a cell across");
        // 1 + 6 + 12 copies make exactly two rings around the middle one.
        let radius = |i| {
            let (p, cell) = position(ShapeLayout::Polar, i, 19, 1.0, 1.0);
            (p[0].hypot(p[1]) / cell).round() as u32
        };
        assert_eq!((0..19).map(radius).collect::<Vec<_>>(), [vec![0], vec![1; 6], vec![2; 12]].concat());
    }

    #[test]
    fn waves() {
        assert!(wave(0, 0.0).abs() < 1e-6 && (wave(0, 0.5) - 1.0).abs() < 1e-6);
        assert!((wave(1, 0.25) - 0.5).abs() < 1e-6);
        assert!((wave(2, 1.75) - 0.75).abs() < 1e-6);
        assert_eq!((wave(3, 0.2), wave(3, 0.7)), (1.0, 0.0));
        assert_eq!(wave(4, 0.0), 1.0);
    }
}
