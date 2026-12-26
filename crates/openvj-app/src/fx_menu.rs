//! The effect card and chain menus (ui/fx_menu.slint): copy/paste of effects and their
//! settings, duplicate, reset, and effect and chain presets (see core `effect_preset`).

use openvj_core::effect_preset::{self, EffectPreset};
use openvj_core::{Effect, library};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::{App, scope};
use crate::{FxMenu, MainWindow};

/// What a menu entry does; must match the strings in ui/fx_menu.slint.
mod action {
    pub const SELECT: &str = "select";
    pub const COPY: &str = "copy";
    pub const PASTE: &str = "paste";
    pub const PASTE_SETTINGS: &str = "paste-settings";
    pub const DUPLICATE: &str = "duplicate";
    pub const RESET: &str = "reset";
}

/// The chain itself rather than one of its cards.
const CHAIN: i32 = -1;

/// Scopes whose effect is a fixed card (a Transform): no paste after, duplicate or remove.
fn is_fixed(scope: i32) -> bool {
    matches!(scope, scope::LAYER_TF | scope::CLIP_TF)
}

/// Folder holding the presets of an effect kind, or chain presets for `""`.
fn preset_dir(kind: &str) -> Option<std::path::PathBuf> {
    let root = effect_preset::presets_dir()?;
    if kind.is_empty() {
        return Some(effect_preset::chains_dir(&root));
    }
    let name = library().get(kind).map(|t| t.name().to_owned()).unwrap_or_else(|| kind.to_owned());
    Some(effect_preset::type_dir(&root, &name))
}

/// Saved presets of an effect kind, or chain presets for `""`, by name.
pub fn preset_names(kind: &str) -> ModelRc<SharedString> {
    let names: Vec<SharedString> = preset_dir(kind)
        .map(|d| effect_preset::list(&d))
        .unwrap_or_default()
        .iter()
        .map(|p| p.name.as_str().into())
        .collect();
    ModelRc::new(VecModel::from(names))
}

fn find_preset(kind: &str, name: &str) -> Option<EffectPreset> {
    effect_preset::list(&preset_dir(kind)?).into_iter().find(|p| p.name == name)
}

/// Effect copy/paste state kept by the app.
#[derive(Default)]
pub struct FxClipboard {
    /// What Copy or Copy chain put on the clipboard. Empty when nothing was copied.
    effects: Vec<Effect>,
    /// Card to select on the next sync: (scope, index), or (-1, 0) to clear.
    select: Option<(i32, i32)>,
}

impl FxClipboard {
    pub fn select_card(&mut self, scope: i32, index: i32) {
        self.select = Some((scope, index));
    }

    pub fn deselect(&mut self) {
        self.select = Some((-1, 0));
    }
}

