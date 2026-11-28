use crate::library::workspace::{ImportDestination, drop_documents, is_document};
use std::path::PathBuf;
use tauri::AppHandle;

unsafe extern "C" {
    fn jot_pasteboard_file_paths(dragging: bool) -> *mut std::ffi::c_char;
    fn free(pointer: *mut std::ffi::c_void);
}

pub(super) fn pasteboard_paths(dragging: bool) -> Result<Vec<PathBuf>, String> {
    let raw = unsafe { jot_pasteboard_file_paths(dragging) };
    if raw.is_null() {
        return Err("无法读取文件列表".into());
    }
    let paths =
        serde_json::from_slice::<Vec<PathBuf>>(unsafe { std::ffi::CStr::from_ptr(raw) }.to_bytes());
    unsafe { free(raw.cast()) };
    paths.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_dropped_markdown(
    app: AppHandle,
    names: Vec<String>,
    destination: Option<ImportDestination>,
) -> Result<(), String> {
    let paths = crate::windows::on_main_thread(|| pasteboard_paths(true)).await?;
    let paths: Vec<_> = paths.into_iter().filter(|p| is_document(p)).collect();
    let mut received: Vec<_> = paths
        .iter()
        .filter_map(|p| p.file_name()?.to_str())
        .collect();
    received.sort_unstable();
    let mut names = names;
    names.sort_unstable();
    if paths.is_empty() || received != names {
        return Err("无法确认这次拖入的文件，请重新拖放".into());
    }
    drop_documents(app, paths, destination).await
}
