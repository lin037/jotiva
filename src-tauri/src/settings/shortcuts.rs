use global_hotkey::hotkey::{Code, HotKey as Shortcut, Modifiers};
use serde::Deserialize;

use super::Preferences;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Quick,
    Standalone,
    FocusNote,
    Search,
    Dock,
}

pub struct Bindings(Vec<(Action, Shortcut)>);

#[derive(Deserialize)]
pub struct Command {
    pub id: String,
    pub label: String,
    pub key: Option<String>,
    #[serde(rename = "desktopKey")]
    desktop_key: Option<String>,
    pub menu: Option<String>,
}

pub fn commands() -> &'static [Command] {
    static COMMANDS: std::sync::OnceLock<Vec<Command>> = std::sync::OnceLock::new();
    COMMANDS.get_or_init(|| {
        [
            include_str!("../../../src/desktop/shortcut-commands.json"),
            include_str!("../../../src/desktop/shortcut-editor.json"),
        ]
        .into_iter()
        .flat_map(|json| {
            serde_json::from_str::<Vec<Command>>(json).expect("invalid shortcut catalog")
        })
        .map(|mut command| {
            if !crate::platform::MACOS && command.desktop_key.is_some() {
                command.key = command.desktop_key.take()
            }
            command.key = command
                .key
                .map(|key| key.replace("Primary", primary_name()));
            command
        })
        .collect()
    })
}

impl Command {
    pub fn key<'a>(&'a self, preferences: &'a Preferences) -> Option<&'a str> {
        preferences
            .local
            .get(&self.id)
            .unwrap_or(&self.key)
            .as_deref()
    }
}

pub fn validate_local(preferences: &Preferences) -> Result<(), String> {
    use std::collections::HashMap;
    let mut used = HashMap::new();
    for id in preferences.local.keys() {
        if !commands().iter().any(|command| command.id == *id) {
            return Err(format!("未知快捷键命令：{id}"));
        }
    }
    for (label, key) in [
        ("新建全局便签", preferences.quick.as_ref()),
        ("为当前应用新建贴靠便签", preferences.standalone.as_ref()),
        ("切到当前应用的便签", preferences.focus_note.as_ref()),
        ("查找便签和文档", preferences.search.as_ref()),
        ("靠边收起 / 展开", preferences.dock.as_ref()),
    ] {
        if let Some(raw) = key {
            let parsed = raw.parse::<Shortcut>().map_err(|error| error.to_string())?;
            if reserved(parsed) {
                return Err(format!("“{label}”的组合已用于系统或键盘导航，请换一组"));
            }
            used.insert(parsed.id(), label);
        }
    }
    for command in commands() {
        let Some(raw) = command.key(preferences) else {
            continue;
        };
        let key = raw
            .parse::<Shortcut>()
            .map_err(|_| format!("“{}”的组合键无效", command.label))?;
        if preferences.local.contains_key(&command.id) {
            let function = key
                .key
                .to_string()
                .strip_prefix('F')
                .and_then(|n| n.parse::<u8>().ok())
                .is_some_and(|n| (1..=20).contains(&n));
            if !function
                && !key
                    .mods
                    .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
            {
                return Err(format!("“{}”需要带修饰键的组合或功能键", command.label));
            }
            if reserved(key) {
                return Err(format!(
                    "“{}”的组合已用于系统或键盘导航，请换一组",
                    command.label
                ));
            }
        }
        if let Some(other) = used.insert(key.id(), command.label.as_str()) {
            return Err(format!("“{}”与“{other}”使用了相同的快捷键", command.label));
        }
    }
    Ok(())
}

