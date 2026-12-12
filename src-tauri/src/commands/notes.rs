use crate::library::LibraryAccess;
use crate::platform::DesktopIntegration;
use crate::{desktop, events};

use crate::library::{
    folders::{Folder, FolderId, FolderInput},
    notes::{Card, HostId, MoveResult, Note, NoteId, Page, RecoveryNote, Scope, SearchPage},
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[tauri::command]
pub(crate) async fn list_notes(
    app: AppHandle,
    query: String,
    offset: usize,
    scope: Option<Scope>,
) -> Result<Page, String> {
    tauri::async_runtime::spawn_blocking(move || {
        read_note_index(&app, |notes| notes.list(&query, offset, scope.as_ref()))
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn search_notes(
    app: AppHandle,
    query: String,
    host: Option<HostId>,
    page: usize,
) -> Result<SearchPage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        read_note_index(&app, |notes| notes.search(&query, host, page))
    })
    .await
    .map_err(|error| error.to_string())
}

fn read_note_index<T: Send>(
    app: &AppHandle,
    read: impl FnOnce(&crate::library::notes::Notes) -> T + Send,
) -> T {
    let (output, changed) = app.library(|data| {
        let changed = data.notes.reconcile_if_due();
        (read(&data.notes), changed)
    });
    if changed {
        let _ = app.emit(events::NOTES_CHANGED, ());
    }
    output
}

#[tauri::command]
pub(crate) async fn list_recovery_notes(app: AppHandle) -> Result<Vec<RecoveryNote>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (items, changed) = app.library(|data| {
            let changed = data.notes.reconcile_disk();
            (data.notes.recovery_notes(), changed)
        });
        if changed {
            let _ = app.emit(events::NOTES_CHANGED, ());
        }
        items
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn locate_recovery_note(app: AppHandle, id: NoteId) -> Result<bool, String> {
    let Some(path) = crate::platform::Native::choose_markdown().await? else {
        return Ok(false);
    };
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        handle.library(|data| data.notes.locate_recovery(id, std::path::Path::new(&path)))
    })
    .await
    .map_err(|error| error.to_string())??;
    let _ = app.emit(events::FILES_CHANGED, ());
    let _ = app.emit(events::NOTES_CHANGED, id);
    Ok(true)
}

#[tauri::command]
pub(crate) async fn restore_recovery_note(app: AppHandle, id: NoteId) -> Result<NoteId, String> {
    let handle = app.clone();
    let copy = tauri::async_runtime::spawn_blocking(move || {
        handle.library(|data| data.notes.restore_recovery(id))
    })
    .await
    .map_err(|error| error.to_string())??;
    let _ = app.emit(events::FILES_CHANGED, ());
    let _ = app.emit(events::NOTES_CHANGED, ());
    Ok(copy)
}

#[tauri::command]
pub(crate) async fn forget_recovery_note(app: AppHandle, id: NoteId) -> Result<(), String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        handle.library(|data| data.notes.forget_recovery(id))
    })
    .await
    .map_err(|error| error.to_string())??;
    crate::library::file_actions::notify(&app, vec![id], false);
    Ok(())
}

#[tauri::command]
pub(crate) fn inbox_directory(app: AppHandle) -> std::path::PathBuf {
    app.library(|data| data.notes.inbox_directory())
}

#[tauri::command]
pub(crate) fn list_folders(app: AppHandle) -> Vec<Folder> {
    app.library(|data| data.folders.list())
}

#[tauri::command]
pub(crate) async fn choose_folder() -> Result<Option<String>, String> {
    crate::platform::Native::choose().await
}

#[tauri::command]
pub(crate) async fn save_folder(app: AppHandle, input: FolderInput) -> Result<Folder, String> {
    let handle = app.clone();
    let saved = tauri::async_runtime::spawn_blocking(move || {
        handle.library(|data| {
            let has_documents = input.id.is_some_and(|id| data.notes.has_folder(id));
            data.folders.save(input, has_documents)
        })
    })
    .await
    .map_err(|error| error.to_string())??;
    let _ = app.emit(events::FOLDERS_CHANGED, ());
    Ok(saved)
}

