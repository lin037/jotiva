use crate::library::LibraryAccess;
use crate::platform::{HostBackend, Native};
use crate::{desktop, events, host, windows};

use crate::library::notes::{NoteId, SourceGroup};
use crate::settings::shortcuts::Action;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[tauri::command]
pub(crate) fn quick_view(window: WebviewWindow) -> events::QuickView {
    desktop::quick_flow::quick_view(window.app_handle(), window.label())
}

#[tauri::command]
pub(crate) fn quick_presented(window: WebviewWindow, epoch: u64) -> Result<(), String> {
    desktop::quick_flow::quick_presented(&window, epoch)
}

#[tauri::command]
pub(crate) async fn set_cover_hidden(
    window: WebviewWindow,
    epoch: u64,
    hidden: bool,
) -> Result<(), String> {
    windows::on_main_thread(move || desktop::presentation::set_cover_hidden(&window, epoch, hidden))
        .await
}

#[tauri::command]
pub(crate) async fn shortcut(app: AppHandle, action: Action) -> Result<(), String> {
    windows::on_main_thread(move || desktop::dock::perform(&app, action)).await
}

#[tauri::command]
pub(crate) async fn show_find(window: WebviewWindow) -> Result<(), String> {
    windows::on_main_thread(move || desktop::find_from(&window)).await
}

#[tauri::command]
pub(crate) async fn new_quick(window: WebviewWindow, epoch: u64) -> Result<(), String> {
    desktop::quick_flow::create_quick(window.app_handle().clone(), window.label().into(), epoch)
        .await
}

#[tauri::command]
pub(crate) fn dismiss_quick(window: WebviewWindow) -> Result<(), String> {
    desktop::presentation::dismiss_window(&window)
}

#[tauri::command]
pub(crate) fn close_quick(window: WebviewWindow, epoch: u64) -> Result<(), String> {
    if !windows::is_quick(window.label()) {
        return Err("只有便签窗口可以确认便签关闭".into());
    }
    desktop::presentation::close_quick(&window, epoch)
}

#[tauri::command]
pub(crate) fn drag_window(window: WebviewWindow) -> Result<(), String> {
    match window.label() {
        label if windows::is_quick(label) => desktop::presentation::drag_quick(&window),
        windows::MAIN => window.start_dragging().map_err(|error| error.to_string()),
        _ => Err("此窗口使用系统标题栏".into()),
    }
}

#[tauri::command]
pub(crate) async fn locate(window: WebviewWindow, id: NoteId) -> Result<(), String> {
    windows::on_main_thread(move || desktop::presentation::locate_from(&window, id)).await
}

#[tauri::command]
pub(crate) fn quick_inactive(
    window: WebviewWindow,
    epoch: u64,
    bookmark: Option<events::QuickBookmark>,
) {
    desktop::quick_flow::suspend(&window, epoch, bookmark);
}

