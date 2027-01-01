//! Face tracking for the X-Ray effect: finds one face in a picture and returns MediaPipe's
//! 478 face mesh landmarks, then a [`HeadFit`] for the renderer.
//!
//! The two models are the TensorFlow Lite files inside MediaPipe's `face_landmarker.task`
//! (Apache-2.0): the BlazeFace short-range detector and the face mesh. They ship in
//! `assets/face-tracking` and run on `tract`. What MediaPipe's graph does around them is
//! redone here: the detector's anchors and box decoding, the rotated crop the mesh model
//! looks at, and following the face from one frame's landmarks to the next frame's crop,
//! so the detector only runs when there is no face yet.
//!
//! [`FaceModels`] and [`FaceFinder`] work on one picture at a time. [`Tracker`] runs them
//! on its own thread with a one-frame mailbox per picture source, so a caller on the
//! render thread never waits.

mod worker;

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use tract_tflite::prelude::*;

pub use openvj_core::xray::HeadFit;
pub use worker::Tracker;

/// File names in `assets/face-tracking`.
pub const DETECTOR_FILE: &str = "face_detector.tflite";
pub const LANDMARKS_FILE: &str = "face_landmarks_detector.tflite";

/// Points the face mesh model returns.
pub const LANDMARKS: usize = 478;
/// The face mesh ids of the outer eye corners: the person's right eye (on the picture's
/// left) and left eye.
const EYES: (usize, usize) = (33, 263);

const DETECTOR_SIZE: usize = 128;
const MESH_SIZE: usize = 256;
/// How sure each model must be that it sees a face.
const MIN_SCORE: f32 = 0.5;
/// The crop is this much larger than the face, as in MediaPipe.
const CROP_SCALE: f32 = 1.5;

type Plan = Arc<TypedRunnableModel>;

/// The loaded models. Cheap to clone.
#[derive(Clone)]
pub struct FaceModels {
    detector: Plan,
    mesh: Plan,
    anchors: Arc<Vec<[f32; 2]>>,
}

impl FaceModels {
    /// Loads the models from `assets/face-tracking` (see [`openvj_core::xray::assets_dir`]).
    pub fn bundled() -> Result<Self> {
        let dir = openvj_core::xray::assets_dir().context("openVJ's assets folder is missing")?.join("face-tracking");
        Self::load(&dir)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let read = |name: &str| std::fs::read(dir.join(name)).with_context(|| format!("reading {name}"));
        Self::from_bytes(&read(DETECTOR_FILE)?, &read(LANDMARKS_FILE)?)
    }

    pub fn from_bytes(detector: &[u8], mesh: &[u8]) -> Result<Self> {
        let plan = |bytes: &[u8], what: &str| -> Result<Plan> {
            let model = tract_tflite::tflite().model_for_read(&mut std::io::Cursor::new(bytes));
            model
                .and_then(|m| m.into_optimized())
                .and_then(|m| m.into_runnable())
                .with_context(|| format!("loading the {what} model"))
        };
        Ok(Self {
            detector: plan(detector, "face detector")?,
            mesh: plan(mesh, "face mesh")?,
            anchors: Arc::new(anchors()),
        })
    }
}

/// The detector's anchor centres, 0..1 across its input, in output order: a 16×16 grid
/// with two anchors a cell, then an 8×8 grid with six.
fn anchors() -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(896);
    for (grid, per_cell) in [(16, 2), (8, 6)] {
        for y in 0..grid {
            for x in 0..grid {
                for _ in 0..per_cell {
                    out.push([(x as f32 + 0.5) / grid as f32, (y as f32 + 0.5) / grid as f32]);
                }
            }
        }
    }
    out
}

/// A picture as tightly packed RGBA8.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    pub rgba: &'a [u8],
    pub width: u32,
    pub height: u32,
}

impl Picture<'_> {
    /// The colour at a point in pixels, blended from its four neighbours, 0..1 a channel.
    /// Outside the picture is black.
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let (w, h) = (self.width as i64, self.height as i64);
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let mut out = [0.0; 3];
        for (dy, wy) in [(0, 1.0 - ty), (1, ty)] {
            for (dx, wx) in [(0, 1.0 - tx), (1, tx)] {
                let (px, py) = (x0 as i64 + dx, y0 as i64 + dy);
                if px < 0 || py < 0 || px >= w || py >= h {
                    continue;
                }
                let i = ((py * w + px) * 4) as usize;
                for c in 0..3 {
                    out[c] += self.rgba[i + c] as f32 * (wx * wy / 255.0);
                }
            }
        }
        out
    }
}

