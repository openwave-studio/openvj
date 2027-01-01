//! The Clip tab's Transition picker: its lines, and the settings of a shader transition.

use openvj_core::gl_transition::PROGRESS;
use openvj_core::library::{TRANSITION_PICKS, pack_name};
use openvj_core::{ClipTransition, Effect, EffectLibrary, EffectType, ModInputs, Param};

use crate::{ParamData, TransitionRow};

/// Keys of the fixed choices, in [`ClipTransition::STYLE_NAMES`] order.
const FIXED: [&str; 4] = ["layer", "cut", "crossfade", "fade"];
/// Prefix of a shader transition's key; its effect id follows.
const SHADER: &str = "fx:";

/// The picker key of a transition.
pub fn key(transition: &ClipTransition) -> String {
    match (transition.style_index(), transition.shader()) {
        (Some(i), _) => FIXED[i].to_owned(),
        (None, Some(fx)) => format!("{SHADER}{}", fx.kind),
        (None, None) => FIXED[0].to_owned(),
    }
}

/// The name the picker shows for a transition: a missing file shows by its id.
pub fn name(transition: &ClipTransition) -> String {
    match (transition.style_index(), transition.shader()) {
        (Some(i), _) => ClipTransition::STYLE_NAMES[i].to_owned(),
        (None, Some(fx)) if fx.ty().is_none() => format!("⚠ {} (missing)", fx.kind),
        (None, Some(fx)) => fx.name(),
        (None, None) => ClipTransition::STYLE_NAMES[0].to_owned(),
    }
}

/// `current` changed to the choice `key` names, keeping its length (and its settings when
/// the same shader transition is picked again).
pub fn picked(current: &ClipTransition, key: &str) -> Option<ClipTransition> {
    match key.strip_prefix(SHADER) {
        Some(id) => Some(current.with_shader(id)),
        None => FIXED.iter().position(|k| *k == key).map(|i| current.with_style(i)),
    }
}

/// The picker's lines for a search text: the fixed choices, the picks, then every
/// transition by name. A search lists what matches, by name, pack or tag, without headings.
pub fn rows(lib: &EffectLibrary, query: &str) -> Vec<TransitionRow> {
    let query = query.trim().to_lowercase();
    let line = |key: String, name: &str, pack: String| TransitionRow {
        key: key.into(),
        name: name.into(),
        pack: pack.into(),
        heading: "".into(),
    };
    let heading = |text: &str| TransitionRow { heading: text.into(), ..Default::default() };
    let shader = |t: &EffectType| line(format!("{SHADER}{}", t.id()), t.name(), pack_name(t));
    let matches = |t: &EffectType| {
        t.name().to_lowercase().contains(&query)
            || pack_name(t).to_lowercase().contains(&query)
            || t.def.categories.iter().any(|c| c.to_lowercase().contains(&query))
    };
    let mut out: Vec<TransitionRow> = FIXED
        .iter()
        .zip(ClipTransition::STYLE_NAMES)
        .filter(|(_, name)| name.to_lowercase().contains(&query))
        .map(|(key, name)| line((*key).to_owned(), name, String::new()))
        .collect();
    if query.is_empty() {
        let picks: Vec<_> = TRANSITION_PICKS.iter().filter_map(|id| lib.transition(id)).collect();
        if !picks.is_empty() {
            out.push(heading("PICKS"));
            out.extend(picks.iter().map(|t| shader(t)));
        }
        if !lib.transitions().is_empty() {
            out.push(heading(&format!("ALL {}", lib.transitions().len())));
        }
    }
    out.extend(lib.transitions().iter().filter(|t| matches(t)).map(|t| shader(t)));
    out
}

/// A shader transition's settings as parameter rows. A row's index is its channel's, so
/// the progress, which the transition drives itself, is left out.
pub fn param_rows(fx: &Effect, inputs: &ModInputs) -> Vec<ParamData> {
    let Some(ty) = fx.ty() else { return Vec::new() };
    ty.channels
        .iter()
        .enumerate()
        .filter(|(_, ch)| ch.key != PROGRESS)
        .map(|(i, ch)| {
            let input = ty.input(ch);
            let p = fx.param(&ch.key).copied().unwrap_or(Param::new(ch.default));
            crate::app::param_row(i, &ch.label, &p, ch.default, inputs, |v| input.display(ch.component, v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use openvj_core::Span;

    #[test]
    fn keys_round_trip_and_keep_the_length() {
        let own = ClipTransition::Layer.with_style(2).with_length(Span::Bars(1.0));
        assert_eq!(key(&own), "crossfade");
        let shader = picked(&own, "fx:glt-Cube").unwrap();
        assert_eq!((key(&shader).as_str(), shader.length()), ("fx:glt-Cube", Some(Span::Bars(1.0))));
        assert!(name(&shader).contains("glt-Cube"), "a missing file shows its id: {}", name(&shader));
        assert_eq!(picked(&shader, "cut").map(|t| key(&t)).as_deref(), Some("cut"));
        assert_eq!(picked(&shader, "layer"), Some(ClipTransition::Layer));
        assert_eq!(picked(&shader, "nonsense"), None);
    }

    #[test]
    fn rows_list_fixed_choices_then_matches() {
        let lib = EffectLibrary::builtin();
        let all: Vec<String> = rows(&lib, "").iter().map(|r| r.key.to_string()).collect();
        assert_eq!(all, FIXED);
        let found: Vec<String> = rows(&lib, "fade").iter().map(|r| r.key.to_string()).collect();
        assert_eq!(found, ["crossfade", "fade"]);
    }
}
