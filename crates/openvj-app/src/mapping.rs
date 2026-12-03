//! The output mapping the output window shows: saved per machine, like Resolume's Advanced Output,
//! not in the composition, so a show file opens with the venue's mapping.

use std::path::{Path, PathBuf};

use openvj_core::{
    Contour, DeviceKind, Guide, GuideSource, Mask, OutputDevice, OutputSetup, Point, PointMode, ScreenLayer, Slice,
    Warp, rect_quad,
};

pub struct Mapping {
    /// `None`: no mapping, the output window shows the whole composition.
    pub setup: Option<OutputSetup>,
    /// The displays connected now, in the order the system lists them.
    pub monitors: Vec<Monitor>,
    pub test_card: bool,
    /// Draw slice outlines on the output while the mapping window is open.
    pub outlines: bool,
    /// Drags snap to the canvas and other layers, and shared points stay welded.
    pub snap: bool,
    pub editor: Editor,
    /// Detect surfaces, while its panel is open: the settings and the outlines found (screen pixels).
    pub detect: Option<Detect>,
}

/// The Detect surfaces panel.
#[derive(Debug, Clone, Default)]
pub struct Detect {
    pub settings: crate::mapping_detect::Settings,
    pub found: Vec<Vec<Point>>,
}

impl Default for Mapping {
    fn default() -> Self {
        Self {
            setup: None,
            monitors: Vec::new(),
            test_card: false,
            outlines: true,
            snap: true,
            editor: Editor::default(),
            detect: None,
        }
    }
}

impl Mapping {
    /// The mapping saved on this machine, if any.
    pub fn load() -> Self {
        let setup = settings_file().and_then(|p| std::fs::read(p).ok()).and_then(|b| {
            serde_json::from_slice::<OutputSetup>(&b)
                .inspect_err(|e| eprintln!("openVJ: ignoring the saved output mapping: {e}"))
                .ok()
        });
        Self { setup, ..Self::default() }
    }

    /// Imports a Resolume Advanced Output preset and saves it. Returns a status line.
    pub fn import(&mut self, path: &Path) -> Result<String, String> {
        let imported = openvj_resolume::import_output_file(path)?;
        for note in &imported.notes {
            eprintln!("openVJ: output mapping: {note}");
        }
        let msg = format!("Mapping \"{}\" imported: {}.", imported.setup.name, summary(&imported.setup));
        self.setup = Some(imported.setup);
        self.editor = Editor { stage: self.editor.stage, ..Editor::default() };
        self.save();
        Ok(msg)
    }

    /// Back to no mapping.
    pub fn clear(&mut self) {
        self.setup = None;
        self.test_card = false;
        self.editor = Editor { stage: self.editor.stage, ..Editor::default() };
        self.save();
    }

    /// One line for the settings page.
    pub fn status(&self) -> String {
        match &self.setup {
            None => "None: the output window shows the whole composition.".into(),
            Some(s) => format!("{}: {}.", if s.name.is_empty() { "Mapping" } else { &s.name }, summary(s)),
        }
    }

    /// Writes the setup to openVJ's settings folder.
    pub fn save(&self) {
        let Some(path) = settings_file() else { return };
        let result = match &self.setup {
            None => std::fs::remove_file(&path).or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            }),
            Some(setup) => path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| std::fs::write(&path, serde_json::to_vec_pretty(setup).unwrap_or_default())),
        };
        if let Err(e) = result {
            eprintln!("openVJ: could not save the output mapping to {}: {e}", path.display());
        }
    }
}

fn summary(s: &OutputSetup) -> String {
    let screens = s.screens.len();
    let (mut slices, mut masks) = (0, 0);
    for layer in s.screens.iter().flat_map(|sc| &sc.layers) {
        match layer {
            ScreenLayer::Slice(_) => slices += 1,
            ScreenLayer::Mask(_) => masks += 1,
        }
    }
    let n = |k: usize, one: &str| format!("{k} {one}{}", if k == 1 { "" } else { "s" });
    format!("{}, {}, {}", n(screens, "screen"), n(slices, "slice"), n(masks, "mask"))
}

/// `output-mapping.json` in openVJ's settings folder.
fn settings_file() -> Option<PathBuf> {
    Some(crate::prefs::settings_dir()?.join("output-mapping.json"))
}

/// A display connected to the computer.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub size: [u32; 2],
}

/// The connected display a screen goes to: the one with its device's name, or for Resolume's
/// "Display N" names, the Nth display. `None` for virtual screens and missing displays.
pub fn find_monitor(device: &OutputDevice, monitors: &[Monitor]) -> Option<usize> {
    if device.kind != DeviceKind::Display {
        return None;
    }
    monitors.iter().position(|m| m.name == device.name).or_else(|| {
        let n: usize = device.name.strip_prefix("Display ")?.trim().parse().ok()?;
        (1..=monitors.len()).contains(&n).then(|| n - 1)
    })
}

// ---------------------------------------------------------------- editing

/// The mapping window's two stages, as in Resolume's Advanced Output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    /// What each slice takes from the composition.
    Input,
    /// Where each slice goes on the screen.
    #[default]
    Output,
}

/// The most points of other layers one point can carry along (see [`Editor::press`]).
const MAX_WELDS: usize = 8;

/// Points of other layers this close to the grabbed point (in canvas pixels) are welded to it.
const WELD_DISTANCE: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// Dragging point `i` of the selected layer, carrying `welds` (layer, point) along.
    /// `snap`: how close a target pulls the point, or `None` to move freely.
    Corner { i: usize, welds: [Option<(usize, usize)>; MAX_WELDS], snap: Option<f32> },
    /// Moving the whole selected layer: the press point and the offset applied so far.
    Move { start: Point, applied: Point, snap: Option<f32> },
}

/// What dragged points snap to: canvas edges and centre lines, and other layers' points and edges.
#[derive(Debug, Default)]
struct Targets {
    points: Vec<Point>,
    segments: Vec<(Point, Point)>,
    xs: Vec<f32>,
    ys: Vec<f32>,
}

impl Targets {
    /// Where a point dragged to `p` lands: on a point within `reach`, else on an edge, else on
    /// a canvas edge or centre line per axis.
    fn snap(&self, p: Point, reach: f32) -> Point {
        let near = |q: &Point| dist(*q, p);
        if let Some(q) = self.points.iter().filter(|q| near(q) <= reach).min_by(|a, b| near(a).total_cmp(&near(b))) {
            return *q;
        }
        let on_edge = self
            .segments
            .iter()
            .map(|&(a, b)| closest_on_segment(a, b, p))
            .filter(|q| near(q) <= reach)
            .min_by(|a, b| near(a).total_cmp(&near(b)));
        if let Some(q) = on_edge {
            return q;
        }
        let axis = |lines: &[f32], v: f32| {
            lines
                .iter()
                .copied()
                .filter(|l| (l - v).abs() <= reach)
                .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
        };
        [axis(&self.xs, p[0]).unwrap_or(p[0]), axis(&self.ys, p[1]).unwrap_or(p[1])]
    }

