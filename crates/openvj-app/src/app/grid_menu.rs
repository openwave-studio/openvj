//! The clip grid's right-click menus (ui/grid_menu.slint): the clip clipboard, layer,
//! group, column and deck actions, renaming in place and colours. See
//! openspec/specs/clip-grid.

use openvj_core::{Clip, PALETTE_SIZE};

use super::App;

/// What was right-clicked; must match the strings in ui/grid_menu.slint.
mod kind {
    pub const CLIP: &str = "clip";
    pub const LAYER: &str = "layer";
    pub const GROUP: &str = "group";
    pub const COLUMN: &str = "column";
    pub const DECK: &str = "deck";
}

/// The clip that Cut or Copy took.
#[derive(Default)]
pub struct ClipBoard {
    clip: Option<Clip>,
}

/// What a menu needs to know to grey entries out and tick the colour.
#[derive(Default, Debug, PartialEq)]
pub struct MenuState {
    /// The slot holds a clip.
    pub filled: bool,
    pub can_paste: bool,
    /// The clip plays a file, so it can be shown in the Finder.
    pub is_file: bool,
    pub can_up: bool,
    pub can_down: bool,
    /// More than one layer, column or deck is left.
    pub can_remove: bool,
    /// Palette colour (1-based), 0 for none.
    pub color: i32,
    /// The layer or group is sent as its own Syphon output.
    pub syphon: bool,
}

fn index(i: i32) -> Option<usize> {
    usize::try_from(i).ok()
}

impl App {
    /// Where Move up or Move down takes a layer, or `None` at the end of the stack or of
    /// its group. A layer outside a group steps over a whole group, so groups stay together.
    fn layer_move_target(&self, layer: usize, up: bool) -> Option<usize> {
        let layers = &self.comp.layers;
        let next = if up { layer.checked_add(1).filter(|&n| n < layers.len())? } else { layer.checked_sub(1)? };
        let (own, other) = (layers[layer].group, layers[next].group);
        if own.is_some() {
            return (own == other).then_some(next);
        }
        let Some(g) = other else { return Some(next) };
        let members = self.comp.group_members(g);
        if up { members.last().copied() } else { members.first().copied() }
    }

    pub fn grid_menu_state(&self, what: &str, a: i32, b: i32) -> MenuState {
        let (Some(a), b) = (index(a), index(b)) else { return MenuState::default() };
        let color = |c: Option<u8>| i32::from(c.unwrap_or(0));
        match what {
            kind::CLIP => {
                let clip = b.and_then(|b| self.comp.clip(a, b));
                MenuState {
                    filled: clip.is_some(),
                    can_paste: self.clip_board.clip.is_some(),
                    is_file: clip.is_some_and(|c| c.source.media_path().is_some()),
                    color: color(clip.and_then(|c| c.color)),
                    ..Default::default()
                }
            }
            kind::LAYER => MenuState {
                can_up: self.layer_move_target(a, true).is_some(),
                can_down: self.layer_move_target(a, false).is_some(),
                can_remove: self.comp.layers.len() > 1,
                color: color(self.comp.layers.get(a).and_then(|l| l.color)),
                syphon: self.comp.layers.get(a).is_some_and(|l| l.syphon),
                ..Default::default()
            },
            kind::GROUP => {
                MenuState { syphon: self.comp.groups.get(a).is_some_and(|g| g.syphon), ..Default::default() }
            }
            kind::COLUMN => MenuState {
                can_remove: self.comp.columns.len() > 1,
                color: color(self.comp.columns.get(a).and_then(|c| c.color)),
                ..Default::default()
            },
            kind::DECK => MenuState { can_remove: self.comp.decks.len() > 1, ..Default::default() },
            _ => MenuState::default(),
        }
    }

