//! What FileDeck keeps on disk for the interface (docs/einrichtung.md, section 4):
//! settings in ~/.config/filedeck/config.toml (appearance, language), the window's state in
//! ~/.local/state/filedeck/ui.json (widths, what is folded). Both as plain key → value maps; the
//! interface owns the keys.

use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback))
}

pub fn config_file() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("filedeck/config.toml")
}

pub fn state_file() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("filedeck/ui.json")
}

/// A key → value file, read once and written on every change (the file is small).
pub struct Store {
    path: PathBuf,
    toml: bool,
    values: Mutex<Map<String, Value>>,
}

impl Store {
    pub fn open(path: PathBuf) -> Self {
        let toml = path.extension().is_some_and(|e| e == "toml");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let values = if toml {
            toml::from_str::<toml::Table>(&text)
                .ok()
                .and_then(|t| serde_json::to_value(t).ok())
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default()
        } else {
            serde_json::from_str(&text).unwrap_or_default()
        };
        Self { path, toml, values: Mutex::new(values) }
    }

    pub fn all(&self) -> Map<String, Value> {
        self.values.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Sets a key; `null` removes it (TOML has no null).
    pub fn set(&self, key: &str, value: Value) -> Result<(), String> {
        let mut values = self.values.lock().unwrap_or_else(|p| p.into_inner());
        if value.is_null() {
            values.remove(key);
        } else {
            values.insert(key.to_owned(), value);
        }
        let text = if self.toml {
            toml::to_string_pretty(&*values).map_err(|e| e.to_string())?
        } else {
            serde_json::to_string_pretty(&*values).map_err(|e| e.to_string())?
        };
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // Written beside and moved into place: a crash never leaves half a file
        let part = self.path.with_extension("part");
        std::fs::write(&part, text).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &self.path).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_round_trip_and_removal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let store = Store::open(path.clone());
        store.set("language", Value::from("de")).unwrap();
        store.set("appearance", serde_json::json!({ "theme": "auto", "style": "calm" })).unwrap();
        let again = Store::open(path.clone());
        assert_eq!(again.all()["language"], "de");
        assert_eq!(again.all()["appearance"]["style"], "calm");
        again.set("language", Value::Null).unwrap();
        assert!(!Store::open(path).all().contains_key("language"));
    }
}
