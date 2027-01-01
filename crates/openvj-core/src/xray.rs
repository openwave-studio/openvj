//! The X-Ray effect: follows one face in a clip's picture and draws anatomy layers (skull,
//! brain, muscles, eyes, a head outline) over it, glowing with the beat. After the X-Ray
//! Mirror web page by Hashem Al-Ghaili (MIT).
//!
//! Its settings are an ISF input list (`effects/xray.fs`), so parameters, mappings, MIDI,
//! OSC and presets work as for any effect. The renderer draws it natively
//! (`openvj-render/src/xray.rs`). The face comes from `openvj-track`; this module holds
//! what both share: the head model's landmarks, the fit from tracked landmarks to a
//! [`HeadFit`], and the settings of one frame.

// Small matrix maths reads best with indices.
#![allow(clippy::needless_range_loop)]

use std::path::{Path, PathBuf};

use crate::ModInputs;

/// Id of the X-Ray effect's [`EffectType`](crate::EffectType).
pub const XRAY_ID: &str = "xray";

/// Where the jaw hinges, in head model coordinates (cm).
pub const JAW_PIVOT: [f32; 3] = [0.0, 0.840_800_3, -3.800_182_9];
/// How far the jaw swings when the mouth is fully open, in radians.
pub const JAW_SWING: f32 = 0.36;
/// Rough centre of the head, in head model coordinates (cm). Throb swells around it.
pub const HEAD_CENTRE: [f32; 3] = [0.0, 3.2, -4.8];

/// Where MediaPipe face mesh landmarks sit on the head model: (landmark id, position in
/// cm). The model looks along +z, +y is up and +x is the person's left.
pub const FIT_POINTS: [(usize, [f32; 3]); 13] = [
    (33, [-4.446, 2.664, 3.173]),
    (263, [4.446, 2.664, 3.173]),
    (133, [-1.856, 2.585, 3.758]),
    (362, [1.856, 2.585, 3.758]),
    (1, [0.0, -1.127, 7.476]),
    (2, [0.0, -2.089, 6.058]),
    (168, [0.0, 3.271, 5.236]),
    (10, [0.0, 8.262, 4.482]),
    (152, [0.0, -9.403, 4.264]),
    (234, [-7.664, 0.673, -2.436]),
    (454, [7.664, 0.673, -2.436]),
    (61, [-2.456, -4.343, 4.284]),
    (291, [2.456, -4.343, 4.284]),
];
/// Inner upper and lower lip landmarks; the gap between them opens the jaw.
const LIPS: (usize, usize) = (13, 14);

/// The data files that ship with openVJ (anatomy meshes, face tracking models):
/// `Contents/Resources/assets` in the macOS app, `assets` next to the executable elsewhere,
/// or the repo's `assets` folder when running from a checkout.
pub fn assets_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let candidates = exe_dir
        .iter()
        .flat_map(|d| [d.join("../Resources/assets"), d.join("assets")])
        .chain([Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")]);
    candidates.into_iter().find(|d| d.is_dir())
}

/// Where a tracked head is in a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadFit {
    /// Rows of the matrix that takes head model coordinates (cm) to the picture: x and y
    /// in picture widths from the top left corner (y down), z in the same unit, smaller
    /// towards the viewer.
    pub rows: [[f32; 4]; 3],
    /// The picture's height over its width.
    pub aspect: f32,
    /// How far the mouth is open, 0..1.
    pub jaw: f32,
}

impl HeadFit {
    /// Where a head model point lands in the picture, as 0..1 across and down.
    pub fn project(&self, p: [f32; 3]) -> [f32; 2] {
        let row = |r: [f32; 4]| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3];
        [row(self.rows[0]), row(self.rows[1]) / self.aspect]
    }
}

/// A rotation (unit quaternion w, x, y, z), one scale and a shift: `q = scale * R p + shift`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Similarity {
    pub quat: [f32; 4],
    pub scale: f32,
    pub shift: [f32; 3],
}

impl Similarity {
    pub fn rows(&self) -> [[f32; 4]; 3] {
        let r = rotation(self.quat);
        let mut rows = [[0.0; 4]; 3];
        for i in 0..3 {
            for j in 0..3 {
                rows[i][j] = r[i][j] * self.scale;
            }
            rows[i][3] = self.shift[i];
        }
        rows
    }
}

