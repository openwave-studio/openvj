//! Small per-machine preferences kept in openVJ's settings folder.

use std::path::PathBuf;

/// openVJ's settings folder: `~/Library/Application Support/openVJ` on macOS,
/// `%APPDATA%\openVJ` on Windows, `$XDG_CONFIG_HOME/openvj` elsewhere.
pub fn settings_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        Some(home?.join("Library/Application Support/openVJ"))
    } else if cfg!(windows) {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("openVJ"))
    } else {
        Some(
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| home.map(|h| h.join(".config")))?
                .join("openvj"),
        )
    }
}

/// The layouts in the LAYOUT menu, in menu order (see ui/layouts.slint).
const LAYOUTS: [&str; 4] = ["mixer", "player", "synthesis", "discover"];

fn prefs_file() -> Option<PathBuf> {
    Some(settings_dir()?.join("preferences.json"))
}

fn read() -> serde_json::Map<String, serde_json::Value> {
    prefs_file()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| match v {
            serde_json::Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default()
}

fn layout_index(name: &str) -> i32 {
    LAYOUTS.iter().position(|l| *l == name).unwrap_or(0) as i32
}

/// The layout used last time (0 Mixer, 1 Player, 2 Synthesis, 3 Discover); Mixer the first time.
pub fn layout() -> i32 {
    read().get("layout").and_then(|v| v.as_str()).map_or(0, layout_index)
}

/// Remembers the layout for next launch, keeping any other preferences in the file.
pub fn set_layout(index: i32) {
    let name = LAYOUTS.get(index.max(0) as usize).copied().unwrap_or(LAYOUTS[0]);
    set("layout", name.into());
}

/// An on/off preference, off when it was never set.
pub fn flag(key: &str) -> bool {
    read().get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// A saved number, `None` when unset.
pub fn number(key: &str) -> Option<f64> {
    read().get(key).and_then(|v| v.as_f64())
}

/// Remembers a number for next launch.
pub fn set_number(key: &str, value: f64) {
    set(key, value.into());
}

/// Remembers an on/off preference for next launch.
pub fn set_flag(key: &str, on: bool) {
    set(key, on.into());
}

/// Folders the Synthesis media browser shows, in the order they were added.
/// A saved text preference, empty when unset.
pub fn text(key: &str) -> String {
    read().get(key).and_then(|v| v.as_str()).unwrap_or_default().to_owned()
}

pub fn set_text(key: &str, value: &str) {
    set(key, serde_json::Value::String(value.to_owned()));
}

pub fn media_folders() -> Vec<PathBuf> {
    read()
        .get("media_folders")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str()).map(PathBuf::from).collect())
        .unwrap_or_default()
}

/// Remembers the media browser's folders for next launch.
pub fn set_media_folders(folders: &[PathBuf]) {
    let list = folders.iter().map(|f| serde_json::Value::from(f.to_string_lossy().into_owned())).collect();
    set("media_folders", serde_json::Value::Array(list));
}

/// Sets one preference, keeping the others in the file.
fn set(key: &str, value: serde_json::Value) {
    let Some(path) = prefs_file() else { return };
    let mut prefs = read();
    prefs.insert(key.into(), value);
    let bytes = serde_json::to_vec_pretty(&serde_json::Value::Object(prefs)).unwrap_or_default();
    let result = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, bytes));
    if let Err(e) = result {
        eprintln!("openVJ: could not save preferences to {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_names_map_to_menu_order() {
        assert_eq!(layout_index("mixer"), 0);
        assert_eq!(layout_index("player"), 1);
        assert_eq!(layout_index("synthesis"), 2);
        assert_eq!(layout_index("discover"), 3);
        assert_eq!(layout_index("something-else"), 0);
    }
}
