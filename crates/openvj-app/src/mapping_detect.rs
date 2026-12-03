//! Detect surfaces: finds the main surfaces in a guide picture (a photo of the venue, or a camera
//! frame) and outlines them, so each one can become a mask.
//!
//! Three ways to split the picture into regions, all on a small copy of it:
//! - **Edges**: Sobel edges split the picture; the areas between them are the surfaces.
//! - **Brightness**: Otsu's threshold separates lit surfaces from a dark background.
//! - **Colour**: k-means groups pixels by colour; each connected patch of one colour is a surface.
//!
//! Each region's outer boundary is traced (Moore neighbour tracing) and simplified
//! (Douglas-Peucker). Plain Rust, no image-processing crate.

use openvj_core::Point;

/// How the picture is split into surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    #[default]
    Edges,
    Brightness,
    Colour,
}

impl Method {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Brightness,
            2 => Self::Colour,
            _ => Self::Edges,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// The detection controls, each 0 to 1 as its bar shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub method: Method,
    /// Edges: how faint an edge still splits surfaces. Brightness: how dark a surface may be.
    /// Colour: how many colours to tell apart.
    pub sensitivity: f32,
    /// Smallest surface kept, from 0.1% to 10% of the picture (log scale).
    pub min_size: f32,
    /// How much outlines are straightened: 0 follows the pixels, 1 keeps only the main corners.
    pub simplify: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { method: Method::Edges, sensitivity: 0.5, min_size: 0.3, simplify: 0.3 }
    }
}

pub const SETTING_NAMES: [&str; 3] = ["Sensitivity", "Minimum size", "Simplify"];

impl Settings {
    pub fn bars(&self) -> [f32; 3] {
        [self.sensitivity, self.min_size, self.simplify]
    }

    pub fn set_bar(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match i {
            0 => self.sensitivity = v,
            1 => self.min_size = v,
            _ => self.simplify = v,
        }
    }

    /// The smallest surface kept, as a share of the picture.
    fn min_area(&self) -> f32 {
        0.001 * 100f32.powf(self.min_size.clamp(0.0, 1.0))
    }
}

/// The longer side of the copy detection works on.
const WORK_SIDE: u32 = 320;

/// At most this many surfaces, largest first.
const MAX_SURFACES: usize = 32;

/// Regions larger than this share of the picture are taken as the background.
const BACKGROUND: f32 = 0.5;

/// Finds surfaces in a `width`×`height` RGBA picture. Returns their outlines, largest first, with
/// points from 0 to 1 across the picture (x right, y down).
pub fn detect(rgba: &[u8], width: u32, height: u32, st: &Settings) -> Vec<Vec<Point>> {
    if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
        return Vec::new();
    }
    let img = Small::from_rgba(rgba, width, height);
    let (w, h) = (img.w, img.h);
    let labels = match st.method {
        Method::Edges => edge_regions(&img, st.sensitivity),
        Method::Brightness => bright_regions(&img, st.sensitivity),
        Method::Colour => colour_regions(&img, st.sensitivity),
    };
    let count = labels.iter().copied().max().unwrap_or(0) as usize;
    let mut area = vec![0usize; count + 1];
    for &l in &labels {
        area[l as usize] += 1;
    }
    let total = (w * h) as f32;
    let min = (st.min_area() * total).max(4.0);
    let mut kept: Vec<u32> = (1..=count as u32)
        .filter(|&l| {
            let a = area[l as usize] as f32;
            a >= min && a <= BACKGROUND * total
        })
        .collect();
    kept.sort_by_key(|&l| std::cmp::Reverse(area[l as usize]));
    kept.truncate(MAX_SURFACES);
    kept.into_iter()
        .filter_map(|l| {
            let outline = trace(&labels, w, h, l);
            let perimeter: f32 = (0..outline.len()).map(|i| dist(outline[i], outline[(i + 1) % outline.len()])).sum();
            let eps = (st.simplify.clamp(0.0, 1.0) * 0.03 * perimeter).max(0.75);
            let poly = simplify_closed(&outline, eps);
            (poly.len() >= 3).then(|| poly.iter().map(|p| [(p[0] + 0.5) / w as f32, (p[1] + 0.5) / h as f32]).collect())
        })
        .collect()
}

