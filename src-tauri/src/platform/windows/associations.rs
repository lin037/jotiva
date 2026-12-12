use crate::platform::associations::Association;

pub(crate) async fn file_associations(change: Option<String>) -> Result<Vec<Association>, String> {
    // Windows requires the user to choose the handler in Default Apps.
    if change.as_deref() == Some("system") {
        tauri_plugin_opener::open_url("ms-settings:defaultapps", None::<&str>)
            .map_err(|e| e.to_string())?;
    }
    Ok(Vec::new())
}
