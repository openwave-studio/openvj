//! The Clip tab's pickers for generator settings that aren't numbers (ui/links.slint): the
//! Shapes generator's image, the picture its colours come from, and its colour pool.

use std::path::Path;

use openvj_core::isf::{InputType, choice_norm};
use openvj_core::shapes::{LINK_IMAGE, LINK_PICTURE, LINK_POOL, SHAPE_IMAGE, SHAPES_ID};
use openvj_core::{ClipSource, Composition, Effect, Link, RouterInput};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::App;
use crate::{ClipLinks, LinkRow, MainWindow};

/// What picking a choice does.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkChoice {
    /// Clears the setting.
    Clear,
    /// Keeps what is set.
    Keep,
    /// Asks for an image file (the caller opens the dialog, then [`App::link_file`]).
    ChooseFile,
    Set(Link),
}

/// One picker: the setting's key, its label, the choices with what each does, and the
/// index of the current one.
pub(super) type Picker = (String, String, Vec<(String, LinkChoice)>, usize);

impl App {
    /// The selected clip's generator, when it is one with link settings.
    fn link_generator(&self) -> Option<&Effect> {
        let (l, c) = self.selected?;
        match &self.comp.clip(l, c)?.source {
            ClipSource::Isf { generator } => Some(generator),
            _ => None,
        }
    }

    fn link_generator_mut(&mut self) -> Option<&mut Effect> {
        let (l, c) = self.selected?;
        match &mut self.comp.clip_mut(l, c)?.source {
            ClipSource::Isf { generator } => Some(generator),
            _ => None,
        }
    }

    /// The pickers of the selected clip.
    fn link_rows(&self) -> Vec<Picker> {
        let Some(fx) = self.link_generator() else { return Vec::new() };
        if fx.kind != SHAPES_ID {
            return image_pickers(fx, &self.comp);
        }
        let file_name =
            |p: &Path| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into());
        let mut rows = Vec::new();

        // Image: the picture the Image shape draws.
        let mut image = vec![("None".to_owned(), LinkChoice::Clear)];
        let mut current = 0;
        if let Some(Link::File { path }) = fx.links.get(LINK_IMAGE) {
            image.push((file_name(path), LinkChoice::Keep));
            current = 1;
        }
        image.push(("Choose image…".into(), LinkChoice::ChooseFile));
        rows.push((LINK_IMAGE.to_owned(), "Image".to_owned(), image, current));

        // Colours from: a pool (no link), an image file, or another layer's picture.
        let mut from = vec![("Colour pool".to_owned(), LinkChoice::Clear)];
        let mut current = 0;
        if let Some(Link::File { path }) = fx.links.get(LINK_PICTURE) {
            from.push((file_name(path), LinkChoice::Keep));
            current = 1;
        }
        from.push(("Choose image…".into(), LinkChoice::ChooseFile));
        for input in RouterInput::all(&self.comp) {
            if fx.links.get(LINK_PICTURE) == Some(&Link::Router { input }) {
                current = from.len();
            }
            from.push((input.label(&self.comp), LinkChoice::Set(Link::Router { input })));
        }
        rows.push((LINK_PICTURE.to_owned(), "Colours from".to_owned(), from, current));