fn rotation(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [w, x, y, z] = q;
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
        [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// The similarity transform that best takes `from` onto `to` (least squares, Horn's
/// closed form with quaternions). `None` for fewer than three points or points that
/// don't spread out.
pub fn fit_similarity(from: &[[f32; 3]], to: &[[f32; 3]]) -> Option<Similarity> {
    let n = from.len().min(to.len());
    if n < 3 {
        return None;
    }
    let mean = |pts: &[[f32; 3]]| {
        let mut m = [0.0f64; 3];
        for p in &pts[..n] {
            for i in 0..3 {
                m[i] += p[i] as f64 / n as f64;
            }
        }
        m
    };
    let (pm, qm) = (mean(from), mean(to));
    // s[a][b] = sum of p_a * q_b around the two centres.
    let mut s = [[0.0f64; 3]; 3];
    let mut spread = 0.0f64;
    for (p, q) in from.iter().zip(to).take(n) {
        for a in 0..3 {
            let pa = p[a] as f64 - pm[a];
            spread += pa * pa;
            for b in 0..3 {
                s[a][b] += pa * (q[b] as f64 - qm[b]);
            }
        }
    }
    if spread < 1e-12 {
        return None;
    }
    let mut m = [
        [s[0][0] + s[1][1] + s[2][2], s[1][2] - s[2][1], s[2][0] - s[0][2], s[0][1] - s[1][0]],
        [0.0, s[0][0] - s[1][1] - s[2][2], s[0][1] + s[1][0], s[2][0] + s[0][2]],
        [0.0, 0.0, -s[0][0] + s[1][1] - s[2][2], s[1][2] + s[2][1]],
        [0.0, 0.0, 0.0, -s[0][0] - s[1][1] + s[2][2]],
    ];
    for i in 0..4 {
        for j in 0..i {
            m[i][j] = m[j][i];
        }
    }
    let q = top_eigenvector(m);
    let quat = [q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32];
    let r = rotation(quat);
    let mut along = 0.0f64;
    for (p, t) in from.iter().zip(to).take(n) {
        for i in 0..3 {
            let rp: f64 = (0..3).map(|j| r[i][j] as f64 * (p[j] as f64 - pm[j])).sum();
            along += rp * (t[i] as f64 - qm[i]);
        }
    }
    let scale = (along / spread) as f32;
    if !(scale.is_finite() && scale > 0.0) {
        return None;
    }
    let mut shift = [0.0; 3];
    for i in 0..3 {
        let rp: f64 = (0..3).map(|j| r[i][j] as f64 * pm[j]).sum();
        shift[i] = (qm[i] - scale as f64 * rp) as f32;
    }
    Some(Similarity { quat, scale, shift })
}

/// Unit eigenvector of a symmetric 4×4 matrix for its largest eigenvalue (Jacobi rotations).
fn top_eigenvector(mut a: [[f64; 4]; 4]) -> [f64; 4] {
    let mut v = [[0.0f64; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..32 {
        let off: f64 = (0..4).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        if off < 1e-24 {
            break;
        }
        for p in 0..3 {
            for q in p + 1..4 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..4 {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..4 {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for row in &mut v {
                    let (vp, vq) = (row[p], row[q]);
                    row[p] = c * vp - s * vq;
                    row[q] = s * vp + c * vq;
                }
            }
        }
    }
    let best = (0..4).max_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j])).unwrap_or(0);
    let mut q = [v[0][best], v[1][best], v[2][best], v[3][best]];
    let len = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
    let sign = if q[0] < 0.0 { -1.0 } else { 1.0 };
    for x in &mut q {
        *x *= sign / len;
    }
    q
}

/// Fits the head model to tracked face landmarks and smooths the fit over time, as X-Ray
/// Mirror does, so the layers glide instead of jittering.
#[derive(Debug, Clone, Default)]
pub struct HeadTracker {
    last: Option<(Similarity, f32)>,
}

impl HeadTracker {
    /// Forgets the head, so the next fit starts fresh.
    pub fn lose(&mut self) {
        self.last = None;
    }

    /// `landmarks` are MediaPipe face mesh points in the picture's pixels (x right, y
    /// down, z in the same unit, smaller towards the viewer); `width` and `height` are the
    /// picture's size.
    pub fn update(&mut self, landmarks: &[[f32; 3]], width: u32, height: u32) -> Option<HeadFit> {
        let w = width.max(1) as f32;
        let seen = |id: usize| landmarks.get(id).map(|p| [p[0] / w, p[1] / w, p[2] / w]);
        let mut from = Vec::with_capacity(FIT_POINTS.len());
        let mut to = Vec::with_capacity(FIT_POINTS.len());
        for (id, model) in FIT_POINTS {
            if let Some(p) = seen(id) {
                from.push(model);
                to.push(p);
            }
        }
        let fit = fit_similarity(&from, &to)?;
        let gap = match (seen(LIPS.0), seen(LIPS.1)) {
            (Some(a), Some(b)) => ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() / fit.scale,
            _ => 0.0,
        };
        // Lips a few millimetres apart are still a closed mouth; 4 cm is wide open.
        let jaw = ((gap - 0.3) / 3.7).clamp(0.0, 1.0);
        let (fit, jaw) = match self.last {
            None => (fit, jaw),
            Some((old, old_jaw)) => {
                let mut shift = [0.0; 3];
                for i in 0..3 {
                    shift[i] = old.shift[i] + (fit.shift[i] - old.shift[i]) * 0.6;
                }
                let smooth = Similarity {
                    quat: nlerp(old.quat, fit.quat, 0.55),
                    scale: old.scale + (fit.scale - old.scale) * 0.5,
                    shift,
                };
                (smooth, old_jaw + (jaw - old_jaw) * 0.6)
            }
        };
        self.last = Some((fit, jaw));
        Some(HeadFit { rows: fit.rows(), aspect: height.max(1) as f32 / w, jaw })
    }
}

fn nlerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let dot: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
    let sign = if dot < 0.0 { -1.0 } else { 1.0 };
    let mut q = [0.0; 4];
    for i in 0..4 {
        q[i] = a[i] + (b[i] * sign - a[i]) * t;
    }
    let len = q.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-12);
    q.map(|x| x / len)
}