    /// The offset that best lines up any of `moved` with a target, per axis, within `reach`:
    /// how a whole slice or mask snaps while it is moved.
    fn snap_offset(&self, moved: &[Point], reach: f32) -> Point {
        let best = |axis: usize, lines: &[f32]| {
            let targets: Vec<f32> = lines.iter().copied().chain(self.points.iter().map(|q| q[axis])).collect();
            moved
                .iter()
                .flat_map(|m| targets.iter().map(move |t| t - m[axis]))
                .filter(|d| d.abs() <= reach)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                .unwrap_or(0.0)
        };
        [best(0, &self.xs), best(1, &self.ys)]
    }
}

fn closest_on_segment(a: Point, b: Point, p: Point) -> Point {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    if len2 <= f32::EPSILON {
        return a;
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0);
    [a[0] + t * dx, a[1] + t * dy]
}

/// What the mapping window is editing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Editor {
    pub stage: Stage,
    /// Index into the setup's screens.
    pub screen: usize,
    /// Index into the screen's layers; `None` edits the screen itself.
    pub selected: Option<usize>,
    /// The corner the arrow keys move, 0 to 3 clockwise from top left.
    pub corner: usize,
    drag: Option<Drag>,
}

pub const CORNER_NAMES: [&str; 4] = ["Top left", "Top right", "Bottom right", "Bottom left"];

/// The colour controls of a slice, then Opacity for a screen, as in Resolume.
pub const COLOR_NAMES: [&str; 6] = ["Brightness", "Contrast", "Red", "Green", "Blue", "Opacity"];

/// The setup's soft-edge controls, as in Resolume's Soft Edge settings: name and range.
pub const SOFT_EDGE: [(&str, f32, f32); 6] = [
    ("Power", 0.1, 7.0),
    ("Luminance", 0.0, 1.0),
    ("Gamma", 0.0, 1.0),
    ("Gamma red", 1.0, 3.0),
    ("Gamma green", 1.0, 3.0),
    ("Gamma blue", 1.0, 3.0),
];

fn soft_edge_values(setup: &OutputSetup) -> [f32; 6] {
    let [r, g, b] = setup.soft_edge_gamma_rgb;
    [setup.soft_edge_power, setup.soft_edge_luminance, setup.soft_edge_gamma, r, g, b]
}

/// The soft-edge controls as bars: (name, bar position 0 to 1, text).
pub fn soft_edge_bars(setup: &OutputSetup) -> Vec<(&'static str, f32, String)> {
    SOFT_EDGE
        .iter()
        .zip(soft_edge_values(setup))
        .map(|(&(name, lo, hi), v)| (name, ((v - lo) / (hi - lo)).clamp(0.0, 1.0), format!("{v:.2}")))
        .collect()
}

/// Colour controls as bars: (name, bar position 0 to 1, text). `opacity` adds Opacity.
pub fn color_bars(trim: &openvj_core::ColorTrim, opacity: Option<f32>) -> Vec<(&'static str, f32, String)> {
    let offset = |v: f32| ((v + 1.0) / 2.0, format!("{:+.0}%", v * 100.0));
    let mut bars: Vec<_> = [trim.brightness, trim.contrast, trim.red, trim.green, trim.blue]
        .into_iter()
        .zip(COLOR_NAMES)
        .map(|(v, n)| {
            let (bar, text) = offset(v);
            (n, bar, text)
        })
        .collect();
    if let Some(o) = opacity {
        bars.push((COLOR_NAMES[5], o, format!("{:.0}%", o * 100.0)));
    }
    bars
}

impl Editor {
    /// The same editor looking at another stage.
    pub fn at_stage(self, stage: Stage) -> Self {
        Self { stage, ..self }
    }

    /// The points the selected layer shows as handles at this stage: a slice's four corners
    /// (then, on the output stage, its warp grid points), or a screen mask's outline points
    /// (output stage only).
    pub fn points(&self, layer: &ScreenLayer) -> Vec<Point> {
        match (layer, self.stage) {
            (ScreenLayer::Slice(s), Stage::Input) => s.input.to_vec(),
            (ScreenLayer::Slice(s), Stage::Output) => {
                let mut pts = s.warp.dst.to_vec();
                pts.extend(grid_handles(&s.warp).filter_map(|g| s.warp.screen_point(g)));
                pts
            }
            (ScreenLayer::Mask(m), Stage::Output) => m.contours.first().map(|c| c.points.clone()).unwrap_or_default(),
            (ScreenLayer::Mask(_), Stage::Input) => Vec::new(),
        }
    }