impl App {
    fn fx_owner_name(&self, scope: i32) -> &'static str {
        match scope {
            scope::COMP_FX => "the composition",
            scope::GROUP_FX => "the group",
            scope::CLIP_FX | scope::CLIP_TF => "the clip",
            _ => "the layer",
        }
    }

    /// A menu entry or shortcut on effect `index` of a chain, or on the chain for -1.
    pub fn fx_action(&mut self, scope: i32, index: i32, what: &str) {
        if what == action::SELECT {
            self.fx_clipboard.select_card(scope, index);
            return;
        }
        if index == CHAIN {
            self.fx_chain_action(scope, what);
            return;
        }
        let i = index.max(0) as usize;
        match what {
            action::COPY => {
                let Some(fx) = self.effect_mut(scope, index) else { return };
                let copied = fx.duplicate();
                let name = copied.name();
                self.fx_clipboard.effects = vec![copied];
                self.set_status(format!("Copied {name}"));
            }
            action::PASTE if !is_fixed(scope) => self.fx_insert(scope, i + 1, self.fx_clipboard.effects.clone()),
            action::DUPLICATE if !is_fixed(scope) => {
                let Some(fx) = self.effect_mut(scope, index).map(|f| f.duplicate()) else { return };
                self.fx_insert(scope, i + 1, vec![fx]);
            }
            action::PASTE_SETTINGS => {
                let [from] = self.fx_clipboard.effects.as_slice() else { return };
                let from = from.clone();
                let Some(fx) = self.effect_mut(scope, index) else { return };
                if fx.apply_settings(&from) {
                    let name = fx.name();
                    self.set_status(format!("Pasted settings onto {name}"));
                }
            }
            action::RESET => {
                let Some(fx) = self.effect_mut(scope, index) else { return };
                fx.reset();
                let name = fx.name();
                self.set_status(format!("Reset {name}"));
            }
            _ => {}
        }
        self.grid_dirty = true;
    }

    fn fx_chain_action(&mut self, scope: i32, what: &str) {
        match what {
            action::COPY => {
                let Some(chain) = self.effects_mut(scope) else { return };
                let copied: Vec<Effect> = chain.iter().map(Effect::duplicate).collect();
                if copied.is_empty() {
                    return;
                }
                let n = copied.len();
                self.fx_clipboard.effects = copied;
                self.set_status(format!("Copied {n} effect{}", if n == 1 { "" } else { "s" }));
            }
            action::PASTE => {
                let at = self.effects_mut(scope).map_or(0, |c| c.len());
                self.fx_insert(scope, at, self.fx_clipboard.effects.clone());
            }
            _ => {}
        }
    }

    /// Inserts copies of `effects` at `at` in a chain and selects the last one.
    fn fx_insert(&mut self, scope: i32, at: usize, effects: Vec<Effect>) {
        if effects.is_empty() {
            return;
        }
        let owner = self.fx_owner_name(scope);
        let Some(chain) = self.effects_mut(scope) else { return };
        let at = at.min(chain.len());
        let n = effects.len();
        let label = if n == 1 { effects[0].name() } else { format!("{n} effects") };
        chain.splice(at..at, effects.iter().map(Effect::duplicate));
        self.fx_clipboard.select = Some((scope, (at + n - 1) as i32));
        self.grid_dirty = true;
        self.set_status(format!("Pasted {label} on {owner}"));
    }

    /// Applies a saved preset: one effect's values, or a chain appended (index -1).
    pub fn fx_apply_preset(&mut self, scope: i32, index: i32, name: &str) {
        if index == CHAIN {
            let Some(p) = find_preset("", name) else { return };
            match effect_preset::load(&p.path) {
                Ok(effects) => {
                    let at = self.effects_mut(scope).map_or(0, |c| c.len());
                    self.fx_insert(scope, at, effects);
                    self.set_status(format!("Added chain preset \"{name}\""));
                }
                Err(e) => self.set_status(format!("Could not load the preset: {e}")),
            }
            return;
        }
        let Some(kind) = self.effect_mut(scope, index).map(|f| f.kind.clone()) else { return };
        let Some(p) = find_preset(&kind, name) else { return };
        let loaded = match effect_preset::load(&p.path) {
            Ok(effects) => effects,
            Err(e) => return self.set_status(format!("Could not load the preset: {e}")),
        };
        let Some(from) = loaded.iter().find(|f| f.kind == kind) else {
            return self.set_status(format!("Preset \"{name}\" is for another effect"));
        };
        if let Some(fx) = self.effect_mut(scope, index) {
            fx.apply_settings(from);
        }
        self.grid_dirty = true;
        self.set_status(format!("Applied preset \"{name}\""));
    }

    /// Saves an effect (or the whole chain, index -1) as preset `name`.
    pub fn fx_save_preset(&mut self, scope: i32, index: i32, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let (kind, effects) = if index == CHAIN {
            let Some(chain) = self.effects_mut(scope) else { return };
            if chain.is_empty() {
                return;
            }
            (String::new(), chain.clone())
        } else {
            let Some(fx) = self.effect_mut(scope, index) else { return };
            (fx.kind.clone(), vec![fx.clone()])
        };
        let Some(dir) = preset_dir(&kind) else { return };
        match effect_preset::save(&dir, name, &effects) {
            Ok(path) => self.set_status(format!("Saved preset {}", path.display())),
            Err(e) => self.set_status(format!("Could not save the preset: {e}")),
        }
    }

    /// Pushes the clipboard and selection to the menus.
    pub(super) fn sync_fx_menu(&mut self, ui: &MainWindow) {
        let g = ui.global::<FxMenu>();
        let (kind, count) = match self.fx_clipboard.effects.as_slice() {
            [one] => (one.kind.as_str(), 1),
            many => ("", many.len() as i32),
        };
        if g.get_clip_kind() != kind {
            g.set_clip_kind(kind.into());
        }
        g.set_clip_count(count);
        if let Some((s, i)) = self.fx_clipboard.select.take() {
            g.set_selected_scope(s);
            g.set_selected_index(i);
        }
        // A selection past the end of its chain (after a remove, or another clip) is dropped.
        let (s, i) = (g.get_selected_scope(), g.get_selected_index());
        if s >= 0 && !is_fixed(s) && self.effects_mut(s).is_none_or(|c| i < 0 || i as usize >= c.len()) {
            g.set_selected_scope(-1);
        }
    }
}
