//! Colour pools on the Composition tab (ui/pools.slint): switching the active pool and
//! editing its colours and weights. See openspec/specs/colour-pools.

use std::path::Path;

use openvj_core::{ColourPool, POOL_MAX_COLOURS, POOL_MAX_WEIGHT, POOL_MIN_COLOURS};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::{App, fixed_row};
use crate::{MainWindow, ParamData, PoolSwatch, Pools};

/// Longest side, in pixels, an image is scaled to before its colours are picked.
const SAMPLE_SIDE: u32 = 96;

impl App {
    /// Makes another pool active by its place in the list.
    pub fn pool_pick(&mut self, index: usize) {
        self.comp.colours.set_active(index);
    }

    /// Makes the next (1) or previous (−1) pool active. Also the MIDI, keyboard and OSC
    /// targets.
    pub fn pool_step(&mut self, delta: i32) {
        self.comp.colours.step(delta);
        self.set_status(format!("Colour pool: {}", self.comp.colours.active().name));
    }

    pub fn pool_renamed(&mut self, name: &str) {
        self.comp.colours.rename_active(name);
    }

    /// A row of the swatch editor: 0 hue, 1 saturation, 2 brightness, 3 weight.
    pub fn pool_set(&mut self, swatch: usize, row: usize, v: f32) {
        let at = (self.comp.colours.active, swatch);
        let kept = self.pool_hsv.filter(|(place, _)| *place == at).map(|(_, hsv)| hsv);
        let Some(c) = self.comp.colours.active_mut().colours.get_mut(swatch) else { return };
        let v = v.clamp(0.0, 1.0);
        if row == 3 {
            c.weight = weight_of(v);
            return;
        }
        // A grey has no hue and black no saturation to keep: without the kept values,
        // dragging Brightness to zero and back would lose the colour.
        let mut hsv = kept.unwrap_or_else(|| c.hsv());
        if let Some(slot) = hsv.get_mut(row) {
            *slot = v;
        }
        c.set_hsv(hsv);
        self.pool_hsv = Some((at, hsv));
    }

    /// The pool buttons; `swatch` is the colour being edited.
    pub fn pool_action(&mut self, action: &str, swatch: usize) {
        let pools = &mut self.comp.colours;
        match action {
            "prev" => self.pool_step(-1),
            "next" => self.pool_step(1),
            "add" => {
                pools.active_mut().add_colour(swatch);
            }
            "remove" => {
                pools.active_mut().remove_colour(swatch);
            }
            "duplicate" => pools.duplicate_active(),
            "delete" => {
                pools.remove_active();
            }
            _ => {}
        }
        self.pool_hsv = None;
    }

    /// Composition tab > Colour pool > From image…: a new pool of the picture's dominant
    /// colours, weighted by how much of the picture each covers.
    pub fn pool_from_image(&mut self, path: &Path) {
        match image::open(path) {
            Ok(img) => {
                let small = img.thumbnail(SAMPLE_SIDE, SAMPLE_SIDE).to_rgba8();
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Image".into());
                let pool = ColourPool::from_pixels(&name, small.as_raw(), POOL_MAX_COLOURS);
                let count = pool.colours.len();
                self.comp.colours.insert(pool);
                self.pool_hsv = None;
                self.set_status(format!("Made colour pool {} with {count} colours", self.comp.colours.active().name));
            }
            Err(e) => self.set_status(format!("Could not read {}: {e}", path.display())),
        }
    }

    /// Pushes the pools to the UI; only what changed is set.
    pub(super) fn sync_pools(&mut self, ui: &MainWindow) {
        let g = ui.global::<Pools>();
        let pools = &self.comp.colours;
        let pool = pools.active();
        set_if_changed(&g.get_names(), pools.pools.iter().map(|p| SharedString::from(&p.name)).collect(), |m| {
            g.set_names(m)
        });
        g.set_active(pools.active as i32);
        if self.pool_name_shown.as_deref() != Some(pool.name.as_str()) {
            g.set_name(pool.name.as_str().into());
            self.pool_name_shown = Some(pool.name.clone());
        }
        let swatches = pool
            .colours
            .iter()
            .map(|c| {
                let [r, g, b] = c.rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                PoolSwatch { color: slint::Color::from_rgb_u8(r, g, b), weight: c.weight as i32 }
            })
            .collect();
        set_if_changed(&g.get_swatches(), swatches, |m| g.set_swatches(m));
        let swatch = (g.get_swatch().max(0) as usize).min(pool.colours.len() - 1);
        g.set_swatch(swatch as i32);
        let c = pool.colours[swatch];
        let hsv = self.pool_hsv.filter(|(at, _)| *at == (pools.active, swatch)).map_or(c.hsv(), |(_, hsv)| hsv);
        let pct = |v: f32| format!("{:.0}%", v * 100.0);
        let rows: Vec<ParamData> = vec![
            fixed_row(0, "Hue", hsv[0], 0.0, format!("{:.0}°", hsv[0] * 360.0)),
            fixed_row(1, "Saturation", hsv[1], 1.0, pct(hsv[1])),
            fixed_row(2, "Brightness", hsv[2], 1.0, pct(hsv[2])),
            fixed_row(3, "Weight", weight_norm(c.weight), 0.0, c.weight.to_string()),
        ];
        set_if_changed(&g.get_params(), rows, |m| g.set_params(m));
        g.set_can_add(pool.colours.len() < POOL_MAX_COLOURS);
        g.set_can_remove(pool.colours.len() > POOL_MIN_COLOURS);
        g.set_can_delete(pools.pools.len() > 1);
    }
}

fn weight_of(v: f32) -> u8 {
    1 + (v * (POOL_MAX_WEIGHT - 1) as f32).round() as u8
}

fn weight_norm(weight: u8) -> f32 {
    (weight.clamp(1, POOL_MAX_WEIGHT) - 1) as f32 / (POOL_MAX_WEIGHT - 1) as f32
}

fn set_if_changed<T: Clone + PartialEq + 'static>(current: &ModelRc<T>, rows: Vec<T>, set: impl FnOnce(ModelRc<T>)) {
    if current.row_count() != rows.len() || current.iter().zip(&rows).any(|(a, b)| a != *b) {
        set(ModelRc::new(VecModel::from(rows)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_map_to_the_bar_and_back() {
        for w in 1..=POOL_MAX_WEIGHT {
            assert_eq!(weight_of(weight_norm(w)), w);
        }
        assert_eq!((weight_of(0.0), weight_of(1.0)), (1, POOL_MAX_WEIGHT));
    }
}