/// The square the face mesh model looks at: centre and side in picture pixels, turned so
/// the eyes are level (radians, clockwise on screen).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Crop {
    centre: [f32; 2],
    side: f32,
    angle: f32,
}

impl Crop {
    /// Where a point of the crop (0..1 across and down) is in the picture.
    fn in_picture(self, u: f32, v: f32) -> [f32; 2] {
        let (s, c) = self.angle.sin_cos();
        let (x, y) = ((u - 0.5) * self.side, (v - 0.5) * self.side);
        [self.centre[0] + x * c - y * s, self.centre[1] + x * s + y * c]
    }
}

/// Follows one face through the pictures of one source.
pub struct FaceFinder {
    models: FaceModels,
    crop: Option<Crop>,
}

impl FaceFinder {
    pub fn new(models: FaceModels) -> Self {
        Self { models, crop: None }
    }

    /// The face's landmarks in picture pixels (x right, y down, z in the same unit,
    /// smaller towards the viewer), or `None` when there is no face.
    pub fn find(&mut self, picture: Picture) -> Result<Option<Vec<[f32; 3]>>> {
        ensure!(
            picture.width > 0 && picture.rgba.len() >= picture.width as usize * picture.height as usize * 4,
            "picture is smaller than its size says"
        );
        let crop = match self.crop {
            Some(c) => c,
            None => match self.detect(picture)? {
                Some(c) => c,
                None => return Ok(None),
            },
        };
        let found = self.mesh(picture, crop)?;
        self.crop = found.as_deref().and_then(|lm| next_crop(lm, picture));
        Ok(found)
    }

    /// Runs the detector over the whole picture and returns the crop around its best face.
    fn detect(&self, picture: Picture) -> Result<Option<Crop>> {
        // The picture sits centred in a square, with black bars, and is scaled to the input.
        let side = picture.width.max(picture.height) as f32;
        let pad = [(side - picture.width as f32) / 2.0, (side - picture.height as f32) / 2.0];
        let n = DETECTOR_SIZE;
        let step = side / n as f32;
        let mut input = vec![0.0f32; n * n * 3];
        for y in 0..n {
            for x in 0..n {
                let (px, py) = ((x as f32 + 0.5) * step - pad[0], (y as f32 + 0.5) * step - pad[1]);
                let rgb = if step > 1.5 { self.area(picture, px, py, step) } else { picture.sample(px, py) };
                for c in 0..3 {
                    input[(y * n + x) * 3 + c] = rgb[c] * 2.0 - 1.0;
                }
            }
        }
        let input = Tensor::from_shape(&[1, n, n, 3], &input)?;
        let out = self.models.detector.run(tvec!(input.into()))?;
        let (mut boxes, mut scores) = (None, None);
        for t in out.iter() {
            match t.shape().last() {
                Some(16) => boxes = Some(t.to_plain_array_view::<f32>()?.iter().copied().collect::<Vec<f32>>()),
                Some(1) => scores = Some(t.to_plain_array_view::<f32>()?.iter().copied().collect::<Vec<f32>>()),
                _ => {}
            }
        }
        let (boxes, scores) = (boxes.context("detector boxes")?, scores.context("detector scores")?);
        Ok(best_face(&boxes, &scores, &self.models.anchors).map(|face| {
            let px = |p: [f32; 2]| [p[0] * side - pad[0], p[1] * side - pad[1]];
            let (right_eye, left_eye) = (px(face.right_eye), px(face.left_eye));
            Crop {
                centre: px(face.centre),
                side: face.size[0].max(face.size[1]) * side * CROP_SCALE,
                angle: (left_eye[1] - right_eye[1]).atan2(left_eye[0] - right_eye[0]),
            }
        }))
    }

    /// The mean colour of a `step` wide square around a point: shrinking a large picture
    /// to the detector's input without skipping pixels.
    fn area(&self, picture: Picture, x: f32, y: f32, step: f32) -> [f32; 3] {
        let taps = (step.ceil() as usize).clamp(2, 4);
        let mut sum = [0.0; 3];
        for j in 0..taps {
            for i in 0..taps {
                let o = |k: usize| ((k as f32 + 0.5) / taps as f32 - 0.5) * step;
                let rgb = picture.sample(x + o(i), y + o(j));
                for c in 0..3 {
                    sum[c] += rgb[c];
                }
            }
        }
        sum.map(|v| v / (taps * taps) as f32)
    }