        // Pool: the active one, or one by name.
        let mut pool = vec![("Active pool".to_owned(), LinkChoice::Clear)];
        let mut current = 0;
        for p in &self.comp.colours.pools {
            if fx.links.get(LINK_POOL) == Some(&Link::Pool { name: p.name.clone() }) {
                current = pool.len();
            }
            pool.push((p.name.clone(), LinkChoice::Set(Link::Pool { name: p.name.clone() })));
        }
        rows.push((LINK_POOL.to_owned(), "Pool".to_owned(), pool, current));
        rows
    }

    /// What the choice at `index` of picker `key` does.
    pub fn link_choice(&self, key: &str, index: usize) -> Option<LinkChoice> {
        let rows = self.link_rows();
        let (_, _, choices, _) = rows.into_iter().find(|r| r.0 == key)?;
        choices.into_iter().nth(index).map(|(_, choice)| choice)
    }

    /// Applies a picker's choice ([`LinkChoice::ChooseFile`] is the caller's to handle).
    pub fn link_pick(&mut self, key: &str, index: usize) {
        match self.link_choice(key, index) {
            Some(LinkChoice::Clear) => {
                if let Some(fx) = self.link_generator_mut() {
                    fx.links.remove(key);
                }
            }
            Some(LinkChoice::Set(link)) => {
                if let Some(fx) = self.link_generator_mut() {
                    fx.links.insert(key.to_owned(), link);
                }
            }
            _ => {}
        }
    }

    /// Sets a picker to an image file. Choosing the shape's image also switches the Shape
    /// to Image, so the file shows at once.
    pub fn link_file(&mut self, key: &str, path: &Path) {
        let Some(fx) = self.link_generator_mut() else { return };
        fx.links.insert(key.to_owned(), Link::File { path: path.to_owned() });
        if key == LINK_IMAGE
            && let Some(ty) = fx.ty()
            && let Some(InputType::Long { values, .. }) = ty.def.inputs.first().map(|i| &i.ty)
            && let Some(shape) = fx.param_mut("shape")
        {
            shape.value = choice_norm(SHAPE_IMAGE as usize, values.len());
        }
    }

    /// What the choice at `index` does for the image input `key` of the effect at `index`
    /// of a chain.
    pub fn effect_link_choice(&mut self, scope: i32, effect: usize, key: &str, index: usize) -> Option<LinkChoice> {
        let fx = self.effect_mut(scope, effect as i32)?.clone();
        let (_, _, choices, _) = image_pickers(&fx, &self.comp).into_iter().find(|r| r.0 == key)?;
        choices.into_iter().nth(index).map(|(_, choice)| choice)
    }

    /// Applies a choice to an effect's image input ([`LinkChoice::ChooseFile`] is the
    /// caller's to handle).
    pub fn effect_link_pick(&mut self, scope: i32, effect: usize, key: &str, index: usize) {
        let choice = self.effect_link_choice(scope, effect, key, index);
        let Some(fx) = self.effect_mut(scope, effect as i32) else { return };
        match choice {
            Some(LinkChoice::Clear) => {
                fx.links.remove(key);
            }
            Some(LinkChoice::Set(link)) => {
                fx.links.insert(key.to_owned(), link);
            }
            _ => {}
        }
    }

    /// Sets an effect's image input to an image file.
    pub fn effect_link_file(&mut self, scope: i32, effect: usize, key: &str, path: &Path) {
        if let Some(fx) = self.effect_mut(scope, effect as i32) {
            fx.links.insert(key.to_owned(), Link::File { path: path.to_owned() });
        }
    }

    /// Pushes the pickers to the UI; only set when they changed.
    pub(super) fn sync_links(&self, ui: &MainWindow) {
        let g = ui.global::<ClipLinks>();
        let rows = link_rows_data(self.link_rows());
        if !same_rows(&g.get_rows(), &rows) {
            g.set_rows(ModelRc::new(VecModel::from(rows)));
        }
    }
}

/// One picker per image input of an ISF effect or generator: None, the file it is set to,
/// Choose image…, then the composition, the groups and the layers as a Layer Router lists
/// them.
pub(super) fn image_pickers(fx: &Effect, comp: &Composition) -> Vec<Picker> {
    let Some(ty) = fx.ty() else { return Vec::new() };
    let mut rows = Vec::new();
    for input in ty.def.extra_images() {
        let set = fx.links.get(&input.name);
        let mut choices = vec![("None".to_owned(), LinkChoice::Clear)];
        let mut current = 0;
        if let Some(Link::File { path }) = set {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
            choices.push((name, LinkChoice::Keep));
            current = 1;
        }
        choices.push(("Choose image…".into(), LinkChoice::ChooseFile));
        for router in RouterInput::all(comp) {
            if set == Some(&Link::Router { input: router }) {
                current = choices.len();
            }
            choices.push((router.label(comp), LinkChoice::Set(Link::Router { input: router })));
        }
        let label = if input.label.is_empty() { spaced(&input.name) } else { input.label.clone() };
        rows.push((input.name.clone(), label, choices, current));
    }
    rows
}

/// `maskImage` → "Mask image".
fn spaced(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if i == 0 {
            out.extend(c.to_uppercase());
        } else if c.is_uppercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(if c == '_' { ' ' } else { c });
        }
    }
    out
}

/// Pickers as the UI shows them.
pub(super) fn link_rows_data(rows: Vec<Picker>) -> Vec<LinkRow> {
    rows.into_iter()
        .map(|(key, label, choices, current)| LinkRow {
            key: key.into(),
            label: label.into(),
            choices: ModelRc::new(VecModel::from(
                choices.into_iter().map(|(name, _)| SharedString::from(name)).collect::<Vec<_>>(),
            )),
            current: current as i32,
        })
        .collect()
}

/// Whether the UI already shows these pickers (models compare by identity, so by content here).
pub(super) fn same_rows(shown: &ModelRc<LinkRow>, rows: &[LinkRow]) -> bool {
    shown.row_count() == rows.len()
        && shown.iter().zip(rows).all(|(a, b)| {
            a.key == b.key && a.label == b.label && a.current == b.current && a.choices.iter().eq(b.choices.iter())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_names_read_as_labels() {
        assert_eq!(spaced("maskImage"), "Mask image");
        assert_eq!(spaced("flow_map"), "Flow map");
    }
}