    /// The selected layer of the screen being edited.
    fn layer_mut<'a>(&self, setup: &'a mut OutputSetup) -> Option<&'a mut ScreenLayer> {
        setup.screens.get_mut(self.screen)?.layers.get_mut(self.selected?)
    }

    /// The selected slice of the screen being edited, if a slice is selected.
    pub fn slice_mut<'a>(&self, setup: &'a mut OutputSetup) -> Option<&'a mut Slice> {
        match self.layer_mut(setup)? {
            ScreenLayer::Slice(s) => Some(s),
            ScreenLayer::Mask(_) => None,
        }
    }

    /// Moves point `i` of the selected layer (numbered as [`Editor::points`] lists them) to `p`.
    fn set_point(&self, setup: &mut OutputSetup, i: usize, p: Point) -> bool {
        self.selected.is_some_and(|layer| self.set_point_at(setup, layer, i, p))
    }

    /// Moves point `i` of layer `layer` of the screen being edited to `p`.
    fn set_point_at(&self, setup: &mut OutputSetup, layer: usize, i: usize, p: Point) -> bool {
        let stage = self.stage;
        let layer = setup.screens.get_mut(self.screen).and_then(|s| s.layers.get_mut(layer));
        match (layer, stage) {
            (Some(ScreenLayer::Slice(s)), Stage::Input) => s.input.get_mut(i).map(|q| *q = p).is_some(),
            (Some(ScreenLayer::Slice(s)), Stage::Output) if i < 4 => {
                s.warp.dst[i] = p;
                true
            }
            (Some(ScreenLayer::Slice(s)), Stage::Output) => {
                let g = grid_handles(&s.warp).nth(i - 4);
                g.is_some_and(|g| s.warp.set_screen_point(g, p))
            }
            (Some(ScreenLayer::Mask(m)), Stage::Output) => {
                m.contours.first_mut().and_then(|c| c.points.get_mut(i)).map(|q| *q = p).is_some()
            }
            _ => false,
        }
    }

    /// Moves the whole selected layer by `d`: on the output stage a slice moves its corner pin,
    /// and its grid moves with it.
    fn shift(&self, setup: &mut OutputSetup, d: Point) -> bool {
        let stage = self.stage;
        let quad = |q: &mut [Point]| q.iter_mut().for_each(|q| *q = [q[0] + d[0], q[1] + d[1]]);
        match (self.layer_mut(setup), stage) {
            (Some(ScreenLayer::Slice(s)), Stage::Input) => quad(&mut s.input),
            (Some(ScreenLayer::Slice(s)), Stage::Output) => quad(&mut s.warp.dst),
            (Some(ScreenLayer::Mask(m)), Stage::Output) => match m.contours.first_mut() {
                Some(c) => quad(&mut c.points),
                None => return false,
            },
            _ => return false,
        }
        true
    }

    fn selected_points(&self, setup: &OutputSetup) -> Vec<Point> {
        self.selected
            .and_then(|i| setup.screens.get(self.screen)?.layers.get(i))
            .map(|l| self.points(l))
            .unwrap_or_default()
    }

    /// The outline of a layer on the canvas at this stage (empty for masks on the input stage).
    pub fn layer_outline(&self, layer: &ScreenLayer) -> Vec<Vec<Point>> {
        match (layer, self.stage) {
            (ScreenLayer::Slice(s), _) => vec![self.outline(s)],
            (ScreenLayer::Mask(m), Stage::Output) => m.contours.iter().map(|c| c.flatten(16)).collect(),
            (ScreenLayer::Mask(_), Stage::Input) => Vec::new(),
        }
    }

    /// The outline of a slice on the canvas at this stage.
    pub fn outline(&self, slice: &Slice) -> Vec<Point> {
        match self.stage {
            Stage::Input => slice.input.to_vec(),
            Stage::Output => {
                const N: u32 = 16;
                let mut pts = Vec::with_capacity(4 * N as usize);
                let t = |i: u32| i as f32 / N as f32;
                pts.extend((0..N).map(|i| slice.warp.map(t(i), 0.0)));
                pts.extend((0..N).map(|i| slice.warp.map(1.0, t(i))));
                pts.extend((0..N).map(|i| slice.warp.map(1.0 - t(i), 1.0)));
                pts.extend((0..N).map(|i| slice.warp.map(0.0, 1.0 - t(i))));
                pts
            }
        }
    }

    /// The size of the canvas at this stage: the composition, or the screen being edited.
    fn canvas(&self, setup: &OutputSetup) -> [f32; 2] {
        match self.stage {
            Stage::Input => setup.composition_size.map(|v| v as f32),
            Stage::Output => {
                setup.screens.get(self.screen).map_or(setup.composition_size, |s| s.size()).map(|v| v as f32)
            }
        }
    }

    /// What a drag snaps to: the canvas edges and centre, and the points and edges of the
    /// enabled layers other than the selected one. Welded points (which move along) and the edges
    /// of their layers are left out, so they don't hold the dragged point in place.
    fn targets(&self, setup: &OutputSetup, welds: &[Option<(usize, usize)>]) -> Targets {
        let [w, h] = self.canvas(setup);
        let mut t = Targets {
            points: vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h], [w / 2.0, h / 2.0]],
            segments: Vec::new(),
            xs: vec![0.0, w / 2.0, w],
            ys: vec![0.0, h / 2.0, h],
        };
        let Some(screen) = setup.screens.get(self.screen) else { return t };
        let welded = |j: usize, k: usize| welds.iter().flatten().any(|&(a, b)| (a, b) == (j, k));
        let weld_layer = |j: usize| welds.iter().flatten().any(|&(a, _)| a == j);
        for (j, layer) in screen.layers.iter().enumerate() {
            if Some(j) == self.selected || !enabled(layer) {
                continue;
            }
            t.points.extend(self.points(layer).into_iter().enumerate().filter(|&(k, _)| !welded(j, k)).map(|(_, q)| q));
            if weld_layer(j) {
                continue;
            }
            for outline in self.layer_outline(layer) {
                let n = outline.len();
                t.segments.extend((0..n).map(|i| (outline[i], outline[(i + 1) % n])));
            }
        }
        t
    }

    /// A press on the canvas at `p` (canvas pixels): grabs a point of the selected layer, or picks
    /// and grabs the topmost layer under the pointer. `reach` is how close counts as on a point.
    /// With `snap`, the drag that follows snaps to the canvas and to other layers (within `reach`),
    /// and a grabbed point carries along the points of other layers that sit on it (welded), as
    /// shared corners do. Returns whether anything changed.
    pub fn press(&mut self, setup: &mut OutputSetup, p: Point, reach: f32, snap: bool) -> bool {
        self.drag = None;
        let snap_reach = snap.then_some(reach);
        let points = self.selected_points(setup);
        // Corners come first in the list, so they win a tie with a grid point under them.
        let nearest = (0..points.len()).min_by(|&a, &b| dist(points[a], p).total_cmp(&dist(points[b], p)));
        if let Some(i) = nearest.filter(|&i| dist(points[i], p) <= reach) {
            let mut welds = [None; MAX_WELDS];
            if snap && let Some(screen) = setup.screens.get(self.screen) {
                let others = screen.layers.iter().enumerate().filter(|&(j, l)| Some(j) != self.selected && enabled(l));
                let grabbed = points[i];
                let found = others.flat_map(|(j, l)| {
                    self.points(l)
                        .into_iter()
                        .enumerate()
                        .filter_map(move |(k, q)| (dist(q, grabbed) <= WELD_DISTANCE).then_some((j, k)))
                });
                for (slot, w) in welds.iter_mut().zip(found) {
                    *slot = Some(w);
                }
            }
            self.corner = i;
            self.drag = Some(Drag::Corner { i, welds, snap: snap_reach });
            return true;
        }
        let Some(screen) = setup.screens.get(self.screen) else { return false };
        let hit = screen.layers.iter().enumerate().rev().find_map(|(i, l)| {
            let outlines = self.layer_outline(l);
            (enabled(l) && outlines.iter().filter(|o| inside(o, p)).count() % 2 == 1).then_some(i)
        });
        if let Some(i) = hit {
            if self.selected != Some(i) {
                self.corner = 0;
            }
            self.selected = Some(i);
            self.drag = Some(Drag::Move { start: p, applied: [0.0, 0.0], snap: snap_reach });
            return true;
        }
        false
    }

    /// The pointer moved to `p` while pressed.
    pub fn drag_to(&mut self, setup: &mut OutputSetup, p: Point) -> bool {
        let Some(drag) = self.drag else { return false };
        match drag {
            Drag::Corner { i, welds, snap } => {
                let p = match snap {
                    Some(reach) => self.targets(setup, &welds).snap(p, reach),
                    None => p,
                };
                let mut changed = self.set_point(setup, i, p);
                for &(j, k) in welds.iter().flatten() {
                    changed |= self.set_point_at(setup, j, k, p);
                }
                changed
            }
            Drag::Move { start, applied, snap } => {
                let mut d = [p[0] - start[0], p[1] - start[1]];
                if let Some(reach) = snap {
                    // Snap the layer's corners (a mask's points) where they would land.
                    let all = self.selected_points(setup);
                    let is_slice = self
                        .selected
                        .and_then(|i| setup.screens.get(self.screen)?.layers.get(i))
                        .is_some_and(|l| matches!(l, ScreenLayer::Slice(_)));
                    let own = if is_slice { &all[..all.len().min(4)] } else { &all[..] };
                    let moved: Vec<Point> =
                        own.iter().map(|q| [q[0] - applied[0] + d[0], q[1] - applied[1] + d[1]]).collect();
                    let off = self.targets(setup, &[]).snap_offset(&moved, reach);
                    d = [d[0] + off[0], d[1] + off[1]];
                }
                self.drag = Some(Drag::Move { start, applied: d, snap });
                self.shift(setup, [d[0] - applied[0], d[1] - applied[1]])
            }
        }
    }

    /// Ends a drag. Returns whether the setup changed and should be saved.
    pub fn release(&mut self) -> bool {
        self.drag.take().is_some()
    }

    /// Moves the current point by `d` pixels.
    pub fn nudge(&mut self, setup: &mut OutputSetup, d: Point) -> bool {
        let Some(q) = self.selected_points(setup).get(self.corner).copied() else { return false };
        self.set_point(setup, self.corner, [q[0] + d[0], q[1] + d[1]])
    }

    /// Types one coordinate (`axis` 0 = x, 1 = y) of a point.
    pub fn set_corner(&mut self, setup: &mut OutputSetup, corner: usize, axis: usize, value: f32) -> bool {
        let Some(mut q) = self.selected_points(setup).get(corner).copied() else { return false };
        q[axis.min(1)] = value;
        self.corner = corner;
        self.set_point(setup, corner, q)
    }

    pub fn next_corner(&mut self, setup: &OutputSetup) {
        let n = self.selected_points(setup).len().max(1);
        self.corner = (self.corner + 1) % n;
    }

    /// Output: back to the un-pinned corners and a flat grid. Input: the whole composition.
    pub fn reset(&mut self, setup: &mut OutputSetup) -> bool {
        let [w, h] = setup.composition_size;
        let stage = self.stage;
        let Some(i) = self.selected else { return false };
        let Some(ScreenLayer::Slice(slice)) = setup.screens.get_mut(self.screen).and_then(|s| s.layers.get_mut(i))
        else {
            return false;
        };
        match stage {
            Stage::Output => slice.warp.reset(),
            Stage::Input => slice.input = rect_quad(0.0, 0.0, w as f32, h as f32),
        }
        true
    }

    /// Sets the selected slice's warp grid to `cols`×`rows` points, keeping its shape.
    pub fn set_grid(&mut self, setup: &mut OutputSetup, cols: u32, rows: u32) -> bool {
        let Some(slice) = self.slice_mut(setup) else { return false };
        let before = (slice.warp.cols, slice.warp.rows);
        slice.warp.resize(cols, rows);
        let changed = before != (slice.warp.cols, slice.warp.rows);
        if changed && self.corner >= 4 {
            self.corner = 0; // The grid point it pointed at may be gone.
        }
        changed
    }

    /// Sets one colour control, from 0 to 1 as its bar shows it: of the selected slice (`slice`),
    /// or of the screen. Controls are [`COLOR_NAMES`] in order; Opacity is screen-only.
    pub fn set_color(&mut self, setup: &mut OutputSetup, slice: bool, control: usize, bar: f32) -> bool {
        let bar = bar.clamp(0.0, 1.0);
        let (trim, opacity) = if slice {
            match self.slice_mut(setup) {
                Some(s) => (&mut s.color, None),
                None => return false,
            }
        } else {
            match setup.screens.get_mut(self.screen) {
                Some(s) => (&mut s.color, Some(&mut s.opacity)),
                None => return false,
            }
        };
        let field = match control {
            0 => &mut trim.brightness,
            1 => &mut trim.contrast,
            2 => &mut trim.red,
            3 => &mut trim.green,
            4 => &mut trim.blue,
            5 => match opacity {
                Some(o) => {
                    *o = bar;
                    return true;
                }
                None => return false,
            },
            _ => return false,
        };
        *field = bar * 2.0 - 1.0;
        true
    }

    /// Turns Soft Edge on or off for the selected slice.
    pub fn toggle_soft_edge(&mut self, setup: &mut OutputSetup) -> bool {
        let Some(slice) = self.slice_mut(setup) else { return false };
        slice.soft_edge = !slice.soft_edge;
        true
    }

    /// Sets one of the setup's soft-edge controls ([`SOFT_EDGE`] order) from its bar, 0 to 1.
    pub fn set_soft_edge(&mut self, setup: &mut OutputSetup, control: usize, bar: f32) -> bool {
        let Some(&(_, lo, hi)) = SOFT_EDGE.get(control) else { return false };
        let v = lo + bar.clamp(0.0, 1.0) * (hi - lo);
        let [r, g, b] = &mut setup.soft_edge_gamma_rgb;
        let field = match control {
            0 => &mut setup.soft_edge_power,
            1 => &mut setup.soft_edge_luminance,
            2 => &mut setup.soft_edge_gamma,
            3 => r,
            4 => g,
            _ => b,
        };
        *field = v;
        true
    }

    /// Switches the selected slice's grid between straight lines and a bezier net.
    pub fn set_point_mode(&mut self, setup: &mut OutputSetup, mode: PointMode) -> bool {
        let Some(slice) = self.slice_mut(setup) else { return false };
        let changed = slice.warp.mode != mode;
        slice.warp.mode = mode;
        changed
    }

    /// Edits screen `i` (its layers, colour and display).
    pub fn pick_screen(&mut self, setup: &OutputSetup, i: usize) -> bool {
        if i >= setup.screens.len() {
            return false;
        }
        if self.screen != i {
            (self.screen, self.selected, self.corner, self.drag) = (i, None, 0, None);
        }
        true
    }

    /// Adds a screen with one slice showing the whole composition, sized like the screen being
    /// edited, and edits it. New screens open in a window until they get a display.
    pub fn add_screen(&mut self, setup: &mut OutputSetup) -> bool {
        let [cw, ch] = setup.composition_size;
        let [w, h] = setup.screens.get(self.screen).map_or([cw, ch], |s| s.size());
        let id = setup.screens.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let n = setup.screens.len() + 1;
        let mut screen = OutputSetup::passthrough(cw, ch).screens.remove(0);
        screen.id = id;
        screen.name = format!("Screen {n}");
        screen.device = OutputDevice {
            kind: DeviceKind::Virtual,
            name: screen.name.clone(),
            id: String::new(),
            width: w,
            height: h,
        };
        if let Some(ScreenLayer::Slice(slice)) = screen.layers.first_mut() {
            *slice = Slice::new(
                1,
                "Slice 1",
                rect_quad(0.0, 0.0, cw as f32, ch as f32),
                rect_quad(0.0, 0.0, w as f32, h as f32),
            );
        }
        setup.screens.push(screen);
        (self.screen, self.selected, self.corner) = (setup.screens.len() - 1, None, 0);
        true
    }

    /// Removes the screen being edited, keeping at least one.
    pub fn remove_screen(&mut self, setup: &mut OutputSetup) -> bool {
        if setup.screens.len() < 2 || self.screen >= setup.screens.len() {
            return false;
        }
        setup.screens.remove(self.screen);
        (self.screen, self.selected, self.corner) = (self.screen.saturating_sub(1), None, 0);
        true
    }

    pub fn rename_screen(&mut self, setup: &mut OutputSetup, name: &str) -> bool {
        let name = name.trim();
        match setup.screens.get_mut(self.screen).filter(|_| !name.is_empty()) {
            Some(s) => {
                s.name = name.into();
                true
            }
            None => false,
        }
    }

    pub fn toggle_screen(&mut self, setup: &mut OutputSetup, i: usize) -> bool {
        match setup.screens.get_mut(i) {
            Some(s) => {
                s.enabled = !s.enabled;
                true
            }
            None => false,
        }
    }

    /// Sends the screen being edited to a display (its size becomes the display's), or back to a
    /// window (`None`), like a Resolume screen's Output Device menu.
    pub fn set_display(&mut self, setup: &mut OutputSetup, display: Option<&Monitor>) -> bool {
        let Some(screen) = setup.screens.get_mut(self.screen) else { return false };
        let device = match display {
            Some(m) => OutputDevice {
                kind: DeviceKind::Display,
                name: m.name.clone(),
                id: String::new(),
                width: m.size[0],
                height: m.size[1],
            },
            None => OutputDevice { kind: DeviceKind::Virtual, name: screen.name.clone(), ..screen.device.clone() },
        };
        let changed = screen.device != device;
        screen.device = device;
        changed
    }

    fn next_id(screen: &openvj_core::Screen) -> u64 {
        screen
            .layers
            .iter()
            .map(|l| match l {
                ScreenLayer::Slice(s) => s.id,
                ScreenLayer::Mask(m) => m.id,
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Adds a slice showing the whole composition over the whole screen, and selects it.
    pub fn add_slice(&mut self, setup: &mut OutputSetup) -> bool {
        let [cw, ch] = setup.composition_size;
        let Some(screen) = setup.screens.get_mut(self.screen) else { return false };
        let id = Self::next_id(screen);
        let n = screen.slices().count() + 1;
        let [sw, sh] = screen.size();
        let slice = Slice::new(
            id,
            format!("Slice {n}"),
            rect_quad(0.0, 0.0, cw as f32, ch as f32),
            rect_quad(0.0, 0.0, sw as f32, sh as f32),
        );
        screen.layers.push(ScreenLayer::Slice(slice));
        self.selected = Some(screen.layers.len() - 1);
        self.corner = 0;
        true
    }

    /// Adds a rectangular mask over the middle of the screen, inverted as Resolume's are by default
    /// (it shows its inside), and selects it on the output stage.
    pub fn add_mask(&mut self, setup: &mut OutputSetup) -> bool {
        let Some(screen) = setup.screens.get_mut(self.screen) else { return false };
        let id = Self::next_id(screen);
        let n = screen.masks().count() + 1;
        let [w, h] = screen.size().map(|v| v as f32);
        let rect = rect_quad(w * 0.25, h * 0.25, w * 0.75, h * 0.75);
        screen.layers.push(ScreenLayer::Mask(Mask {
            id,
            name: format!("Mask {n}"),
            enabled: true,
            invert: true,
            contours: vec![Contour::polygon(rect.to_vec())],
        }));
        self.selected = Some(screen.layers.len() - 1);
        self.stage = Stage::Output;
        self.corner = 0;
        true
    }

    /// Inserts a point halfway between the selected mask's current point and the next one.
    pub fn add_mask_point(&mut self, setup: &mut OutputSetup) -> bool {
        let Some(i) = self.selected else { return false };
        let Some(ScreenLayer::Mask(mask)) = setup.screens.get_mut(self.screen).and_then(|s| s.layers.get_mut(i)) else {
            return false;
        };
        let Some(c) = mask.contours.first_mut() else { return false };
        if c.points.is_empty() {
            return false;
        }
        // Flatten curves to lines so the new point sits on a straight segment.
        let mut points = c.flatten(1);
        let at = self.corner.min(points.len() - 1);
        let (a, b) = (points[at], points[(at + 1) % points.len()]);
        points.insert(at + 1, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
        *c = Contour::polygon(points);
        self.corner = at + 1;
        true
    }

    /// Flips the selected mask between showing its inside (Resolume's Invert, the default) and
    /// hiding it.
    pub fn toggle_invert(&mut self, setup: &mut OutputSetup) -> bool {
        let Some(i) = self.selected else { return false };
        match setup.screens.get_mut(self.screen).and_then(|s| s.layers.get_mut(i)) {
            Some(ScreenLayer::Mask(m)) => {
                m.invert = !m.invert;
                true
            }
            _ => false,
        }
    }

    /// Turns the selected slice or mask on or off.
    pub fn toggle_enabled(&mut self, setup: &mut OutputSetup, i: usize) -> bool {
        match setup.screens.get_mut(self.screen).and_then(|s| s.layers.get_mut(i)) {
            Some(ScreenLayer::Slice(s)) => s.enabled = !s.enabled,
            Some(ScreenLayer::Mask(m)) => m.enabled = !m.enabled,
            None => return false,
        }
        true
    }

    pub fn rename_selected(&mut self, setup: &mut OutputSetup, name: &str) -> bool {
        let name = name.trim();
        let Some(i) = self.selected.filter(|_| !name.is_empty()) else { return false };
        match setup.screens.get_mut(self.screen).and_then(|s| s.layers.get_mut(i)) {
            Some(ScreenLayer::Slice(s)) => s.name = name.into(),
            Some(ScreenLayer::Mask(m)) => m.name = name.into(),
            None => return false,
        }
        true
    }

    /// Moves the selected layer up (-1) or down (+1) the list; later layers draw on top.
    pub fn move_selected(&mut self, setup: &mut OutputSetup, delta: i32) -> bool {
        let (Some(i), Some(screen)) = (self.selected, setup.screens.get_mut(self.screen)) else { return false };
        let j = i as i64 + delta as i64;
        if j < 0 || j as usize >= screen.layers.len() {
            return false;
        }
        screen.layers.swap(i, j as usize);
        self.selected = Some(j as usize);
        true
    }

    pub fn remove_selected(&mut self, setup: &mut OutputSetup) -> bool {
        let (Some(i), Some(screen)) = (self.selected, setup.screens.get_mut(self.screen)) else { return false };
        if i >= screen.layers.len() {
            return false;
        }
        screen.layers.remove(i);
        self.selected = None;
        true
    }
}

impl Editor {
    /// The guide of the screen being edited for this stage.
    pub fn guide<'a>(&self, setup: &'a OutputSetup) -> Option<&'a Guide> {
        let g = &setup.screens.get(self.screen)?.guides;
        Some(match self.stage {
            Stage::Input => &g.input,
            Stage::Output => &g.output,
        })
    }

    fn guide_mut<'a>(&self, setup: &'a mut OutputSetup) -> Option<&'a mut Guide> {
        let g = &mut setup.screens.get_mut(self.screen)?.guides;
        Some(match self.stage {
            Stage::Input => &mut g.input,
            Stage::Output => &mut g.output,
        })
    }

    /// Shows `source` as this stage's guide.
    pub fn set_guide(&mut self, setup: &mut OutputSetup, source: GuideSource) -> bool {
        let Some(g) = self.guide_mut(setup) else { return false };
        let changed = g.source != source;
        g.source = source;
        changed
    }

    pub fn set_guide_opacity(&mut self, setup: &mut OutputSetup, opacity: f32) -> bool {
        let Some(g) = self.guide_mut(setup) else { return false };
        g.opacity = opacity.clamp(0.0, 1.0);
        true
    }

    /// Adds one mask per outline (screen pixels), named Surface 1, 2…, each showing its inside
    /// (Resolume's Invert), so together they show the content only on the surfaces. Returns how
    /// many were added; the first becomes the selection.
    pub fn add_surface_masks(&mut self, setup: &mut OutputSetup, outlines: &[Vec<Point>]) -> usize {
        let Some(screen) = setup.screens.get_mut(self.screen) else { return 0 };
        let id = Self::next_id(screen);
        let n = screen.masks().filter(|m| m.name.starts_with("Surface ")).count();
        let first = screen.layers.len();
        let shapes = outlines.iter().filter(|o| o.len() >= 3);
        for (k, o) in (0u64..).zip(shapes) {
            screen.layers.push(ScreenLayer::Mask(Mask {
                id: id + k,
                name: format!("Surface {}", n as u64 + k + 1),
                enabled: true,
                invert: true,
                contours: vec![Contour::polygon(o.clone())],
            }));
        }
        let added = screen.layers.len() - first;
        if added > 0 {
            (self.selected, self.corner, self.stage) = (Some(first), 0, Stage::Output);
        }
        added
    }
}