/// A downscaled copy: RGB and luminance, 0 to 255.
struct Small {
    w: u32,
    h: u32,
    rgb: Vec<[f32; 3]>,
    luma: Vec<f32>,
}

impl Small {
    /// Box-averages the picture down to at most [`WORK_SIDE`] on its longer side.
    fn from_rgba(rgba: &[u8], width: u32, height: u32) -> Self {
        let scale = (width.max(height) as f32 / WORK_SIDE as f32).max(1.0);
        let w = ((width as f32 / scale).round() as u32).max(1);
        let h = ((height as f32 / scale).round() as u32).max(1);
        let mut rgb = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            let (y0, y1) = (y * height / h, ((y + 1) * height / h).max(y * height / h + 1));
            for x in 0..w {
                let (x0, x1) = (x * width / w, ((x + 1) * width / w).max(x * width / w + 1));
                let mut sum = [0.0f32; 3];
                for sy in y0..y1.min(height) {
                    for sx in x0..x1.min(width) {
                        let i = ((sy * width + sx) * 4) as usize;
                        for c in 0..3 {
                            sum[c] += rgba[i + c] as f32;
                        }
                    }
                }
                let n = ((y1.min(height) - y0) * (x1.min(width) - x0)).max(1) as f32;
                rgb.push(sum.map(|v| v / n));
            }
        }
        let luma = rgb.iter().map(|c| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).collect();
        Self { w, h, rgb, luma }
    }
}

/// A 5×5 blur (two passes of a 3×3 box per axis), clamped at the borders.
fn blur(v: &[f32], w: u32, h: u32) -> Vec<f32> {
    let (w, h) = (w as i64, h as i64);
    let at = |v: &[f32], x: i64, y: i64| v[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    let mut cur = v.to_vec();
    for _ in 0..2 {
        let mut horiz = vec![0.0; cur.len()];
        for y in 0..h {
            for x in 0..w {
                horiz[(y * w + x) as usize] = (at(&cur, x - 1, y) + at(&cur, x, y) + at(&cur, x + 1, y)) / 3.0;
            }
        }
        for y in 0..h {
            for x in 0..w {
                cur[(y * w + x) as usize] = (at(&horiz, x, y - 1) + at(&horiz, x, y) + at(&horiz, x, y + 1)) / 3.0;
            }
        }
    }
    cur
}

/// Otsu's threshold on values from 0 to 255.
fn otsu(v: &[f32]) -> f32 {
    let mut hist = [0u32; 256];
    for &x in v {
        hist[x.clamp(0.0, 255.0) as usize] += 1;
    }
    let total = v.len() as f64;
    let sum: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut w0, mut sum0, mut best, mut best_t) = (0.0f64, 0.0f64, -1.0f64, 128usize);
    for (t, &c) in hist.iter().enumerate() {
        w0 += c as f64;
        sum0 += t as f64 * c as f64;
        let w1 = total - w0;
        if w0 == 0.0 || w1 == 0.0 {
            continue;
        }
        let (m0, m1) = (sum0 / w0, (sum - sum0) / w1);
        let between = w0 * w1 * (m0 - m1).powi(2);
        if between > best {
            (best, best_t) = (between, t);
        }
    }
    best_t as f32 + 0.5
}

/// Labels the connected areas where `inside` is true (1, 2, …; 0 outside). 4-connected.
fn components(inside: &[bool], w: u32, h: u32) -> Vec<u32> {
    let (w, h) = (w as usize, h as usize);
    let mut labels = vec![0u32; w * h];
    let mut next = 0;
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !inside[start] || labels[start] != 0 {
            continue;
        }
        next += 1;
        labels[start] = next;
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            let mut visit = |j: usize| {
                if inside[j] && labels[j] == 0 {
                    labels[j] = next;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < w {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - w);
            }
            if y + 1 < h {
                visit(i + w);
            }
        }
    }
    labels
}

