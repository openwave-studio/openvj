//! Effect presets: saved settings of one effect, or a whole chain, as `.ovjfx` JSON files.
//!
//! A preset of one effect lives in `Presets/Effects/<effect name>/`, a chain preset in
//! `Presets/Effects/Chains/`. Like Resolume's effect presets they are copies: applying one
//! sets an effect's values, and later edits to the effect don't touch the file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Effect;
use crate::library::file_safe;

/// Extension of an effect preset file.
pub const EXTENSION: &str = "ovjfx";
/// Version written to [`PresetFile::version`].
pub const VERSION: u32 = 1;
/// Subfolder of the effect presets folder holding chain presets.
pub const CHAINS: &str = "Chains";

/// An effect preset file: one effect, or several for a chain preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetFile {
    pub version: u32,
    pub effects: Vec<Effect>,
}

/// A preset found on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectPreset {
    /// Its name: the file name without the extension.
    pub name: String,
    pub path: PathBuf,
}

/// `~/Documents/openVJ/Presets/Effects`.
pub fn presets_dir() -> Option<PathBuf> {
    Some(crate::library::presets_dir()?.join("Effects"))
}

/// Folder holding the presets of an effect type, named after its display name.
pub fn type_dir(root: &Path, effect_name: &str) -> PathBuf {
    root.join(file_safe(effect_name))
}

/// Folder holding chain presets.
pub fn chains_dir(root: &Path) -> PathBuf {
    root.join(CHAINS)
}

/// The presets in a folder, sorted by name (case ignored). A missing folder lists none.
pub fn list(dir: &Path) -> Vec<EffectPreset> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<EffectPreset> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case(EXTENSION)))
        .filter_map(|path| Some(EffectPreset { name: path.file_stem()?.to_string_lossy().into_owned(), path }))
        .collect();
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

/// Reads a preset. Every effect gets its own GPU state.
pub fn load(path: &Path) -> Result<Vec<Effect>, String> {
    let json = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: PresetFile = serde_json::from_str(&json).map_err(|e| format!("{}: {e}", path.display()))?;
    if file.version > VERSION {
        return Err(format!("{}: saved by a newer openVJ (version {})", path.display(), file.version));
    }
    Ok(file.effects)
}

/// Saves effects as preset `name` in `dir`, replacing a preset of the same name.
/// Returns the file's path.
pub fn save(dir: &Path, name: &str, effects: &[Effect]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.{EXTENSION}", file_safe(name)));
    let json = serde_json::to_string_pretty(&PresetFile { version: VERSION, effects: effects.to_vec() })
        .map_err(std::io::Error::other)?;
    let tmp = path.with_extension(format!("{EXTENSION}.tmp"));
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("openvj-fxpresets-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn save_list_load_and_replace() {
        let root = temp_dir("roundtrip");
        let mut fx = Effect::new("acuarela");
        let key = fx.params.keys().next().unwrap().clone();
        fx.params.get_mut(&key).unwrap().value = 0.123;
        let dir = type_dir(&root, &fx.name());
        let path = save(&dir, "Wet edges", std::slice::from_ref(&fx)).unwrap();
        assert!(path.ends_with("Acuarela/Wet edges.ovjfx"), "{}", path.display());
        save(&dir, "another", &[Effect::new("acuarela")]).unwrap();

        let names: Vec<_> = list(&dir).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["another", "Wet edges"]);
        let back = load(&path).unwrap();
        assert_eq!(back, [fx.clone()]);
        assert_ne!(back[0].uid, fx.uid);

        // Saving under the same name replaces it.
        fx.params.get_mut(&key).unwrap().value = 0.5;
        save(&dir, "Wet edges", std::slice::from_ref(&fx)).unwrap();
        assert_eq!(list(&dir).len(), 2);
        assert_eq!(load(&path).unwrap()[0].params[&key].value, 0.5);

        assert!(list(&root.join("nope")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn chains_and_bad_files() {
        let root = temp_dir("chains");
        let dir = chains_dir(&root);
        save(&dir, "Water/colour", &[Effect::new("edges"), Effect::new("acuarela")]).unwrap();
        let presets = list(&dir);
        assert_eq!(presets[0].name, "Water-colour");
        let kinds: Vec<_> = load(&presets[0].path).unwrap().into_iter().map(|e| e.kind).collect();
        assert_eq!(kinds, ["edges", "acuarela"]);

        std::fs::write(dir.join("broken.ovjfx"), "{").unwrap();
        std::fs::write(dir.join("future.ovjfx"), r#"{"version":99,"effects":[]}"#).unwrap();
        assert!(load(&dir.join("broken.ovjfx")).is_err());
        assert!(load(&dir.join("future.ovjfx")).unwrap_err().contains("newer"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
