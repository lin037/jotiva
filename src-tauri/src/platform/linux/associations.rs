use crate::platform::associations::{Association, group_to_change, groups};
use gtk::{
    gio::{AppInfo, prelude::*},
    glib,
};

pub(crate) async fn file_associations(change: Option<String>) -> Result<Vec<Association>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let groups = groups();
        let change = group_to_change(&groups, change.as_deref())?;
        // Match the installed desktop entry by executable, not its translated name.
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        let image = std::env::var_os("APPIMAGE").and_then(|path| std::fs::canonicalize(path).ok());
        groups
            .into_iter()
            .enumerate()
            .map(|(index, group)| {
                let mime = group.mime_type.ok_or("Missing MIME type")?;
                let installed = AppInfo::all_for_type(&mime).into_iter().find(|app| {
                    glib::find_program_in_path(app.executable())
                        .and_then(|path| path.canonicalize().ok())
                        .is_some_and(|path| path == executable || Some(&path) == image.as_ref())
                });
                if change == Some(index) {
                    installed
                        .as_ref()
                        .ok_or("Missing desktop entry")?
                        .set_as_default_for_type(&mime)
                        .map_err(|e| e.to_string())?;
                }
                let current = AppInfo::default_for_type(&mime, false);
                Ok(Association {
                    extensions: group.ext.into_iter().map(|ext| ext.0).collect(),
                    is_default: installed
                        .as_ref()
                        .zip(current.as_ref())
                        .is_some_and(|(app, default)| app.equal(default)),
                    available: installed.is_some(),
                    current: current.map(|app| app.display_name().to_string()),
                })
            })
            .collect::<Result<Vec<_>, String>>()
    })
    .await
    .map_err(|e| e.to_string())?
}