    /// Runs the face mesh model on a crop. `None` when it doesn't see a face there.
    fn mesh(&self, picture: Picture, crop: Crop) -> Result<Option<Vec<[f32; 3]>>> {
        let n = MESH_SIZE;
        let step = crop.side / n as f32;
        let mut input = vec![0.0f32; n * n * 3];
        for y in 0..n {
            for x in 0..n {
                let p = crop.in_picture((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                let rgb = if step > 1.5 { self.area(picture, p[0], p[1], step) } else { picture.sample(p[0], p[1]) };
                input[(y * n + x) * 3..][..3].copy_from_slice(&rgb);
            }
        }
        let input = Tensor::from_shape(&[1, n, n, 3], &input)?;
        let out = self.models.mesh.run(tvec!(input.into()))?;
        let (mut points, mut score) = (None, None);
        for t in out.iter() {
            if t.len() == LANDMARKS * 3 {
                points = Some(t.to_plain_array_view::<f32>()?.iter().copied().collect::<Vec<f32>>());
            } else if t.rank() == 4 && t.len() == 1 {
                score = t.to_plain_array_view::<f32>()?.iter().next().copied();
            }
        }
        let (points, score) = (points.context("face mesh points")?, score.context("face mesh score")?);
        if score < MIN_SCORE {
            return Ok(None);
        }
        let scale = crop.side / n as f32;
        Ok(Some(
            points
                .chunks(3)
                .map(|p| {
                    let [x, y] = crop.in_picture(p[0] / n as f32, p[1] / n as f32);
                    [x, y, p[2] * scale]
                })
                .collect(),
        ))
    }
}

/// A detected face, 0..1 across the detector's square input.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Detection {
    centre: [f32; 2],
    size: [f32; 2],
    right_eye: [f32; 2],
    left_eye: [f32; 2],
    score: f32,
}

/// Decodes the detector's raw output and returns its most certain face, if any passes.
fn best_face(boxes: &[f32], scores: &[f32], anchors: &[[f32; 2]]) -> Option<Detection> {
    let (i, raw) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let score = 1.0 / (1.0 + (-raw.clamp(-100.0, 100.0)).exp());
    let (b, a) = (boxes.get(i * 16..i * 16 + 16)?, anchors.get(i)?);
    if score < MIN_SCORE {
        return None;
    }
    let s = DETECTOR_SIZE as f32;
    let point = |k: usize| [b[k] / s + a[0], b[k + 1] / s + a[1]];
    Some(Detection { centre: point(0), size: [b[2] / s, b[3] / s], right_eye: point(4), left_eye: point(6), score })
}

/// The crop for the next picture, from this picture's landmarks: around all of them, with
/// the eyes level. `None` when the face has left the picture.
fn next_crop(landmarks: &[[f32; 3]], picture: Picture) -> Option<Crop> {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in landmarks {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let inside =
        centre[0] >= 0.0 && centre[1] >= 0.0 && centre[0] < picture.width as f32 && centre[1] < picture.height as f32;
    let side = (hi[0] - lo[0]).max(hi[1] - lo[1]) * CROP_SCALE;
    let (r, l) = (landmarks.get(EYES.0)?, landmarks.get(EYES.1)?);
    (inside && side >= 8.0).then(|| Crop { centre, side, angle: (l[1] - r[1]).atan2(l[0] - r[0]) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_match_the_detector() {
        let a = anchors();
        assert_eq!(a.len(), 896);
        assert_eq!(a[0], [1.0 / 32.0, 1.0 / 32.0]);
        assert_eq!(a[2], [3.0 / 32.0, 1.0 / 32.0]);
        assert_eq!(a[512], [1.0 / 16.0, 1.0 / 16.0]);
        assert_eq!(a[895], [15.0 / 16.0, 15.0 / 16.0]);
    }

    #[test]
    fn the_most_certain_face_is_decoded_around_its_anchor() {
        let anchors = anchors();
        let mut boxes = vec![0.0; 896 * 16];
        let mut scores = vec![-10.0; 896];
        assert!(best_face(&boxes, &scores, &anchors).is_none());
        scores[512] = 3.0;
        boxes[512 * 16..][..8].copy_from_slice(&[12.8, 0.0, 25.6, 32.0, -6.4, 0.0, 6.4, 0.0]);
        let face = best_face(&boxes, &scores, &anchors).unwrap();
        assert!((face.centre[0] - (1.0 / 16.0 + 0.1)).abs() < 1e-6 && (face.centre[1] - 1.0 / 16.0).abs() < 1e-6);
        assert_eq!(face.size, [0.2, 0.25]);
        assert!(face.right_eye[0] < face.left_eye[0]);
        assert!(face.score > 0.95);
    }

    #[test]
    fn crops_turn_with_the_eyes_and_follow_the_landmarks() {
        let crop = Crop { centre: [100.0, 50.0], side: 40.0, angle: std::f32::consts::FRAC_PI_2 };
        // Turned a quarter clockwise, the crop's right edge points down the picture.
        let p = crop.in_picture(1.0, 0.5);
        assert!((p[0] - 100.0).abs() < 1e-4 && (p[1] - 70.0).abs() < 1e-4, "{p:?}");

        let rgba = vec![0u8; 200 * 100 * 4];
        let picture = Picture { rgba: &rgba, width: 200, height: 100 };
        let mut lm = vec![[90.0, 40.0, 0.0]; LANDMARKS];
        lm[0] = [80.0, 30.0, 0.0];
        lm[1] = [120.0, 60.0, 0.0];
        lm[EYES.0] = [90.0, 40.0, 0.0];
        lm[EYES.1] = [110.0, 40.0, 0.0];
        let next = next_crop(&lm, picture).unwrap();
        assert_eq!(next, Crop { centre: [100.0, 45.0], side: 60.0, angle: 0.0 });
        // A face that has drifted out of the picture is let go.
        let gone: Vec<[f32; 3]> = lm.iter().map(|p| [p[0] + 300.0, p[1], 0.0]).collect();
        assert!(next_crop(&gone, picture).is_none());
    }

    #[test]
    fn sampling_blends_neighbours_and_is_black_outside() {
        let rgba = [255, 0, 0, 255, 0, 0, 255, 255];
        let picture = Picture { rgba: &rgba, width: 2, height: 1 };
        assert_eq!(picture.sample(0.5, 0.5), [1.0, 0.0, 0.0]);
        let mid = picture.sample(1.0, 0.5);
        assert!((mid[0] - 0.5).abs() < 1e-6 && (mid[2] - 0.5).abs() < 1e-6);
        assert_eq!(picture.sample(-5.0, 0.5), [0.0; 3]);
    }

    /// The models see nothing in an empty picture, and say so without an error.
    #[test]
    fn bundled_models_load_and_find_no_face_in_a_blank_picture() {
        let mut finder = FaceFinder::new(FaceModels::bundled().unwrap());
        let rgba = vec![40u8; 320 * 240 * 4];
        assert!(finder.find(Picture { rgba: &rgba, width: 320, height: 240 }).unwrap().is_none());
    }

    /// Run with `OPENVJ_FACE_PHOTO=/path/to/portrait.jpg cargo test -p openvj-track -- --nocapture`.
    /// No photo of a person is kept in the repo, so this is skipped without one.
    #[test]
    fn a_portrait_is_tracked() {
        let Some(path) = std::env::var_os("OPENVJ_FACE_PHOTO") else {
            eprintln!("skipping: OPENVJ_FACE_PHOTO is not set");
            return;
        };
        let img = image::open(path).unwrap().to_rgba8();
        let picture = Picture { rgba: img.as_raw(), width: img.width(), height: img.height() };
        let mut finder = FaceFinder::new(FaceModels::bundled().unwrap());
        let first = finder.find(picture).unwrap().expect("a face");
        assert_eq!(first.len(), LANDMARKS);
        // The second look starts from the first one's landmarks, and agrees with it.
        let t = std::time::Instant::now();
        let second = finder.find(picture).unwrap().expect("still a face");
        eprintln!("tracking one frame took {:?}", t.elapsed());
        let (w, h) = (img.width() as f32, img.height() as f32);
        for (a, b) in first.iter().zip(&second) {
            assert!((a[0] - b[0]).abs() < w * 0.02 && (a[1] - b[1]).abs() < h * 0.02, "{a:?} vs {b:?}");
            assert!(b[0] > -0.2 * w && b[0] < 1.2 * w && b[1] > -0.2 * h && b[1] < 1.2 * h);
        }
        // Eyes above the chin, the person's right eye on the picture's left, nose nearest.
        assert!(second[33][0] < second[263][0] && second[33][1] < second[152][1]);
        assert!(second[1][2] < second[234][2] && second[1][2] < second[454][2]);
        let mut head = openvj_core::xray::HeadTracker::default();
        let fit = head.update(&second, img.width(), img.height()).unwrap();
        let nose = fit.project([0.0, -1.127, 7.476]);
        assert!((nose[0] - second[1][0] / w).abs() < 0.03 && (nose[1] - second[1][1] / h).abs() < 0.03, "{nose:?}");
        if let Some(out) = std::env::var_os("OPENVJ_FACE_DEBUG") {
            let mut img = img.clone();
            for p in &second {
                let (x, y) = (p[0].round() as i64, p[1].round() as i64);
                if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
                    img.put_pixel(x as u32, y as u32, image::Rgba([0, 255, 120, 255]));
                }
            }
            img.save(out).unwrap();
        }
    }
}