/// Shrinks then grows `mask` by one pixel: removes specks and thin bridges.
fn open(mask: &[bool], w: u32, h: u32) -> Vec<bool> {
    let morph = |m: &[bool], keep_if_all: bool| -> Vec<bool> {
        let (w, h) = (w as i64, h as i64);
        let mut out = vec![false; m.len()];
        for y in 0..h {
            for x in 0..w {
                let mut all = true;
                let mut any = false;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (nx, ny) = (x + dx, y + dy);
                        let v = nx >= 0 && ny >= 0 && nx < w && ny < h && m[(ny * w + nx) as usize];
                        all &= v;
                        any |= v;
                    }
                }
                out[(y * w + x) as usize] = if keep_if_all { all } else { any };
            }
        }
        out
    };
    morph(&morph(mask, true), false)
}

/// Grows labelled regions into unlabelled pixels `steps` times (giving back what edges took).
fn grow(labels: &mut [u32], w: u32, h: u32, steps: usize) {
    let (w, h) = (w as usize, h as usize);
    for _ in 0..steps {
        let before = labels.to_vec();
        for i in 0..w * h {
            if before[i] != 0 {
                continue;
            }
            let (x, y) = (i % w, i / w);
            let n = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ];
            if let Some(l) = n.into_iter().flatten().map(|j| before[j]).find(|&l| l != 0) {
                labels[i] = l;
            }
        }
    }
}

fn edge_regions(img: &Small, sensitivity: f32) -> Vec<u32> {
    let (w, h) = (img.w as i64, img.h as i64);
    let g = blur(&img.luma, img.w, img.h);
    let at = |x: i64, y: i64| g[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    // Edges at least this strong split surfaces: faint ones count at high sensitivity.
    let threshold = 120.0 - 110.0 * sensitivity.clamp(0.0, 1.0);
    let mut flat = vec![true; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let gx = at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1)
                - at(x - 1, y - 1)
                - 2.0 * at(x - 1, y)
                - at(x - 1, y + 1);
            let gy = at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1)
                - at(x - 1, y - 1)
                - 2.0 * at(x, y - 1)
                - at(x + 1, y - 1);
            if (gx * gx + gy * gy).sqrt() / 4.0 > threshold / 4.0 {
                flat[(y * w + x) as usize] = false;
            }
        }
    }
    // Thicken edges by a pixel so small gaps in them don't join neighbouring surfaces.
    let edges: Vec<bool> = flat.iter().map(|f| !f).collect();
    let thick = open(&edges, img.w, img.h); // removes lone edge pixels (noise)…
    let mut thick2 = thick.clone();
    for y in 0..h {
        for x in 0..w {
            if thick[(y * w + x) as usize] {
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && nx < w && ny < h {
                        thick2[(ny * w + nx) as usize] = true;
                    }
                }
            }
        }
    }
    let inside: Vec<bool> = thick2.iter().map(|e| !e).collect();
    let mut labels = components(&inside, img.w, img.h);
    grow(&mut labels, img.w, img.h, 2);
    labels
}

fn bright_regions(img: &Small, sensitivity: f32) -> Vec<u32> {
    let g = blur(&img.luma, img.w, img.h);
    // Higher sensitivity lowers the threshold, so dimmer surfaces count as lit.
    let t = otsu(&g) + (0.5 - sensitivity.clamp(0.0, 1.0)) * 120.0;
    let lit: Vec<bool> = g.iter().map(|&v| v > t).collect();
    components(&open(&lit, img.w, img.h), img.w, img.h)
}

