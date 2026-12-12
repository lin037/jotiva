pub(crate) mod associations;
pub(crate) struct Native;
mod credentials;
mod host;
mod storage;
mod x11;

pub(crate) use crate::platform::geometry::{pointer, screen_at, visible_screen, window_origin};

pub(crate) fn prepare_caption(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use gtk::prelude::*;
    // GTK recursively calls show_all() whenever Tauri presents a window.
    // Keep the installed accelerators, and let the custom caption own the menu button.
    let target = window.clone();
    window.run_on_main_thread(move || {
        if let Ok(container) = target.default_vbox() {
            for widget in container.children() {
                if widget.is::<gtk::MenuBar>() {
                    widget.set_no_show_all(true);
                    widget.hide();
                }
            }
        }
    })
}

pub(crate) fn clipboard_files() -> Result<Vec<std::path::PathBuf>, String> {
    let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
    Ok(clipboard
        .wait_for_uris()
        .iter()
        .filter_map(|uri| tauri::Url::parse(uri.as_str()).ok()?.to_file_path().ok())
        .collect())
}

impl crate::platform::DesktopIntegration for Native {
    fn app_builder() -> tauri::Builder<tauri::Wry> {
        crate::platform::tauri_std::builder()
    }
    fn startup_files() -> Vec<std::path::PathBuf> {
        crate::platform::tauri_std::startup_files()
    }
    fn system_font_size() -> f64 {
        crate::platform::tauri_std::system_font_size()
    }
    fn prepare_caption(window: &tauri::WebviewWindow) -> tauri::Result<()> {
        prepare_caption(window)
    }
    fn clipboard_files() -> Result<Vec<std::path::PathBuf>, String> {
        clipboard_files()
    }
    async fn choose() -> Result<Option<String>, String> {
        crate::platform::tauri_std::dialogs::choose().await
    }
    async fn choose_css() -> Result<Option<String>, String> {
        crate::platform::tauri_std::dialogs::choose_css().await
    }
    async fn choose_markdown() -> Result<Option<String>, String> {
        crate::platform::tauri_std::dialogs::choose_markdown().await
    }
    fn show_error(message: &str) {
        crate::platform::tauri_std::dialogs::show_error(message)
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

impl crate::platform::tauri_std::Shell for Native {
    fn can_position_windows() -> bool {
        // Read the backend GDK actually selected during startup (also handles XWayland).
        use gtk::glib::prelude::ObjectExt;
        static SUPPORTED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
            gtk::gdk::Display::default()
                .is_some_and(|display| display.type_().name() == "GdkX11Display")
        });
        *SUPPORTED
    }
    fn reveal_in_file_manager(path: &std::path::Path) -> Result<(), String> {
        tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| e.to_string())
    }
}