fn primary_name() -> &'static str {
    if crate::platform::MACOS {
        "Super"
    } else {
        "Control"
    }
}
fn reserved(key: Shortcut) -> bool {
    let mods = key.mods;
    if !crate::platform::MACOS {
        return (mods == (Modifiers::CONTROL | Modifiers::SHIFT) && key.key == Code::KeyZ)
            || (mods == Modifiers::CONTROL && key.key == Code::Space)
            || (mods == Modifiers::CONTROL
                && matches!(
                    key.key,
                    Code::KeyC | Code::KeyV | Code::KeyX | Code::KeyA | Code::KeyZ | Code::KeyY
                ))
            || (mods == Modifiers::ALT && matches!(key.key, Code::Tab | Code::F4))
            || mods.contains(Modifiers::SUPER)
            || (mods.is_empty() && matches!(key.key, Code::F2 | Code::F6 | Code::Delete));
    }
    (key.key == Code::Space && (mods == Modifiers::CONTROL || mods == Modifiers::SUPER))
        || (mods.contains(Modifiers::CONTROL | Modifiers::ALT) && !mods.contains(Modifiers::SUPER))
        || (key.key == Code::Tab && mods == Modifiers::SUPER)
        || (key.key == Code::F6 && !mods.intersects(Modifiers::CONTROL | Modifiers::SUPER))
        || (key.key == Code::F2 && mods.is_empty())
        || (matches!(
            key.key,
            Code::KeyA | Code::KeyC | Code::KeyV | Code::KeyX | Code::KeyH | Code::KeyM
        ) && mods == Modifiers::SUPER)
        || (key.key == Code::KeyZ
            && (mods == Modifiers::SUPER || mods == (Modifiers::SUPER | Modifiers::SHIFT)))
        || (key.key == Code::KeyH && mods == (Modifiers::SUPER | Modifiers::ALT))
        || (key.key == Code::Backspace && mods == Modifiers::SUPER)
}

pub use crate::platform::shortcuts::{record, watch};
use crate::platform::shortcuts::{register, unregister};

impl Bindings {
    // A newly introduced default must not claim a key the user already assigned.
    pub fn preserve_tab_overrides(&self, preferences: &mut Preferences) {
        for command in commands().iter().filter(|c| {
            c.key.is_some()
                && matches!(
                    c.id.as_str(),
                    "nextTab"
                        | "previousTab"
                        | "returnHost"
                        | "format.link"
                        | "search.next"
                        | "search.previous"
                        | "search.replace"
                        | "selection.next-occurrence"
                        | "command.palette"
                )
                || c.id.starts_with("format.heading-")
        }) {
            if preferences.local.contains_key(&command.id) {
                continue;
            }
            let default = command.key.as_deref().unwrap().parse::<Shortcut>().unwrap();
            let taken = self.0.iter().any(|(_, key)| *key == default)
                || preferences
                    .local
                    .values()
                    .flatten()
                    .any(|raw| raw.parse::<Shortcut>().ok() == Some(default));
            if taken {
                preferences.local.insert(command.id.clone(), None);
            }
        }
    }

    pub fn parse(preferences: &Preferences) -> Result<Self, String> {
        let mut bindings = Vec::new();
        for (action, value) in [
            (Action::Quick, preferences.quick.as_deref()),
            (Action::Search, preferences.search.as_deref()),
            (Action::Standalone, preferences.standalone.as_deref()),
            (Action::FocusNote, preferences.focus_note.as_deref()),
            (Action::Dock, preferences.dock.as_deref()),
        ] {
            let Some(value) = value else { continue };
            let key = value
                .parse::<Shortcut>()
                .map_err(|error| error.to_string())?;
            if !key
                .mods
                .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
            {
                return Err("全局快捷键至少需要 Ctrl、Alt 或系统主修饰键中的一项".into());
            }
            let reserved_space =
                key.key == Code::Space && matches!(key.mods, Modifiers::CONTROL | Modifiers::SUPER);
            let reserved_system = if crate::platform::MACOS {
                key.mods.contains(Modifiers::CONTROL | Modifiers::ALT)
                    && !key.mods.contains(Modifiers::SUPER)
            } else {
                key.key == Code::F4 && key.mods == Modifiers::ALT
            };
            if reserved_space || reserved_system {
                return Err("请保留系统导航和输入法快捷键".into());
            }
            if bindings.iter().any(|(_, other)| other == &key) {
                return Err("全局快捷键需要使用不同的组合".into());
            }
            bindings.push((action, key));
        }
        Ok(Self(bindings))
    }

    pub fn get(&self, id: u32) -> Option<(Action, Shortcut)> {
        self.0.iter().find(|(_, key)| key.id() == id).copied()
    }

    pub fn install(&self) -> Result<(), String> {
        self.apply(None)
    }

    pub fn replace(&self, previous: &Self) -> Result<(), String> {
        self.apply(Some(previous))
    }

