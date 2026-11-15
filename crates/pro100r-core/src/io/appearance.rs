//! The user's appearance preferences, persisted beside the projects.
//!
//! The theme is a user preference, not document data: it is never written into
//! a project file and never enters the undo history. A missing or unreadable
//! settings file falls back to the defaults instead of failing a launch.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::io::storage::{self, SaveError};
use crate::theme::Theme;

/// What the application remembers about its look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: Theme,
}

/// The settings file: `<user data dir>/settings.json`.
pub fn path() -> PathBuf {
    storage::data_dir().join("settings.json")
}

/// Reads the saved appearance, or the defaults when there is nothing readable.
pub fn load() -> Appearance {
    load_from(&path())
}

/// Writes the appearance, creating the data directory when needed.
pub fn save(appearance: Appearance) -> Result<(), SaveError> {
    save_to(&path(), appearance)
}

fn load_from(path: &Path) -> Appearance {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn save_to(path: &Path, appearance: Appearance) -> Result<(), SaveError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| SaveError::Io(error.to_string()))?;
        }
    }
    let json = serde_json::to_string_pretty(&appearance)
        .map_err(|error| SaveError::Serialize(error.to_string()))?;
    std::fs::write(path, json).map_err(|error| SaveError::Io(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "pro100r-appearance-{}-{name}.json",
            std::process::id()
        ))
    }

    #[test]
    fn a_missing_file_falls_back_to_dark() {
        let path = temp_path("missing");
        std::fs::remove_file(&path).ok();
        assert_eq!(load_from(&path), Appearance::default());
        assert_eq!(load_from(&path).theme, Theme::Dark);
    }

    #[test]
    fn the_theme_round_trips_through_the_settings_file() {
        let path = temp_path("round-trip");
        let appearance = Appearance {
            theme: Theme::Light,
        };
        save_to(&path, appearance).expect("the settings file must be writable");
        assert_eq!(load_from(&path), appearance);
        let json = std::fs::read_to_string(&path).unwrap();
        assert!(json.contains("\"light\""), "settings json was {json}");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_unreadable_file_falls_back_to_the_defaults() {
        let path = temp_path("broken");
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load_from(&path), Appearance::default());
        std::fs::remove_file(&path).ok();
    }
}
