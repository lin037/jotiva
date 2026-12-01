use crate::library::LibraryAccess;
use crate::platform::{HostBackend, Native, WindowPlatform};
use crate::{desktop, i18n, library, menus, windows};

use crate::library::notes::NoteId;
use tauri::{AppHandle, Manager, WebviewWindow};

use super::notes::read_card;

#[tauri::command]
pub(crate) fn initial_note(app: AppHandle) -> Option<NoteId> {
    desktop::main_note(&app)
}

#[tauri::command]
pub(crate) async fn show_main(app: AppHandle, id: Option<NoteId>) -> Result<(), String> {
    windows::on_main_thread(move || desktop::open_main(&app, id)).await
}

#[tauri::command]
pub(crate) async fn open_document_window(app: AppHandle, id: Option<NoteId>) -> Result<(), String> {
    if desktop::quitting(&app) {
        return Ok(());
    }
    match id {
        Some(id) => show_document(&app, id),
        None => {
            let id = library::file_actions::create_archive_note(
                app.clone(),
                None,
                i18n::t("未命名").into(),
            )
            .await?;
            show_document_with_name(&app, id, true)
        }
    }
}

pub(crate) fn show_document(app: &AppHandle, id: NoteId) -> Result<(), String> {
    show_document_with_name(app, id, false)
}

fn show_document_with_name(app: &AppHandle, id: NoteId, name_on_open: bool) -> Result<(), String> {
    let card = read_card(app.clone(), id)?;
    let label = format!("document-{id}");
    desktop::retain_editor(app, &label, id);
    if let Err(error) = windows::document(app, id, &card.title, name_on_open) {
        if app.get_webview_window(&label).is_none() {
            desktop::release_editor(app, &label, id);
        }
        return Err(error.to_string());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn return_to_host(window: WebviewWindow, id: Option<NoteId>) -> Result<(), String> {
    if windows::is_quick(window.label())
        && let Some(id) = id
    {
        let owner = window.library(|data| data.notes.host(id));
        if let Some(owner) = owner {
            Native::raise(owner).ok_or("关联应用已关闭")?;
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn tile_document(window: WebviewWindow, id: NoteId) -> Result<(), String> {
    windows::on_main_thread(move || tile_from(&window, id)).await
}

fn tile_from(window: &WebviewWindow, id: NoteId) -> Result<(), String> {
    let app = window.app_handle();
    if window.label() != windows::MAIN && windows::document_id(window.label()) != Some(id) {
        return Err("请从文档窗口并排编辑".into());
    }
    let id = if window.label() == windows::MAIN {
        desktop::recent_document(app).unwrap_or(id)
    } else {
        id
    };
    let title = app
        .library(|data| data.notes.card(id))
        .ok_or("文档已关闭")?
        .title;
    if app.get_webview_window(windows::MAIN).is_none() {
        desktop::open_main(app, Some(id))?;
    }
    windows::document(app, id, &title, false).map_err(|e| e.to_string())?;
    let main = app
        .get_webview_window(windows::MAIN)
        .ok_or("主窗口已关闭")?;
    let document = app
        .get_webview_window(&format!("document-{id}"))
        .ok_or("文档窗口已关闭")?;
    crate::platform::Native::tile(window, &main, &document).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn show_settings(
    app: AppHandle,
    section: Option<windows::SettingsSection>,
) -> Result<(), String> {
    windows::on_main_thread(move || open_settings(&app, section)).await
}

pub(crate) fn open_settings(
    app: &AppHandle,
    section: Option<windows::SettingsSection>,
) -> Result<(), String> {
    if desktop::quitting(app) {
        return Ok(());
    }
    windows::settings(app, section).map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn close_editor_window(window: WebviewWindow) -> Result<(), String> {
    if window.label() != windows::MAIN && windows::document_id(window.label()).is_none() {
        return Err("此窗口有独立的关闭流程".into());
    }
    window.destroy().map_err(|err| err.to_string())
}

#[tauri::command]
pub(crate) fn document_menu(
    window: WebviewWindow,
    storage: menus::DocumentStorage,
    mode: String,
    exists: bool,
    editable: bool,
    attached: bool,
) -> Result<(), String> {
    menus::document_changed(
        window.app_handle(),
        window.label(),
        menus::Document {
            storage,
            mode,
            exists,
            editable,
            attached,
        },
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn quit(app: AppHandle) -> Result<(), String> {
    desktop::request_quit(&app)
}

#[tauri::command]
pub(crate) fn cancel_quit(app: AppHandle) {
    desktop::cancel_quit(&app);
}