    pub fn remove(&self) -> Result<(), String> {
        unregister(self.0.iter().map(|(_, key)| *key))
    }

    fn apply(&self, previous: Option<&Self>) -> Result<(), String> {
        let added = self
            .0
            .iter()
            .map(|(_, key)| *key)
            .filter(|key| previous.is_none_or(|old| old.get(key.id()).is_none()));
        let mut installed = Vec::new();
        for key in added {
            if let Err(error) = register(key) {
                unregister(installed)
                    .map_err(|restore| format!("{error}。撤回注册失败：{restore}"))?;
                return Err(error);
            }
            installed.push(key);
        }
        if let Some(old) = previous {
            let removed = old
                .0
                .iter()
                .map(|(_, key)| *key)
                .filter(|key| self.get(key.id()).is_none());
            if let Err(error) = unregister(removed) {
                unregister(installed)
                    .map_err(|restore| format!("{error}。撤回注册失败：{restore}"))?;
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_capture_can_register_a_separate_global_key() {
        let raw = r#"{"quick":"Control+Shift+Space","standalone":"Control+Shift+F12"}"#;
        let preferences = serde_json::from_str(raw).unwrap();
        let key: Shortcut = "Control+Shift+F12".parse().unwrap();
        assert!(
            Bindings::parse(&preferences)
                .unwrap()
                .get(key.id())
                .is_some()
        );
    }

    #[test]
    fn existing_preferences_and_local_defaults_are_compatible() {
        let mut preferences: Preferences =
            serde_json::from_str(r#"{"quick":"Control+Shift+Space","search":null,"dock":null}"#)
                .unwrap();
        validate_local(&preferences).unwrap();
        assert!(preferences.local.is_empty());
        let open = commands()
            .iter()
            .find(|command| command.menu.as_deref() == Some("jot-open-file"))
            .unwrap();
        assert_eq!(
            open.key(&preferences),
            Some(format!("{}+KeyO", primary_name()).as_str())
        );
        preferences.local.insert(
            open.id.clone(),
            Some(format!("{}+Shift+F12", primary_name())),
        );
        validate_local(&preferences).unwrap();
        let saved: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&preferences).unwrap()).unwrap();
        assert_eq!(
            open.key(&saved),
            Some(format!("{}+Shift+F12", primary_name()).as_str())
        );
        preferences.local.insert(open.id.clone(), None);
        assert_eq!(open.key(&preferences), None);
        assert!(validate_local(&preferences).is_ok());
    }

    #[test]
    fn an_older_global_binding_does_not_block_loading_the_library() {
        let path =
            std::env::temp_dir().join(format!("jot-shortcuts-legacy-{}.json", std::process::id()));
        use std::io::Write;
        std::fs::File::create_new(&path)
            .unwrap()
            .write_all(br#"{"quick":"Command+O","search":null,"dock":null}"#)
            .unwrap();
        let loaded = crate::settings::Settings::load(path.clone()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.preferences.standalone.as_deref(), Some("Command+O"));
        assert!(loaded.preferences.local.is_empty());
        assert!(validate_local(&loaded.preferences).is_err());
    }

    #[test]
    fn existing_tab_shortcut_overrides_survive_the_switch_to_display_order() {
        let file = std::env::temp_dir().join(format!("jot-tab-keys-{}.json", uuid::Uuid::new_v4()));
        for key in [Some("Control+KeyJ"), None] {
            let mut preferences = Preferences::default();
            preferences
                .local
                .insert("previousDocument".into(), key.map(str::to_owned));
            preferences
                .local
                .insert("search".into(), Some("Ctrl+Shift+Tab".into()));
            crate::storage::write_json(&file, &preferences).unwrap();
            let restored = crate::settings::Settings::load(file.clone())
                .unwrap()
                .preferences;
            assert_eq!(restored.local["nextTab"].as_deref(), key);
            assert_eq!(restored.local["previousTab"], None);
            assert_eq!(restored.local["search"].as_deref(), Some("Ctrl+Shift+Tab"));
            assert!(!restored.local.contains_key("previousDocument"));
            assert!(validate_local(&restored).is_ok());
        }
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn local_conflicts_include_menu_commands_global_aliases_and_standard_editing() {
        let mut preferences = Preferences::default();
        for key in [
            "Super+KeyO",
            "Ctrl+Shift+Space",
            "Super+KeyC",
            "Super+KeyZ",
            "F6",
            "Ctrl+Space",
            "KeyA",
        ] {
            preferences.local.insert("save".into(), Some(key.into()));
            assert!(validate_local(&preferences).is_err(), "accepted {key}");
        }
        preferences.local.clear();
        preferences.search = Some("Command+C".into());
        assert!(validate_local(&preferences).is_err());
        preferences.search = None;
        preferences.local.insert("madeUpAction".into(), None);
        assert!(validate_local(&preferences).is_err());
    }

    #[test]
    fn default_global_capture_keys() {
        let preferences = Preferences::default();
        let bindings = Bindings::parse(&preferences).unwrap();
        validate_local(&preferences).unwrap();
        let quick = "Control+Shift+Space".parse::<Shortcut>().unwrap();
        let independent = "Alt+Shift+Space".parse::<Shortcut>().unwrap();
        assert!(matches!(bindings.get(quick.id()), Some((Action::Quick, _))));
        assert!(matches!(
            bindings.get(independent.id()),
            Some((Action::Standalone, _))
        ));
    }

    #[test]
    fn standalone_upgrade_respects_existing_keys() {
        let file = std::env::temp_dir().join(format!("jot-global-{}.json", uuid::Uuid::new_v4()));
        for (old, global, attached) in [
            (
                r#"{"quick":"Control+Shift+Space"}"#,
                Some("Control+Shift+Space"),
                Some("Alt+Shift+Space"),
            ),
            (
                r#"{"quick":"Control+Shift+Space","standalone":null}"#,
                None,
                Some("Control+Shift+Space"),
            ),
            (
                r#"{"quick":"Control+Shift+Space","standalone":"Control+KeyJ"}"#,
                Some("Control+KeyJ"),
                Some("Control+Shift+Space"),
            ),
            (
                r#"{"quick":"Shift+Alt+Space"}"#,
                None,
                Some("Shift+Alt+Space"),
            ),
            (
                r#"{"quick":"Ctrl+KeyJ","local":{"save":"Shift+Alt+Space"}}"#,
                None,
                Some("Ctrl+KeyJ"),
            ),
        ] {
            std::fs::write(&file, old).unwrap();
            let loaded = crate::settings::Settings::load(file.clone()).unwrap();
            assert_eq!(loaded.preferences.quick.as_deref(), global, "{old}");
            assert_eq!(loaded.preferences.standalone.as_deref(), attached, "{old}");
            validate_local(&loaded.preferences).unwrap();
        }
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn new_global_defaults_respect_saved_assignments_and_explicitly_cleared_keys() {
        let file = std::env::temp_dir().join(format!("jot-keys-{}.json", uuid::Uuid::new_v4()));
        std::fs::write(
            &file,
            r#"{"quick":"Ctrl+Shift+J","local":{"settings":"Ctrl+Shift+K"}}"#,
        )
        .unwrap();
        let loaded = crate::settings::Settings::load(file.clone()).unwrap();
        assert!(loaded.preferences.search.is_none());
        assert!(loaded.preferences.focus_note.is_none());
        assert_eq!(
            loaded.preferences.dock.as_deref(),
            Some("Control+Shift+KeyD")
        );
        let saved = Preferences {
            dock: None,
            ..loaded.preferences
        };
        std::fs::write(&file, serde_json::to_vec(&saved).unwrap()).unwrap();
        assert!(
            crate::settings::Settings::load(file.clone())
                .unwrap()
                .preferences
                .dock
                .is_none()
        );
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn duplicate_aliases_and_system_combinations_are_rejected() {
        let mut preferences = Preferences {
            search: Some("Ctrl+Shift+Space".into()),
            ..Preferences::default()
        };
        assert!(Bindings::parse(&preferences).is_err());
        let reserved = if crate::platform::MACOS {
            "Ctrl+Alt+J"
        } else {
            "Alt+F4"
        };
        for key in ["Ctrl+Space", "Super+Space", reserved, "Shift+J", "J"] {
            preferences.search = Some(key.into());
            assert!(Bindings::parse(&preferences).is_err(), "accepted {key}");
        }
        preferences.search = Some("Ctrl+Shift+F8".into());
        assert_eq!(Bindings::parse(&preferences).unwrap().0.len(), 5);
    }
}
