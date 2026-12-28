//! The Clip tab's pickers for generator settings that aren't numbers (ui/links.slint): the
//! Shapes generator's image, the picture its colours come from, and its colour pool.

use std::path::Path;

use openvj_core::isf::{InputType, choice_norm};
use openvj_core::shapes::{LINK_IMAGE, LINK_PICTURE, LINK_POOL, SHAPE_IMAGE, SHAPES_ID};
use openvj_core::{ClipSource, Effect, Link, RouterInput};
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
type Picker = (&'static str, &'static str, Vec<(String, LinkChoice)>, usize);

impl App {
    /// The selected clip's generator, when it is one with link settings.
    fn link_generator(&self) -> Option<&Effect> {
        let (l, c) = self.selected?;
        match &self.comp.clip(l, c)?.source {
            ClipSource::Isf { generator } if generator.kind == SHAPES_ID => Some(generator),
            _ => None,
        }
    }

    fn link_generator_mut(&mut self) -> Option<&mut Effect> {
        let (l, c) = self.selected?;
        match &mut self.comp.clip_mut(l, c)?.source {
            ClipSource::Isf { generator } if generator.kind == SHAPES_ID => Some(generator),
            _ => None,
        }
    }

    /// The pickers of the selected clip.
    fn link_rows(&self) -> Vec<Picker> {
        let Some(fx) = self.link_generator() else { return Vec::new() };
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
        rows.push((LINK_IMAGE, "Image", image, current));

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
        rows.push((LINK_PICTURE, "Colours from", from, current));

        // Pool: the active one, or one by name.
        let mut pool = vec![("Active pool".to_owned(), LinkChoice::Clear)];
        let mut current = 0;
        for p in &self.comp.colours.pools {
            if fx.links.get(LINK_POOL) == Some(&Link::Pool { name: p.name.clone() }) {
                current = pool.len();
            }
            pool.push((p.name.clone(), LinkChoice::Set(Link::Pool { name: p.name.clone() })));
        }
        rows.push((LINK_POOL, "Pool", pool, current));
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

    /// Pushes the pickers to the UI; only set when they changed.
    pub(super) fn sync_links(&self, ui: &MainWindow) {
        let g = ui.global::<ClipLinks>();
        let rows: Vec<LinkRow> = self
            .link_rows()
            .into_iter()
            .map(|(key, label, choices, current)| LinkRow {
                key: key.into(),
                label: label.into(),
                choices: ModelRc::new(VecModel::from(
                    choices.into_iter().map(|(name, _)| SharedString::from(name)).collect::<Vec<_>>(),
                )),
                current: current as i32,
            })
            .collect();
        let shown = g.get_rows();
        let same = shown.row_count() == rows.len()
            && shown
                .iter()
                .zip(&rows)
                .all(|(a, b)| a.key == b.key && a.current == b.current && a.choices.iter().eq(b.choices.iter()));
        if !same {
            g.set_rows(ModelRc::new(VecModel::from(rows)));
        }
    }
}
