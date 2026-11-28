pub mod appearance;
pub mod filing;
pub mod shortcuts;

use std::{collections::BTreeMap, fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::storage::write_json;
use shortcuts::Bindings;

const STANDALONE_KEY: &str = "Alt+Shift+Space";

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub quick: String,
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
            quick: "Control+Shift+Space".into(),
            search: None,
            standalone: Some(STANDALONE_KEY.into()),
            focus_note: None,
            dock: None,
            local: BTreeMap::new(),
        }
    }
}

pub struct Settings {
    file: PathBuf,
    pub preferences: Preferences,
    pub bindings: Bindings,
    pub shortcut_error: Option<String>,
    pub recording: bool,
}

impl Settings {
    pub fn load(file: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let mut preferences: Preferences = match fs::read(&file) {
            Ok(content) => {
                let saved: serde_json::Value = serde_json::from_slice(&content)?;
                let add_standalone = saved.get("standalone").is_none();
                let mut preferences: Preferences = serde_json::from_value(saved)?;
                if add_standalone {
                    let key = STANDALONE_KEY.parse::<global_hotkey::hotkey::HotKey>()?;
                    let global = Bindings::parse(&preferences)?;
                    let taken = preferences
                        .local
                        .values()
                        .flatten()
                        .any(|value| value.parse().ok() == Some(key));
                    if global.get(key.id()).is_none() && !taken {
                        preferences.standalone = Some(STANDALONE_KEY.into());
                    }
                }
                preferences
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => Preferences::default(),
            Err(err) => return Err(err.into()),
        };
        // The quick-note menu now uses the registered global shortcut.
        preferences.local.remove("quickNote");
        if let Some(key) = preferences.local.remove("previousDocument") {
            preferences.local.entry("nextTab".into()).or_insert(key);
        }
        let bindings = Bindings::parse(&preferences)?;
        bindings.preserve_tab_overrides(&mut preferences);
        Ok(Self {
            file,
            preferences,
            bindings,
            shortcut_error: None,
            recording: false,
        })
    }

    pub fn install(&mut self) {
        self.shortcut_error = self.bindings.install().err();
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
