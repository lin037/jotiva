use global_hotkey::hotkey::{HotKey as Shortcut, Modifiers};
const EVENT_HOTKEY_EXISTS: i32 = -9878;

use super::ffi::{
    jot_hotkey_register, jot_hotkey_unregister, jot_hotkeys_start, jot_record_shortcut,
};

impl crate::platform::ShortcutBackend for crate::platform::Native {
    fn record(window: Option<&tauri::WebviewWindow>) -> Result<(), String> {
        let window = window
            .map(|w| w.ns_window())
            .transpose()
            .map_err(|e| e.to_string())?
            .unwrap_or(std::ptr::null_mut());
        unsafe { jot_record_shortcut(window, crate::desktop::recorded_shortcut) };
        Ok(())
    }
    fn watch_shortcuts(callback: extern "C" fn(u32, bool)) -> Result<(), String> {
        let status = unsafe { jot_hotkeys_start(callback) };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("无法监听系统快捷键（macOS {status}）"))
        }
    }
    fn register(key: Shortcut) -> Result<(), String> {
        let code = super::ffi::to_cstring(&key.key.to_string())?;
        let mut modifiers = 0;
        for (mask, flag) in [
            (1, Modifiers::CONTROL),
            (2, Modifiers::SHIFT),
            (4, Modifiers::ALT),
            (8, Modifiers::SUPER),
        ] {
            if key.mods.contains(flag) {
                modifiers |= mask;
            }
        }
        let status = unsafe { jot_hotkey_register(key.id(), code.as_ptr(), modifiers) };
        match status {
            0 => Ok(()),
            EVENT_HOTKEY_EXISTS => Err(format!("{key} 已被其他应用独占登记")),
            _ => Err(format!("{key} 注册失败（macOS {status}）")),
        }
    }
    fn unregister(keys: impl IntoIterator<Item = Shortcut>) -> Result<(), String> {
        for key in keys {
            let status = unsafe { jot_hotkey_unregister(key.id()) };
            if status != 0 {
                return Err(format!("{key} 注销失败（macOS {status}）"));
            }
        }
        Ok(())
    }
}