    pub fn grid_menu_action(&mut self, what: &str, a: i32, b: i32, action: &str) {
        let (Some(a), b) = (index(a), index(b)) else { return };
        match what {
            kind::CLIP => {
                if let Some(b) = b {
                    self.clip_action(a, b, action);
                }
            }
            kind::LAYER if a < self.comp.layers.len() => self.layer_action(a, action),
            kind::GROUP if a < self.comp.groups.len() && action == "syphon" => {
                let group = &mut self.comp.groups[a];
                group.syphon = !group.syphon;
                let (name, on) = (group.name.clone(), group.syphon);
                self.syphon_sent_status(&name, on);
            }
            kind::GROUP if a < self.comp.groups.len() && action == "ungroup" => {
                if let Some(&top) = self.comp.group_members(a).last() {
                    self.selected_layer = top;
                    self.group_ungroup();
                }
            }
            kind::COLUMN if a < self.comp.columns.len() => self.column_action(a, action),
            kind::DECK if a < self.comp.decks.len() => match action {
                "duplicate" => {
                    if let Some(d) = self.comp.duplicate_deck(a) {
                        let name = self.comp.decks[d].name.clone();
                        self.after_restore();
                        self.set_status(format!("Added {name}"));
                    }
                }
                "remove" => self.deck_remove(a),
                _ => {}
            },
            _ => {}
        }
        self.grid_dirty = true;
        self.props_dirty = true;
    }

    fn clip_action(&mut self, layer: usize, col: usize, action: &str) {
        let name = self.comp.clip(layer, col).map(|c| c.name.clone()).unwrap_or_default();
        match action {
            "copy" | "cut" => {
                let Some(clip) = self.comp.clip(layer, col).cloned() else { return };
                self.clip_board.clip = Some(clip);
                if action == "cut" {
                    self.select_slot(layer, col);
                    self.clip_remove();
                    self.set_status(format!("Cut {name}"));
                } else {
                    self.set_status(format!("Copied {name}"));
                }
            }
            "paste" => {
                let Some(clip) = self.clip_board.clip.clone() else { return };
                if self.comp.paste_clip(layer, col, &clip).is_some() {
                    // Loads the copy's media and drops what the replaced clip held.
                    self.after_restore();
                    self.collect_garbage();
                    self.select_slot(layer, col);
                    let where_ = self.slot_name(layer, col);
                    self.set_status(format!("Pasted {} into {where_}", clip.name));
                }
            }
            "remove" => {
                self.select_slot(layer, col);
                self.clip_remove();
            }
            "show" => {
                let path = self.comp.clip(layer, col).and_then(|c| c.source.media_path().map(ToOwned::to_owned));
                if let Some(path) = path {
                    self.show_in_finder(&path);
                }
            }
            _ => {}
        }
    }

    /// Selects the file in the Finder; elsewhere opens its folder.
    fn show_in_finder(&mut self, path: &std::path::Path) {
        let mut cmd = if cfg!(target_os = "macos") {
            let mut c = std::process::Command::new("open");
            c.arg("-R").arg(path);
            c
        } else {
            let mut c = std::process::Command::new(if cfg!(windows) { "explorer" } else { "xdg-open" });
            c.arg(path.parent().unwrap_or(path));
            c
        };
        if let Err(e) = cmd.spawn() {
            self.set_status(format!("Couldn't show {}: {e}", path.display()));
        }
    }

    /// Says what Send to Syphon just did to a layer or group.
    fn syphon_sent_status(&mut self, name: &str, on: bool) {
        self.set_status(match (on, self.syphon_out.is_enabled()) {
            (true, true) => format!("Sending {name} to Syphon: other apps can pick \"openVJ - {name}\""),
            (true, false) => format!("{name} will be sent once Syphon output is on in Settings"),
            (false, _) => format!("Stopped sending {name} to Syphon"),
        });
    }