#[tauri::command]
pub(crate) async fn move_note(
    app: AppHandle,
    id: NoteId,
    folder: Option<FolderId>,
) -> Result<MoveResult, String> {
    let handle = app.clone();
    let moved = tauri::async_runtime::spawn_blocking(move || {
        handle.library(|data| {
            let target = folder.map(|id| data.folders.destination(id)).transpose()?;
            let moved = data.notes.move_to(id, target)?;
            data.filing.manually_moved(id);
            Ok::<_, String>(moved)
        })
    })
    .await
    .map_err(|error| error.to_string())??;
    let _ = app.emit(crate::events::FILES_CHANGED, ());
    let _ = app.emit(events::NOTES_CHANGED, id);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || desktop::note_saved(&handle, id));
    Ok(moved)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpenNote {
    #[serde(flatten)]
    note: Note,
    #[serde(skip_serializing_if = "Option::is_none")]
    filing_ticket: Option<u64>,
    file_unavailable: bool,
}

fn read_editor_revision<T: Send>(
    app: &AppHandle,
    id: NoteId,
    select: impl FnOnce(&Note) -> T + Send,
) -> Result<T, String> {
    let (output, changed) = app.library(|data| {
        let (note, changed) = data.notes.refresh_from_disk(id)?;
        Ok::<_, String>((select(note), changed))
    })?;
    if changed {
        let _ = app.emit(events::NOTES_CHANGED, id);
    }
    Ok(output)
}

#[tauri::command]
pub(crate) async fn read_note(app: AppHandle, id: NoteId) -> Result<OpenNote, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let note = read_editor_revision(&app, id, Note::clone)?;
        let filing_ticket = app.library(|data| data.filing.pending_for_edit(id, note.version));
        Ok(OpenNote {
            note,
            filing_ticket,
            file_unavailable: false,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn open_editor_note(
    window: WebviewWindow,
    id: NoteId,
) -> Result<OpenNote, String> {
    desktop::retain_editor(window.app_handle(), window.label(), id);
    let app = window.app_handle().clone();
    match read_note(app.clone(), id).await {
        Ok(open) => Ok(open),
        Err(error) => tauri::async_runtime::spawn_blocking(move || {
            let note = app
                .library(|data| data.notes.missing_file_snapshot(id))
                .ok_or(error)?;
            Ok(OpenNote {
                note,
                filing_ticket: None,
                file_unavailable: true,
            })
        })
        .await
        .map_err(|error| error.to_string())?,
    }
}

#[tauri::command]
pub(crate) async fn refresh_editor_note(
    app: AppHandle,
    id: NoteId,
    version: u64,
    cached: Option<bool>,
) -> Result<Option<Note>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if cached.unwrap_or(false) {
            return app.library(|data| {
                let card = data.notes.card(id).ok_or("找不到便签")?;
                Ok((card.version > version)
                    .then(|| data.notes.note(id))
                    .flatten())
            });
        }
        read_editor_revision(&app, id, |note| {
            (note.version > version).then(|| note.clone())
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) fn read_card(app: AppHandle, id: NoteId) -> Result<Card, String> {
    app.library(|data| data.notes.card(id))
        .ok_or_else(|| "找不到便签".into())
}

#[tauri::command]
pub(crate) fn new_note(app: AppHandle) -> NoteId {
    app.library(|data| data.notes.new_note(None, "Jotiva".into()))
}

#[tauri::command]
pub(crate) fn release_note(window: WebviewWindow, id: NoteId) {
    desktop::release_editor(window.app_handle(), window.label(), id);
}

#[tauri::command]
pub(crate) async fn save_note(
    app: AppHandle,
    id: NoteId,
    version: u64,
    markdown: String,
) -> Result<u64, String> {
    let handle = app.clone();
    let (saved, path_changed) = tauri::async_runtime::spawn_blocking(move || {
        handle.library(|data| {
            let notes = &mut data.notes;
            let path = notes.disk_path(id).map(std::path::Path::to_path_buf);
            let saved = notes.save(id, version, markdown)?;
            Ok::<_, String>((saved, notes.disk_path(id) != path.as_deref()))
        })
    })
    .await
    .map_err(|err| err.to_string())??;
    if saved != version {
        // The first save can add a source to the tree. Later edits only change a document.
        if path_changed {
            let _ = app.emit(crate::events::FILES_CHANGED, ());
        }
        let _ = app.emit(events::NOTES_CHANGED, (version != 0).then_some(id));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || desktop::note_saved(&handle, id));
    }
    Ok(saved)
}