fn colour_regions(img: &Small, sensitivity: f32) -> Vec<u32> {
    let k = 2 + (sensitivity.clamp(0.0, 1.0) * 6.0).round() as usize;
    // Start the centres at evenly spaced brightness ranks: deterministic, and spread out.
    let mut order: Vec<usize> = (0..img.rgb.len()).collect();
    order.sort_by(|&a, &b| img.luma[a].total_cmp(&img.luma[b]));
    let mut centres: Vec<[f32; 3]> =
        (0..k).map(|i| img.rgb[order[((2 * i + 1) * order.len() / (2 * k)).min(order.len() - 1)]]).collect();
    let mut assign = vec![0usize; img.rgb.len()];
    let d2 = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>();
    for _ in 0..10 {
        for (i, px) in img.rgb.iter().enumerate() {
            assign[i] = (0..k).min_by(|&a, &b| d2(px, &centres[a]).total_cmp(&d2(px, &centres[b]))).unwrap_or(0);
        }
        let mut sums = vec![[0.0f32; 4]; k];
        for (px, &a) in img.rgb.iter().zip(&assign) {
            for c in 0..3 {
                sums[a][c] += px[c];
            }
            sums[a][3] += 1.0;
        }
        for (centre, s) in centres.iter_mut().zip(&sums) {
            if s[3] > 0.0 {
                *centre = [s[0] / s[3], s[1] / s[3], s[2] / s[3]];
            }
        }
    }
    // Connected patches of each colour, labelled together.
    let mut labels = vec![0u32; img.rgb.len()];
    let mut offset = 0;
    for c in 0..k {
        let mask: Vec<bool> = assign.iter().map(|&a| a == c).collect();
        let part = components(&open(&mask, img.w, img.h), img.w, img.h);
        let mut top = 0;
        for (l, &p) in labels.iter_mut().zip(&part) {
            if p != 0 {
                *l = p + offset;
                top = top.max(p);
            }
        }
        offset += top;
    }
    labels
}

/// The outer boundary of region `label`, as pixel centres in order (Moore neighbour tracing,
/// clockwise on screen, with Jacob's stopping criterion).
fn trace(labels: &[u32], w: u32, h: u32, label: u32) -> Vec<Point> {
    const N: [(i64, i64); 8] = [(-1, 0), (-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1)];
    let (w, h) = (w as i64, h as i64);
    let fg = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h && labels[(y * w + x) as usize] == label;
    let Some(start) = labels.iter().position(|&l| l == label) else { return Vec::new() };
    let start = (start as i64 % w, start as i64 / w);
    // The first pixel in raster order has background to its west: enter it from there.
    let (mut p, mut back) = (start, 0usize);
    let mut out = vec![[start.0 as f32, start.1 as f32]];
    for _ in 0..(4 * w * h) {
        let mut next = None;
        for k in 1..=8 {
            let d = (back + k) % 8;
            let q = (p.0 + N[d].0, p.1 + N[d].1);
            if fg(q.0, q.1) {
                // The neighbour checked just before q is background; it's q's new backtrack.
                let b = (p.0 + N[(d + 7) % 8].0, p.1 + N[(d + 7) % 8].1);
                let rel = (b.0 - q.0, b.1 - q.1);
                next = Some((q, N.iter().position(|&n| n == rel).unwrap_or(0)));
                break;
            }
        }
        let Some((q, b)) = next else { break }; // A single pixel.
        if q == start && b == 0 {
            break;
        }
        (p, back) = (q, b);
        if q != start {
            out.push([q.0 as f32, q.1 as f32]);
        }
    }
    out
}

/// Douglas-Peucker on a closed outline: split at the point farthest from the first, simplify both
/// halves.
fn simplify_closed(pts: &[Point], eps: f32) -> Vec<Point> {
    if pts.len() < 4 {
        return pts.to_vec();
    }
    let far = (1..pts.len()).max_by(|&a, &b| dist(pts[0], pts[a]).total_cmp(&dist(pts[0], pts[b]))).unwrap_or(1);
    let mut first = simplify_open(&pts[..=far], eps);
    let mut second: Vec<Point> = pts[far..].to_vec();
    second.push(pts[0]);
    let second = simplify_open(&second, eps);
    first.pop();
    first.extend(&second[..second.len() - 1]);
    first
}