#[tauri::command]
pub(crate) async fn list_sources(app: AppHandle) -> Result<Vec<SourceGroup>, String> {
    tauri::async_runtime::spawn_blocking(move || app.library(|data| data.notes.sources()))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn source_choices(
    window: WebviewWindow,
) -> Result<Option<Vec<host::SourceChoice>>, String> {
    Native::sources(window.label()).await
}

#[tauri::command]
pub(crate) fn clear_source_choices(window: WebviewWindow) {
    Native::clear_sources(window.label());
}

#[tauri::command]
pub(crate) fn register_source(app: AppHandle, choice: u64) -> Result<String, String> {
    let target = Native::register_source(choice)?;
    let (result, unused) = app.library(|data| {
        let result = data.notes.register_source(target.id, target.source());
        let unused = result.is_err() && data.notes.latest(target.id).is_none();
        (result, unused)
    });
    if unused {
        Native::unwatch(target.id);
    }
    if result.is_ok() {
        desktop::focus::remember_host(&app, target.id);
    }
    result
}

#[tauri::command]
pub(crate) async fn show_attachment_picker(
    window: WebviewWindow,
    id: NoteId,
) -> Result<(), String> {
    windows::on_main_thread(move || {
        desktop::attachments::attachment_context(&window, id)?;
        windows::attachment_picker(&window, id).map_err(|error| error.to_string())
    })
    .await
}

#[tauri::command]
pub(crate) async fn attach_note(
    window: WebviewWindow,
    id: NoteId,
    choice: Option<u64>,
    source: Option<String>,
) -> Result<String, String> {
    windows::on_main_thread(move || {
        if let Some((note, label)) = windows::picker_owner(window.label()) {
            if note != id {
                return Err("请选择当前便签的目标窗口".into());
            }
            let owner = window
                .app_handle()
                .get_webview_window(label)
                .ok_or("发起关联的窗口已关闭")?;
            let key = desktop::attachments::attach_note(&owner, id, choice, source.as_deref())?;
            if label == windows::MAIN {
                let _ = owner.emit(crate::events::SOURCE_ATTACHED, &key);
            }
            Ok(key)
        } else {
            desktop::attachments::attach_note(&window, id, choice, source.as_deref())
        }
    })
    .await
}

#[tauri::command]
pub(crate) async fn create_from_text(
    app: AppHandle,
    text: String,
    choice: Option<u64>,
    source: Option<String>,
) -> Result<NoteId, String> {
    windows::on_main_thread(move || {
        desktop::attachments::create_from_text(&app, text, choice, source.as_deref())
    })
    .await
}

#[tauri::command]
pub(crate) async fn float_note(app: AppHandle, id: NoteId, standalone: bool) -> Result<(), String> {
    windows::on_main_thread(move || desktop::attachments::float_note(&app, id, standalone)).await
}

#[tauri::command]
pub(crate) async fn remove_reference(app: AppHandle, id: NoteId) -> Result<(), String> {
    windows::on_main_thread(move || desktop::attachments::remove_reference(&app, id)).await
}

#[tauri::command]
pub(crate) async fn recall_note(app: AppHandle, id: NoteId) -> Result<(), String> {
    windows::on_main_thread(move || desktop::attachments::recall_note(&app, id)).await
}

#[tauri::command]
pub(crate) fn observe_document_drag(window: WebviewWindow, started: bool) {
    if windows::is_quick(window.label()) && !started {
        desktop::presentation::end_quick_drag(&window);
    } else {
        desktop::presentation::observe_document_drag(&window, started);
    }
}

#[tauri::command]
pub(crate) fn attach_on_activation(window: WebviewWindow, id: NoteId) -> Result<(), String> {
    desktop::attachments::attach_on_activation(&window, id)
}

#[tauri::command]
pub(crate) fn cancel_attachment(window: WebviewWindow) {
    desktop::attachments::cancel_attachment(&window);
}

#[tauri::command]
pub(crate) fn close_source(app: AppHandle, key: String) -> Result<(), String> {
    desktop::attachments::close_source(&app, &key)
}

#[tauri::command]
pub(crate) async fn locate_source(app: AppHandle, key: String) -> Result<(), String> {
    windows::on_main_thread(move || desktop::attachments::locate_source(&app, &key)).await
}

#[tauri::command]
pub(crate) fn detach_note(app: AppHandle, id: NoteId) -> Result<(), String> {
    desktop::attachments::detach_note(&app, id)
}

#[tauri::command]
pub(crate) fn pin_quick(window: WebviewWindow, id: NoteId, pinned: bool) -> Result<(), String> {
    if !windows::is_quick(window.label()) {
        return Err("请从便签切换置顶".into());
    }
    desktop::presentation::set_pinned(&window, id, pinned)
}

#[tauri::command]
pub(crate) fn source_at_drop(window: WebviewWindow) -> Result<host::DropTarget, String> {
    if window.label() != windows::MAIN
        && !windows::is_quick(window.label())
        && windows::picker_owner(window.label()).is_none()
    {
        return Err("请从文件树或便签浮窗拖出文档".into());
    }
    Native::source_at_drop()
}
