pub mod appearance;
pub mod filing;
pub mod shortcuts;

use std::{collections::BTreeMap, fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::storage::write_json;
use shortcuts::{Bindings, Capture};

const STANDALONE_KEY: &str = "Alt+Shift+Space";

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    #[default]
    Right,
    Left,
}
#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Close {
    #[default]
    Dismiss,
    Collapse,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct NotePreferences {
    pub dock_edge: Edge,
    pub close: Close,
}
impl Default for NotePreferences {
    fn default() -> Self {
        Self {
            dock_edge: Edge::Right,
            close: Close::Dismiss,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    #[serde(default)]
    pub notes: NotePreferences,
    pub hide_dock_when_closed: bool,
    pub open_workspace: Option<String>,
    pub quick: Option<String>,
    pub search: Option<String>,
    pub standalone: Option<String>,
    pub focus_note: Option<String>,
    pub dock: Option<String>,
    #[serde(default)]
    pub local: BTreeMap<String, Option<String>>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            notes: NotePreferences::default(),
            hide_dock_when_closed: false,
            open_workspace: None,
            quick: Some("Control+Shift+Space".into()),
            search: Some("Control+Shift+KeyK".into()),
            standalone: Some(STANDALONE_KEY.into()),
            focus_note: Some("Control+Shift+KeyJ".into()),
            dock: Some("Control+Shift+KeyD".into()),
            local: BTreeMap::new(),
        }
    }
}

#[derive(Clone)]
pub struct Settings {
    file: PathBuf,
    pub preferences: Preferences,
    pub bindings: Bindings,
    pub shortcut_error: Option<String>,
    pub capture: Capture,
}

impl Settings {
    pub fn load(file: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let mut preferences: Preferences = match fs::read(&file) {
            Ok(content) => serde_json::from_slice(&content)?,
            Err(err) if err.kind() == io::ErrorKind::NotFound => Preferences::default(),
            Err(err) => return Err(err.into()),
        };
        // The active-notes scope now uses the regular search shortcut.
        preferences.local.remove("overview");
        let bindings = Bindings::parse(&preferences)?;
        bindings.preserve_custom_shortcuts(&mut preferences);
        Ok(Self {
            file,
            preferences,
            bindings,
            shortcut_error: None,
            capture: Capture::default(),
        })
    }

    pub fn update_windows(
        &mut self,
        notes: NotePreferences,
        hide_dock_when_closed: bool,
    ) -> Result<(), String> {
        let next = Preferences {
            notes,
            hide_dock_when_closed,
            ..self.preferences.clone()
        };
        write_json(&self.file, &next).map_err(|e| e.to_string())?;
        self.preferences = next;
        Ok(())
    }

    pub fn update(&mut self, preferences: Preferences) -> Result<(), String> {
        let next = Bindings::parse(&preferences)?;
        let previous_installed = self.shortcut_error.is_none();
        if previous_installed {
            next.replace(&self.bindings)?;
        } else {
            next.install()?;
        }
        if let Err(error) = write_json(&self.file, &preferences) {
            let restore = if previous_installed {
                self.bindings.replace(&next)
            } else {
                next.remove()
            };
            restore.map_err(|restore| format!("{error}。恢复快捷键失败：{restore}"))?;
            return Err(error.to_string());
        }
        self.preferences = preferences;
        self.bindings = next;
        self.shortcut_error = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_hiding_is_opt_in_and_survives_window_updates() {
        let file = std::env::temp_dir().join(format!("jot-tray-{}.json", uuid::Uuid::new_v4()));
        fs::write(&file, r#"{"quick":null}"#).unwrap();
        let mut settings = Settings::load(file.clone()).unwrap();
        assert!(!settings.preferences.hide_dock_when_closed);
        assert!(settings.preferences.open_workspace.is_none());
        settings
            .update_windows(NotePreferences::default(), true)
            .unwrap();
        let mut settings = Settings::load(file.clone()).unwrap();
        assert!(settings.preferences.hide_dock_when_closed);
        assert!(settings.preferences.quick.is_none());
        settings
            .update_windows(NotePreferences::default(), false)
            .unwrap();
        assert!(
            !Settings::load(file.clone())
                .unwrap()
                .preferences
                .hide_dock_when_closed
        );
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn loading_settings_discards_the_retired_overview_shortcut() {
        let file =
            std::env::temp_dir().join(format!("jot-shortcuts-{}.json", uuid::Uuid::new_v4()));
        fs::write(
            &file,
            r#"{"search":null,"local":{"overview":"Control+Shift+F8","search":null}}"#,
        )
        .unwrap();
        let settings = Settings::load(file.clone());
        fs::remove_file(file).unwrap();
        let preferences = settings.unwrap().preferences;
        assert_eq!(preferences.local, BTreeMap::from([("search".into(), None)]));
        shortcuts::validate_local(&preferences).unwrap();
    }
}