fn simplify_open(pts: &[Point], eps: f32) -> Vec<Point> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let (i, d) = (1..pts.len() - 1)
        .map(|i| (i, line_distance(a, b, pts[i])))
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .unwrap_or((0, 0.0));
    if d <= eps {
        return vec![a, b];
    }
    let mut left = simplify_open(&pts[..=i], eps);
    left.pop();
    left.extend(simplify_open(&pts[i..], eps));
    left
}

fn line_distance(a: Point, b: Point, p: Point) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if len < f32::EPSILON {
        return dist(a, p);
    }
    ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / len
}

fn dist(a: Point, b: Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 640×360 picture: dark grey background with filled boxes (x0, y0, x1, y1, colour).
    fn picture(boxes: &[(u32, u32, u32, u32, [u8; 3])]) -> Vec<u8> {
        let (w, h) = (640u32, 360u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let c = boxes
                    .iter()
                    .rev()
                    .find(|b| x >= b.0 && x < b.2 && y >= b.1 && y < b.3)
                    .map_or([30, 30, 34], |b| b.4);
                let i = ((y * w + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        px
    }

    const BOXES: [(u32, u32, u32, u32, [u8; 3]); 3] =
        [(40, 60, 200, 300, [230, 230, 230]), (260, 120, 380, 240, [200, 60, 50]), (440, 40, 600, 320, [60, 90, 210])];

    /// Each detected surface is a near rectangle matching one box (in 0..1 picture units).
    fn assert_boxes(found: &[Vec<Point>], boxes: &[(u32, u32, u32, u32, [u8; 3])]) {
        assert_eq!(found.len(), boxes.len(), "{found:?}");
        for b in boxes {
            let want = [b.0 as f32 / 640.0, b.1 as f32 / 360.0, b.2 as f32 / 640.0, b.3 as f32 / 360.0];
            let hit = found.iter().any(|poly| {
                let xs = poly.iter().map(|p| p[0]);
                let ys = poly.iter().map(|p| p[1]);
                let got = [
                    xs.clone().fold(1.0f32, f32::min),
                    ys.clone().fold(1.0f32, f32::min),
                    xs.fold(0.0f32, f32::max),
                    ys.fold(0.0f32, f32::max),
                ];
                got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.02) && poly.len() <= 8
            });
            assert!(hit, "no surface for {b:?} in {found:?}");
        }
    }

    #[test]
    fn edges_find_the_boxes() {
        let px = picture(&BOXES);
        assert_boxes(&detect(&px, 640, 360, &Settings::default()), &BOXES);
    }

    #[test]
    fn colour_finds_the_boxes() {
        let px = picture(&BOXES);
        let st = Settings { method: Method::Colour, sensitivity: 0.34, ..Settings::default() };
        assert_boxes(&detect(&px, 640, 360, &st), &BOXES);
    }

    #[test]
    fn brightness_finds_lit_boxes_and_drops_specks() {
        let lit = [(40, 60, 200, 300, [230, 230, 230]), (440, 40, 600, 320, [210, 210, 200])];
        let mut boxes = lit.to_vec();
        boxes.push((300, 150, 306, 156, [255, 255, 255])); // A speck.
        let px = picture(&boxes);
        let st = Settings { method: Method::Brightness, ..Settings::default() };
        assert_boxes(&detect(&px, 640, 360, &st), &lit);
    }

    #[test]
    fn simplify_keeps_corners_only() {
        let px = picture(&BOXES[..1]);
        let rough = detect(&px, 640, 360, &Settings { simplify: 0.0, ..Settings::default() });
        let smooth = detect(&px, 640, 360, &Settings { simplify: 1.0, ..Settings::default() });
        assert_eq!(smooth[0].len(), 4, "{:?}", smooth[0]);
        assert!(rough[0].len() >= smooth[0].len());
    }

    #[test]
    fn empty_and_flat_pictures_find_nothing() {
        assert!(detect(&[], 0, 0, &Settings::default()).is_empty());
        let px = picture(&[]);
        for m in 0..3 {
            let st = Settings { method: Method::from_index(m), ..Settings::default() };
            assert!(detect(&px, 640, 360, &st).is_empty(), "{:?}", st.method);
        }
    }
}
