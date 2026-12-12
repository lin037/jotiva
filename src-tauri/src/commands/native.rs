#[cfg(target_os = "macos")]
use tauri::Manager;

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn context_menu(
    window: tauri::WebviewWindow,
    labels: Vec<Option<String>>,
    checked_index: Option<isize>,
    x: f64,
    y: f64,
) -> Result<Option<usize>, String> {
    crate::platform::menu::context_menu(window, labels, checked_index, x, y)
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    crate::platform::menu::copy_text(text)
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn open_dropped_markdown(
    window: tauri::WebviewWindow,
    names: Vec<String>,
    destination: Option<crate::library::workspace::ImportDestination>,
    add_folders: Option<bool>,
) -> Result<(), String> {
    let add_folders = window.label() == crate::windows::MAIN && add_folders.unwrap_or(false);
    crate::platform::file_drop::open_dropped_markdown(
        window.app_handle().clone(),
        names,
        destination,
        add_folders,
    )
    .await
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn system_window_menu(window: tauri::WebviewWindow) -> Result<(), String> {
    crate::platform::system_window_menu(window).await
}