    fn layer_action(&mut self, layer: usize, action: &str) {
        let name = self.comp.layers[layer].name.clone();
        match action {
            "duplicate" => {
                if let Some(at) = self.comp.duplicate_layer(layer) {
                    self.selected_layer = at;
                    self.selected = None;
                    self.after_restore();
                    self.set_status(format!("Duplicated {name}"));
                }
            }
            "up" | "down" => {
                let Some(to) = self.layer_move_target(layer, action == "up") else { return };
                self.comp.move_layer(layer, to);
                // The selection follows the layers it was on.
                let moved = |l: usize| {
                    if l == layer {
                        to
                    } else if layer < l && l <= to {
                        l - 1
                    } else if to <= l && l < layer {
                        l + 1
                    } else {
                        l
                    }
                };
                self.selected_layer = moved(self.selected_layer);
                self.selected = self.selected.map(|(l, c)| (moved(l), c));
                self.midi_dirty = true;
            }
            "new-above" => {
                let top = self.comp.add_layer();
                // Above the layer, or above its whole group.
                let group = self.comp.layers[layer].group;
                let under = group.and_then(|g| self.comp.group_members(g).last().copied()).unwrap_or(layer);
                self.comp.move_layer(top, under + 1);
                self.selected_layer = under + 1;
                self.selected = None;
            }
            "clear-clips" => {
                for col in 0..self.comp.columns.len() {
                    self.comp.remove_clip(layer, col);
                }
                self.selected = self.selected.filter(|(l, _)| *l != layer);
                self.collect_garbage();
                self.set_status(format!("Cleared the clips of {name}"));
            }
            "remove" => {
                self.selected_layer = layer;
                self.remove_layer();
            }
            "syphon" => {
                let on = !self.comp.layers[layer].syphon;
                self.comp.layers[layer].syphon = on;
                self.syphon_sent_status(&name, on);
            }
            _ => {}
        }
    }

    fn column_action(&mut self, col: usize, action: &str) {
        match action {
            "insert" => {
                self.comp.insert_column(col);
                self.selected = self.selected.map(|(l, c)| (l, if c >= col { c + 1 } else { c }));
                self.last_column = self.last_column.map(|c| if c >= col { c + 1 } else { c });
                self.midi_dirty = true;
            }
            "clear" => {
                let now = self.now();
                self.comp.clear_column(col, now);
                self.selected = self.selected.filter(|(_, c)| *c != col);
                self.collect_garbage();
                self.set_status(format!("Cleared column {}", self.comp.columns[col].name));
            }
            "remove" => {
                if self.comp.columns.len() <= 1 {
                    self.set_status("A deck needs at least one column");
                    return;
                }
                self.comp.remove_column(col);
                self.selected = None;
                self.last_column = None;
                self.collect_garbage();
                self.midi_dirty = true;
            }
            _ => {}
        }
    }

    /// A name typed in place in the grid.
    pub fn grid_menu_renamed(&mut self, what: &str, i: i32, name: &str) {
        let (Some(i), name) = (index(i), name.trim()) else { return };
        if name.is_empty() {
            return;
        }
        match what {
            kind::LAYER => {
                if let Some(l) = self.comp.layers.get_mut(i) {
                    l.name = name.to_owned();
                }
            }
            kind::GROUP => {
                if let Some(g) = self.comp.groups.get_mut(i) {
                    g.name = name.to_owned();
                }
            }
            kind::COLUMN => {
                if let Some(c) = self.comp.columns.get_mut(i) {
                    c.name = name.to_owned();
                }
            }
            kind::DECK => self.comp.rename_deck(i, name),
            _ => {}
        }
        self.grid_dirty = true;
        self.props_dirty = true;
    }

    /// Sets a palette colour (1-based, 0 for none) on a clip, layer or column.
    pub fn grid_menu_color(&mut self, what: &str, a: i32, b: i32, color: i32) {
        let Some(a) = index(a) else { return };
        let color = u8::try_from(color).ok().filter(|c| (1..=PALETTE_SIZE).contains(c));
        match what {
            kind::CLIP => {
                if let Some(clip) = index(b).and_then(|b| self.comp.clip_mut(a, b)) {
                    clip.color = color;
                }
            }
            kind::LAYER => {
                if let Some(l) = self.comp.layers.get_mut(a) {
                    l.color = color;
                }
            }
            kind::COLUMN => {
                if let Some(c) = self.comp.columns.get_mut(a) {
                    c.color = color;
                }
            }
            _ => {}
        }
        self.grid_dirty = true;
    }

    /// Cmd+X, Cmd+C and Cmd+V on the selected slot. Returns false when there is nothing
    /// to act on, so the key can mean something else.
    pub fn clip_key(&mut self, key: &str) -> bool {
        let Some((layer, col)) = self.selected else { return false };
        let filled = self.comp.clip(layer, col).is_some();
        let action = match key {
            "x" | "X" if filled => "cut",
            "c" | "C" if filled => "copy",
            "v" | "V" if self.clip_board.clip.is_some() => "paste",
            _ => return false,
        };
        self.clip_action(layer, col, action);
        self.grid_dirty = true;
        self.props_dirty = true;
        true
    }
}