/// The warp grid points the editor shows as handles: all but the four corners, which the corner
/// pin moves. Handle `4 + k` is the `k`th of these.
pub fn grid_handles(warp: &Warp) -> impl Iterator<Item = usize> + '_ {
    (0..warp.points.len()).filter(|&i| !warp.is_corner(i))
}

/// The inner lines of a slice's warp grid on the screen, as open polylines: one per grid row and
/// column between the edges.
pub fn grid_lines(warp: &Warp) -> Vec<Vec<Point>> {
    const N: u32 = 24;
    let (cols, rows) = (warp.cols.max(2), warp.rows.max(2));
    let t = |i: u32| i as f32 / N as f32;
    let mut lines = Vec::new();
    for r in 1..rows - 1 {
        let v = r as f32 / (rows - 1) as f32;
        lines.push((0..=N).map(|i| warp.map(t(i), v)).collect());
    }
    for c in 1..cols - 1 {
        let u = c as f32 / (cols - 1) as f32;
        lines.push((0..=N).map(|i| warp.map(u, t(i))).collect());
    }
    lines
}

/// SVG path commands for open polylines.
pub fn polyline_commands(lines: &[Vec<Point>]) -> String {
    let mut s = String::new();
    for line in lines {
        for (i, p) in line.iter().enumerate() {
            s.push_str(if i == 0 { " M " } else { " L " });
            s.push_str(&format!("{:.1} {:.1}", p[0], p[1]));
        }
    }
    s.trim_start().to_owned()
}

