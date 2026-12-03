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
    app: tauri::AppHandle,
    names: Vec<String>,
    destination: Option<crate::library::workspace::ImportDestination>,
) -> Result<(), String> {
    crate::platform::file_drop::open_dropped_markdown(app, names, destination).await
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn system_window_menu(window: tauri::WebviewWindow) -> Result<(), String> {
    crate::platform::system_window_menu(window).await
}
