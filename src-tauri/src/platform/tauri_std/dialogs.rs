use tauri_plugin_dialog::{DialogExt, FilePath};
async fn pick(filter: Option<(&str, &[&str])>) -> Result<Option<String>, String> {
    let (send, recv) = tokio::sync::oneshot::channel();
    let done = move |path: Option<FilePath>| {
        let _ = send.send(path);
    };
    let dialog = crate::desktop::app().dialog().file();
    if let Some((name, extensions)) = filter {
        dialog.add_filter(name, extensions).pick_file(done)
    } else {
        dialog.pick_folder(done)
    }
    recv.await
        .map_err(|e| e.to_string())?
        .map(|p| {
            p.into_path()
                .map(|p| p.to_string_lossy().into_owned())
                .map_err(|e| e.to_string())
        })
        .transpose()
}
pub async fn choose() -> Result<Option<String>, String> {
    pick(None).await
}
pub async fn choose_markdown() -> Result<Option<String>, String> {
    pick(Some((
        "Markdown / TXT",
        crate::library::workspace::DOCUMENT_EXTENSIONS,
    )))
    .await
}
pub async fn choose_docx() -> Result<Option<String>, String> {
    pick(Some(("Word", &["docx"]))).await
}
pub async fn choose_css() -> Result<Option<String>, String> {
    pick(Some(("CSS", &["css"]))).await
}

pub async fn choose_export(
    directory: Option<std::path::PathBuf>,
    name: String,
    extension: Option<&'static str>,
) -> Result<Option<std::path::PathBuf>, String> {
    let (send, recv) = tokio::sync::oneshot::channel();
    let done = move |path: Option<FilePath>| {
        let _ = send.send(path);
    };
    let mut dialog = crate::desktop::app().dialog().file();
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    if let Some(extension) = extension {
        dialog
            .set_file_name(&name)
            .add_filter(extension.to_ascii_uppercase(), &[extension])
            .save_file(done);
    } else {
        dialog.pick_folder(done);
    }
    recv.await
        .map_err(|error| error.to_string())?
        .map(|path| path.into_path().map_err(|error| error.to_string()))
        .transpose()
}
pub fn show_error(message: &str) {
    crate::desktop::app().dialog().message(message).show(|_| {});
}