fn enabled(layer: &ScreenLayer) -> bool {
    match layer {
        ScreenLayer::Slice(s) => s.enabled,
        ScreenLayer::Mask(m) => m.enabled,
    }
}

fn dist(a: Point, b: Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Even-odd point in polygon.
fn inside(poly: &[Point], p: Point) -> bool {
    let mut inside = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// SVG path commands for a closed polygon.
pub fn path_commands(poly: &[Point]) -> String {
    let mut s = String::new();
    for (i, p) in poly.iter().enumerate() {
        s.push_str(if i == 0 { "M " } else { " L " });
        s.push_str(&format!("{:.1} {:.1}", p[0], p[1]));
    }
    if !poly.is_empty() {
        s.push_str(" Z");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use openvj_core::Quad;

    fn setup() -> OutputSetup {
        OutputSetup::passthrough(1920, 1080)
    }

    fn dst(s: &OutputSetup) -> Quad {
        match &s.screens[0].layers[0] {
            ScreenLayer::Slice(sl) => sl.warp.dst,
            _ => unreachable!(),
        }
    }

    #[test]
    fn drag_a_corner_to_pin_it() {
        let mut s = setup();
        let mut e = Editor::default();
        // A press inside picks the slice; a second press on its corner grabs the corner.
        assert!(e.press(&mut s, [900.0, 500.0], 20.0, false));
        assert_eq!(e.selected, Some(0));
        e.release();
        assert!(e.press(&mut s, [1915.0, 6.0], 20.0, false));
        assert_eq!(e.corner, 1);
        e.drag_to(&mut s, [1700.0, 120.0]);
        assert!(e.release());
        assert_eq!(dst(&s)[1], [1700.0, 120.0]);
        // The warp now maps the slice's top right there.
        let ScreenLayer::Slice(sl) = &s.screens[0].layers[0] else { unreachable!() };
        let p = sl.warp.map(1.0, 0.0);
        assert!((p[0] - 1700.0).abs() < 0.1 && (p[1] - 120.0).abs() < 0.1);
    }

    #[test]
    fn nudge_type_and_reset() {
        let mut s = setup();
        let mut e = Editor { selected: Some(0), ..Default::default() };
        e.next_corner(&s);
        e.next_corner(&s);
        e.nudge(&mut s, [-10.0, 0.0]);
        assert_eq!(dst(&s)[2], [1910.0, 1080.0]);
        e.set_corner(&mut s, 3, 1, 900.0);
        assert_eq!(dst(&s)[3], [0.0, 900.0]);
        e.reset(&mut s);
        assert_eq!(dst(&s), rect_quad(0.0, 0.0, 1920.0, 1080.0));
    }

    #[test]
    fn move_an_input_rectangle() {
        let mut s = setup();
        let mut e = Editor { stage: Stage::Input, selected: Some(0), ..Default::default() };
        e.reset(&mut s);
        // Drag from the middle: the whole input moves.
        assert!(e.press(&mut s, [960.0, 540.0], 20.0, false));
        e.drag_to(&mut s, [1060.0, 540.0]);
        e.release();
        let ScreenLayer::Slice(sl) = &s.screens[0].layers[0] else { unreachable!() };
        assert_eq!(sl.input[0], [100.0, 0.0]);
        assert_eq!(sl.warp.dst, rect_quad(0.0, 0.0, 1920.0, 1080.0), "output untouched");
    }

    #[test]
    fn add_and_remove_slices() {
        let mut s = setup();
        let mut e = Editor::default();
        e.add_slice(&mut s);
        assert_eq!(e.selected, Some(1));
        assert_eq!(s.screens[0].slices().count(), 2);
        assert_eq!(s.screens[0].slices().nth(1).unwrap().name, "Slice 2");
        e.remove_selected(&mut s);
        assert_eq!(s.screens[0].slices().count(), 1);
        assert_eq!(e.selected, None);
    }

    #[test]
    fn edit_a_mask() {
        let mut s = setup();
        let mut e = Editor::default();
        assert!(e.add_mask(&mut s));
        assert_eq!(e.selected, Some(1));
        let screen = &s.screens[0];
        assert!(screen.shows([960.0, 540.0]) && !screen.shows([10.0, 10.0]), "inverted: shows its inside");
        // Drag its top-left point to the screen corner.
        assert!(e.press(&mut s, [482.0, 272.0], 20.0, false));
        e.drag_to(&mut s, [0.0, 0.0]);
        e.release();
        assert!(s.screens[0].shows([100.0, 100.0]));
        // Add a point after it, then invert: the mask now hides its inside.
        assert!(e.add_mask_point(&mut s));
        let ScreenLayer::Mask(m) = &s.screens[0].layers[1] else { unreachable!() };
        assert_eq!(m.contours[0].points.len(), 5);
        assert_eq!(m.contours[0].points[1], [720.0, 135.0]);
        e.toggle_invert(&mut s);
        assert!(!s.screens[0].shows([960.0, 540.0]) && s.screens[0].shows([1900.0, 1060.0]));
        e.toggle_enabled(&mut s, 1);
        assert!(s.screens[0].shows([960.0, 540.0]));
    }

    #[test]
    fn rename_and_reorder() {
        let mut s = setup();
        let mut e = Editor::default();
        e.add_mask(&mut s);
        assert!(e.rename_selected(&mut s, " Door "));
        assert!(e.move_selected(&mut s, -1));
        assert_eq!(e.selected, Some(0));
        let ScreenLayer::Mask(m) = &s.screens[0].layers[0] else { panic!("mask moved first") };
        assert_eq!(m.name, "Door");
        assert!(!e.move_selected(&mut s, -1));
    }

    #[test]
    fn bend_a_slice_with_its_grid() {
        let mut s = setup();
        let mut e = Editor { selected: Some(0), ..Default::default() };
        assert!(e.set_grid(&mut s, 3, 3));
        assert!(!e.set_grid(&mut s, 3, 3), "same size: nothing to do");
        let slice = |s: &OutputSetup| match &s.screens[0].layers[0] {
            ScreenLayer::Slice(sl) => sl.clone(),
            _ => unreachable!(),
        };
        // 4 corners + 5 grid points (a 3×3 grid without its corners).
        let pts = e.points(&s.screens[0].layers[0]);
        assert_eq!(pts.len(), 9);
        // Grab the middle grid point and pull it right: the middle of the slice follows.
        assert!(e.press(&mut s, [960.0, 540.0], 20.0, false));
        assert_eq!(e.corner, 4 + 2, "middle point of the grid");
        e.drag_to(&mut s, [1060.0, 540.0]);
        assert!(e.release());
        let mid = slice(&s).warp.map(0.5, 0.5);
        assert!((mid[0] - 1060.0).abs() < 0.1, "{mid:?}");
        // Nudging and typing work on grid points too.
        e.nudge(&mut s, [0.0, 10.0]);
        e.set_corner(&mut s, 6, 0, 1000.0);
        let mid = slice(&s).warp.map(0.5, 0.5);
        assert!((mid[0] - 1000.0).abs() < 0.1 && (mid[1] - 550.0).abs() < 0.1, "{mid:?}");
        // Moving the corner pin carries the grid with it.
        e.press(&mut s, [5.0, 5.0], 20.0, false);
        e.drag_to(&mut s, [100.0, 0.0]);
        e.release();
        assert!(slice(&s).warp.map(0.5, 0.5)[0] > 1000.0);
        // Bezier mode keeps the points; reset flattens the grid and keeps its size and mode.
        assert!(e.set_point_mode(&mut s, PointMode::Bezier));
        e.reset(&mut s);
        let w = slice(&s).warp;
        assert!(w.is_identity() && w.cols == 3 && w.mode == PointMode::Bezier);
    }

    #[test]
    fn colour_bars_set_screen_and_slice() {
        let mut s = setup();
        let mut e = Editor::default();
        // No slice selected: the screen's controls, with Opacity.
        assert!(!e.set_color(&mut s, true, 0, 1.0));
        assert!(e.set_color(&mut s, false, 4, 0.25));
        assert!(e.set_color(&mut s, false, 5, 0.5));
        assert_eq!((s.screens[0].color.blue, s.screens[0].opacity), (-0.5, 0.5));
        e.selected = Some(0);
        assert!(e.set_color(&mut s, true, 0, 0.75));
        assert!(!e.set_color(&mut s, true, 5, 0.0), "slices have no opacity");
        let ScreenLayer::Slice(sl) = &s.screens[0].layers[0] else { unreachable!() };
        assert_eq!(sl.color.brightness, 0.5);
        let bars = color_bars(&sl.color, None);
        assert_eq!(bars.len(), 5);
        assert_eq!((bars[0].1, bars[0].2.as_str()), (0.75, "+50%"));
    }

    #[test]
    fn screens_and_displays() {
        let mut s = setup();
        let mut e = Editor { selected: Some(0), ..Default::default() };
        assert!(!e.remove_screen(&mut s), "keeps one screen");
        assert!(e.add_screen(&mut s));
        assert_eq!((e.screen, e.selected, s.screens.len()), (1, None, 2));
        assert_eq!(s.screens[1].name, "Screen 2");
        assert_eq!(s.screens[1].slices().count(), 1);
        // Edits go to the screen being edited.
        e.selected = Some(0);
        e.set_corner(&mut s, 0, 0, 50.0);
        assert_eq!(dst(&s)[0], [0.0, 0.0], "screen 1 untouched");
        let monitors = [
            Monitor { name: "Built-in".into(), size: [3024, 1964] },
            Monitor { name: "BenQ".into(), size: [1280, 800] },
        ];
        assert!(e.set_display(&mut s, Some(&monitors[1])));
        assert_eq!(s.screens[1].size(), [1280, 800]);
        assert_eq!(find_monitor(&s.screens[1].device, &monitors), Some(1));
        // Resolume's numbered display names find the Nth display.
        let resolume = OutputDevice {
            kind: DeviceKind::Display,
            name: "Display 2".into(),
            id: String::new(),
            width: 1920,
            height: 1080,
        };
        assert_eq!(find_monitor(&resolume, &monitors), Some(1));
        assert_eq!(find_monitor(&OutputDevice { name: "Display 3".into(), ..resolume.clone() }, &monitors), None);
        assert!(e.set_display(&mut s, None));
        assert_eq!(find_monitor(&s.screens[1].device, &monitors), None);
        assert!(e.rename_screen(&mut s, "Left"));
        assert!(e.toggle_screen(&mut s, 1) && !s.screens[1].enabled);
        assert!(e.remove_screen(&mut s));
        assert_eq!((e.screen, s.screens.len()), (0, 1));
    }

    #[test]
    fn soft_edge_controls() {
        let mut s = setup();
        let mut e = Editor { selected: Some(0), ..Default::default() };
        assert!(e.toggle_soft_edge(&mut s));
        let ScreenLayer::Slice(sl) = &s.screens[0].layers[0] else { unreachable!() };
        assert!(sl.soft_edge);
        assert!(e.set_soft_edge(&mut s, 1, 0.25));
        assert!(e.set_soft_edge(&mut s, 5, 1.0));
        assert_eq!((s.soft_edge_luminance, s.soft_edge_gamma_rgb[2]), (0.25, 3.0));
        let bars = soft_edge_bars(&s);
        assert_eq!((bars[1].1, bars[5].2.as_str()), (0.25, "3.00"));
        assert!(!e.set_soft_edge(&mut s, 6, 0.0));
    }

    /// Two slices side by side: left 0..900, right 1000..1920, full height.
    fn two_slices() -> (OutputSetup, Editor) {
        let mut s = setup();
        let mut e = Editor::default();
        e.add_slice(&mut s);
        e.selected = Some(0);
        e.set_corner(&mut s, 1, 0, 900.0);
        e.set_corner(&mut s, 2, 0, 900.0);
        e.selected = Some(1);
        e.set_corner(&mut s, 0, 0, 1000.0);
        e.set_corner(&mut s, 3, 0, 1000.0);
        (s, e)
    }

    fn corners(s: &OutputSetup, layer: usize) -> Quad {
        match &s.screens[0].layers[layer] {
            ScreenLayer::Slice(sl) => sl.warp.dst,
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_dragged_corner_snaps_to_points_edges_and_the_centre() {
        let (mut s, mut e) = two_slices();
        e.selected = Some(0);
        // Near the right slice's top-left corner: lands exactly on it.
        assert!(e.press(&mut s, [900.0, 0.0], 20.0, true));
        e.drag_to(&mut s, [990.0, 8.0]);
        assert_eq!(corners(&s, 0)[1], [1000.0, 0.0]);
        // Near the right slice's left edge, away from its corners: lands on the edge.
        e.drag_to(&mut s, [1012.0, 300.0]);
        assert_eq!(corners(&s, 0)[1], [1000.0, 300.0]);
        // Near the screen's centre lines: snaps per axis.
        e.drag_to(&mut s, [700.0, 530.0]);
        assert_eq!(corners(&s, 0)[1], [700.0, 540.0]);
        e.release();
        // Without snapping it goes where the pointer is.
        assert!(e.press(&mut s, [700.0, 540.0], 20.0, false));
        e.drag_to(&mut s, [990.0, 8.0]);
        assert_eq!(corners(&s, 0)[1], [990.0, 8.0]);
    }

    #[test]
    fn shared_corners_move_together_until_ctrl() {
        let (mut s, mut e) = two_slices();
        e.selected = Some(0);
        // Glue the left slice's top-right corner onto the right slice's top-left.
        e.press(&mut s, [900.0, 0.0], 20.0, true);
        e.drag_to(&mut s, [995.0, 3.0]);
        e.release();
        assert_eq!(corners(&s, 0)[1], corners(&s, 1)[0]);
        // Dragging the shared corner moves both slices.
        assert!(e.press(&mut s, [1000.0, 0.0], 20.0, true));
        e.drag_to(&mut s, [930.0, 100.0]);
        e.release();
        assert_eq!((corners(&s, 0)[1], corners(&s, 1)[0]), ([930.0, 100.0], [930.0, 100.0]));
        assert_eq!(corners(&s, 1)[1], [1920.0, 0.0], "only the shared corner moves");
        // Ctrl (no snapping) pulls them apart.
        assert!(e.press(&mut s, [930.0, 100.0], 20.0, false));
        e.drag_to(&mut s, [900.0, 0.0]);
        e.release();
        assert_eq!((corners(&s, 0)[1], corners(&s, 1)[0]), ([900.0, 0.0], [930.0, 100.0]));
    }

    #[test]
    fn a_moved_mask_snaps_its_edges() {
        let mut s = setup();
        let mut e = Editor::default();
        e.add_mask(&mut s); // 480..1440 × 270..810
        // Drag it left so its left edge comes within reach of the screen's edge.
        assert!(e.press(&mut s, [960.0, 540.0], 20.0, true));
        e.drag_to(&mut s, [490.0, 540.0]);
        e.release();
        let ScreenLayer::Mask(m) = &s.screens[0].layers[1] else { unreachable!() };
        assert_eq!(m.contours[0].points[0], [0.0, 270.0], "left edge on the screen edge");
    }

    #[test]
    fn guides_per_stage_and_surface_masks() {
        let mut s = setup();
        let mut e = Editor::default();
        let photo = GuideSource::Image { path: "/venue.jpg".into() };
        assert!(e.set_guide(&mut s, photo.clone()));
        assert!(!e.set_guide(&mut s, photo.clone()), "same source: nothing to do");
        e.set_guide_opacity(&mut s, 1.5);
        assert_eq!(s.screens[0].guides.output, Guide { source: photo, opacity: 1.0 });
        assert_eq!(e.at_stage(Stage::Input).guide(&s).unwrap().source, GuideSource::None);

        let tri = vec![[100.0, 100.0], [300.0, 100.0], [200.0, 300.0]];
        let sq = vec![[1000.0, 500.0], [1200.0, 500.0], [1200.0, 700.0], [1000.0, 700.0]];
        assert_eq!(e.add_surface_masks(&mut s, &[tri, sq, vec![[0.0, 0.0]]]), 2);
        assert_eq!(e.selected, Some(1));
        let screen = &s.screens[0];
        let names: Vec<_> = screen.masks().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Surface 1", "Surface 2"]);
        assert!(screen.shows([200.0, 150.0]) && screen.shows([1100.0, 600.0]) && !screen.shows([600.0, 600.0]));
    }

    #[test]
    fn path_commands_close_the_outline() {
        assert_eq!(path_commands(&[[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]]), "M 0.0 0.0 L 10.0 0.0 L 10.0 5.0 Z");
    }
}
