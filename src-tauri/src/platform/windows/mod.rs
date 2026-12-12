pub(crate) mod associations;
pub(crate) struct Native;
mod credentials;
mod host;
mod storage;

pub(crate) use crate::platform::geometry::{pointer, screen_at, visible_screen, window_origin};

mod explorer;
use explorer::clipboard_files;

pub(crate) fn prepare_caption(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    window.hide_menu()
}

pub(crate) async fn system_window_menu(window: tauri::WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::*};
    crate::windows::on_main_thread(move || {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as _;
        // Ask USER32 for the localized system menu of this exact window.
        unsafe {
            let menu = GetSystemMenu(hwnd, 0);
            let mut point = POINT::default();
            if menu.is_null() || GetCursorPos(&mut point) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let maximized = IsZoomed(hwnd) != 0;
            for (id, enabled) in [
                (SC_RESTORE, maximized),
                (SC_MAXIMIZE, !maximized),
                (SC_MOVE, !maximized),
                (SC_SIZE, !maximized),
            ] {
                EnableMenuItem(menu, id, if enabled { MF_ENABLED } else { MF_GRAYED });
            }
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            if command != 0 && PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
        }
        Ok(())
    })
    .await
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
        true
    }
    fn reveal_in_file_manager(path: &std::path::Path) -> Result<(), String> {
        explorer::reveal_in_file_manager(path)
    }
}