/// One frame of an X-Ray effect's settings, in the units the renderer works in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XrayFrame {
    pub skull: bool,
    pub brain: bool,
    pub muscles: bool,
    pub eyes: bool,
    pub outline: bool,
    /// Layer brightness, the beat and bass glow included.
    pub gain: f32,
    /// How much of the real face shows through, 0..1.
    pub real: f32,
    pub feather: f32,
    /// Size of the model against the tracked head (1 fits).
    pub size: f32,
    /// How much the inner layers swell right now (1 is at rest).
    pub swell: f32,
}

impl XrayFrame {
    /// `values` are the effect's modulated channel values ([`Effect::values`](crate::Effect::values)).
    pub fn new(values: &[f32], inputs: &ModInputs) -> Self {
        let ty = crate::library().get(XRAY_ID).cloned();
        let real = |name: &str| {
            let Some(t) = &ty else { return 0.0 };
            t.channels
                .iter()
                .zip(values)
                .find(|(ch, _)| t.input(ch).name == name)
                .map_or(0.0, |(ch, v)| t.input(ch).real(ch.component, *v))
        };
        let on = |name: &str| real(name) >= 0.5;
        // A flash on each beat that fades before the next one.
        let kick = (1.0 - inputs.beat.rem_euclid(1.0) as f32).powi(3);
        // Beat glow dims the layers a little between beats and lifts them on the beat, so the
        // flash reads without washing the layers out to white.
        let beat_glow = real("beat_glow") / 100.0;
        let glow = 1.0 + beat_glow * (0.9 * kick - 0.3) + real("bass_glow") / 100.0 * inputs.bands[0];
        Self {
            skull: on("skull"),
            brain: on("brain"),
            muscles: on("muscles"),
            eyes: on("eyes"),
            outline: on("outline"),
            gain: real("brightness") / 100.0 * glow,
            real: (real("real") / 100.0).clamp(0.0, 1.0),
            feather: (real("feather") / 100.0).clamp(0.0, 1.0),
            size: real("size") / 100.0,
            swell: 1.0 + real("throb") / 100.0 * 0.12 * kick,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(s: &Similarity, p: [f32; 3]) -> [f32; 3] {
        let rows = s.rows();
        [0, 1, 2].map(|i| rows[i][0] * p[0] + rows[i][1] * p[1] + rows[i][2] * p[2] + rows[i][3])
    }

    #[test]
    fn fit_recovers_a_known_pose() {
        let len = (1.0f32 + 0.04 + 0.09 + 0.01).sqrt();
        let truth =
            Similarity { quat: [1.0 / len, 0.2 / len, -0.3 / len, 0.1 / len], scale: 0.013, shift: [0.4, 0.3, -0.05] };
        let from: Vec<[f32; 3]> = FIT_POINTS.iter().map(|(_, p)| *p).collect();
        let to: Vec<[f32; 3]> = from.iter().map(|p| apply(&truth, *p)).collect();
        let fit = fit_similarity(&from, &to).unwrap();
        assert!((fit.scale - truth.scale).abs() < 1e-5, "{fit:?}");
        for (p, q) in from.iter().zip(&to) {
            let got = apply(&fit, *p);
            for i in 0..3 {
                assert!((got[i] - q[i]).abs() < 1e-4, "{got:?} vs {q:?}");
            }
        }
    }

    #[test]
    fn fit_needs_points_that_spread() {
        assert!(fit_similarity(&[[0.0; 3]; 2], &[[1.0; 3]; 2]).is_none());
        assert!(fit_similarity(&[[1.0; 3]; 5], &[[2.0; 3]; 5]).is_none());
    }

    /// A face looking straight at the camera: the model's own fit points, turned into
    /// picture pixels (y down, z towards the viewer negative).
    fn facing(width: f32, px_per_cm: f32, centre: [f32; 2], mouth_gap_cm: f32) -> Vec<[f32; 3]> {
        let mut lm = vec![[0.0; 3]; 478];
        for (id, p) in FIT_POINTS {
            lm[id] = [centre[0] * width + p[0] * px_per_cm, centre[1] * width - p[1] * px_per_cm, -p[2] * px_per_cm];
        }
        let mouth = [centre[0] * width, centre[1] * width + 4.3 * px_per_cm, -5.0 * px_per_cm];
        lm[13] = mouth;
        lm[14] = [mouth[0], mouth[1] + mouth_gap_cm * px_per_cm, mouth[2]];
        lm
    }

    #[test]
    fn head_lands_where_the_face_is_and_the_jaw_follows_the_mouth() {
        let mut tracker = HeadTracker::default();
        let fit = tracker.update(&facing(1280.0, 20.0, [0.5, 0.3], 0.0), 1280, 720).unwrap();
        assert!((fit.aspect - 0.5625).abs() < 1e-6);
        // The bridge of the nose (model x = 0, y = 3.271) is 3.271 cm above the centre.
        let nose = fit.project([0.0, 3.271, 5.236]);
        assert!((nose[0] - 0.5).abs() < 1e-3, "{nose:?}");
        assert!((nose[1] - (0.3 * 1280.0 - 3.271 * 20.0) / 720.0).abs() < 1e-3, "{nose:?}");
        // The person's left (+x) is on the picture's right, and up is up.
        assert!(fit.rows[0][0] > 0.0 && fit.rows[1][1] < 0.0 && fit.rows[2][2] < 0.0);
        assert_eq!(fit.jaw, 0.0);
        let mut tracker = HeadTracker::default();
        let open = tracker.update(&facing(1280.0, 20.0, [0.5, 0.3], 4.0), 1280, 720).unwrap();
        assert!(open.jaw > 0.95, "{}", open.jaw);
    }

    #[test]
    fn fit_is_smoothed_until_the_head_is_lost() {
        let mut tracker = HeadTracker::default();
        tracker.update(&facing(1000.0, 20.0, [0.3, 0.3], 0.0), 1000, 1000).unwrap();
        let moved = facing(1000.0, 20.0, [0.7, 0.3], 0.0);
        let x = tracker.update(&moved, 1000, 1000).unwrap().project([0.0; 3])[0];
        assert!(x > 0.45 && x < 0.65, "part of the way: {x}");
        tracker.lose();
        let x = tracker.update(&moved, 1000, 1000).unwrap().project([0.0; 3])[0];
        assert!((x - 0.7).abs() < 1e-3, "all the way after a loss: {x}");
    }

    #[test]
    fn settings_follow_the_beat_and_the_bass() {
        let fx = crate::Effect::new(XRAY_ID);
        let at = |beat: f64, bass: f32| {
            let inputs = ModInputs { beat, bands: [bass, 0.0, 0.0, 0.0], ..Default::default() };
            XrayFrame::new(&fx.values(&inputs), &inputs)
        };
        let rest = at(0.999, 0.0);
        assert!(rest.skull && rest.brain && !rest.muscles && rest.eyes && rest.outline);
        assert!((rest.gain - 0.82).abs() < 0.01 && (rest.swell - 1.0).abs() < 0.01, "{rest:?}");
        assert!((rest.real - 0.12).abs() < 1e-4 && (rest.size - 1.0).abs() < 1e-4);
        let hit = at(4.0, 0.0);
        assert!(hit.gain > 1.3 && hit.swell > 1.03, "{hit:?}");
        assert!(at(0.999, 1.0).gain > 1.1);
    }
}
