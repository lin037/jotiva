pub(crate) mod associations;
pub(crate) struct Native;
mod credentials;
pub mod dialogs;
mod ffi;
pub mod file_drop;
mod files;
mod host;
pub mod menu;
pub mod shortcuts;
mod storage;
pub mod window;
pub fn builder() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default().plugin(tauri_nspanel::init())
}
pub fn startup_files() -> Vec<std::path::PathBuf> {
    Vec::new()
}
use self::ffi::jot_system_font_size;
pub fn system_font_size() -> f64 {
    unsafe { jot_system_font_size() }
}

pub(crate) use host::{pointer, screen_at, visible_screen, window_origin};

pub(crate) fn prepare_caption(_: &tauri::WebviewWindow) -> tauri::Result<()> {
    Ok(())
}

pub(crate) fn clipboard_files() -> Result<Vec<std::path::PathBuf>, String> {
    file_drop::pasteboard_paths(false)
}

impl crate::platform::DesktopIntegration for Native {
    fn app_builder() -> tauri::Builder<tauri::Wry> {
        builder()
    }
    fn startup_files() -> Vec<std::path::PathBuf> {
        startup_files()
    }
    fn system_font_size() -> f64 {
        system_font_size()
    }
    fn prepare_caption(window: &tauri::WebviewWindow) -> tauri::Result<()> {
        prepare_caption(window)
    }
    fn clipboard_files() -> Result<Vec<std::path::PathBuf>, String> {
        clipboard_files()
    }
    async fn choose() -> Result<Option<String>, String> {
        dialogs::choose().await
    }
    async fn choose_css() -> Result<Option<String>, String> {
        dialogs::choose_css().await
    }
    async fn choose_markdown() -> Result<Option<String>, String> {
        dialogs::choose_markdown().await
    }
    fn show_error(message: &str) {
        dialogs::show_error(message)
    }
    fn pointer() -> tauri::LogicalPosition<f64> {
        pointer()
    }
    fn screen_at(at: tauri::LogicalPosition<f64>) -> crate::host::Rect {
        screen_at(at)
    }
    fn visible_screen() -> crate::host::Rect {
        visible_screen()
    }
    fn window_origin(window: &tauri::WebviewWindow) -> tauri::Result<tauri::LogicalPosition<f64>> {
        window_origin(window)
    }
}
