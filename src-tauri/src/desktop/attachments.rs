use super::focus::{remember_host, sync_recovery};
use super::presentation::locate;
use super::quick_flow::transition;
use super::*;
use crate::library::LibraryAccess;

pub fn attach_on_activation(window: &WebviewWindow, id: NoteId) -> Result<(), String> {
    let app = window.app_handle();
    if !Native::permission(false) {
        return Err("辅助功能权限已关闭，请重新开始贴靠。".into());
    }
    if !app.library(|data| data.notes.note(id).is_some_and(|note| note.version > 0)) {
        return Err("请先输入并保存正文".into());
    }
    let state = app.state::<Mutex<Desktop>>();
    let previous = state
        .lock()
        .unwrap()
        .attach_next
        .replace((id, window.label().to_owned()));
    if let Some((_, old)) = previous {
        let _ = app.emit_to(
            old.as_str(),
            crate::events::ATTACHMENT_FINISHED,
            Err::<String, _>("已开始另一次关联"),
        );
    }
    Ok(())
}

pub fn cancel_attachment(window: &WebviewWindow) {
    let state = window.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if desktop
        .attach_next
        .as_ref()
        .is_some_and(|(_, label)| label == window.label())
    {
        desktop.attach_next = None;
    }
}

pub fn locate_source(app: &AppHandle, key: &str) -> Result<(), String> {
    let host = app.library(|data| data.notes.live_source(key))?;
    if Native::raise(host).is_some() {
        Ok(())
    } else {
        Err("窗口已关闭或无法激活".into())
    }
}

pub fn close_source(app: &AppHandle, key: &str) -> Result<(), String> {
    let (host, ids) = app.library(|data| data.notes.close_source(key))?;
    if let Some(host) = host {
        Native::unwatch(host);
        app.state::<Mutex<Desktop>>()
            .lock()
            .unwrap()
            .attachments
            .remove(&host);
    }
    association_removed(app, &ids)?;
    sync_recovery(app);
    app.emit(events::NOTES_CHANGED, ())
        .map_err(|e| e.to_string())
}

pub(super) fn association_removed(app: &AppHandle, ids: &[NoteId]) -> Result<(), String> {
    note_windows::retire(app, ids);
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if matches!(desktop.before_search, Mode::Edit(id) | Mode::Summary(id) if ids.contains(&id)) {
        desktop.before_search = Mode::Hidden;
    }
    if matches!(desktop.before_dock, Mode::Edit(id) | Mode::Summary(id) if ids.contains(&id)) {
        desktop.before_dock = Mode::Hidden;
    }
    if desktop.standalone.is_some_and(|id| ids.contains(&id)) {
        desktop.standalone = None;
    }
    let affected = matches!(desktop.mode, Mode::Edit(id) | Mode::Summary(id) if ids.contains(&id));
    let next = desktop.summary(app);
    drop(desktop);
    if affected {
        transition(app, next, false, false)?;
    }
    Ok(())
}

pub fn notes_removed(app: &AppHandle, ids: &[NoteId]) {
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    let mut unused = Vec::new();
    let attachments = &mut desktop.attachments;
    app.library(|data| {
        attachments.retain(|host, item| {
            if item.selected.is_some_and(|id| ids.contains(&id)) {
                item.select(data.notes.latest(*host));
            }
            let keep = item.selected.is_some() || data.notes.is_registered(*host);
            if !keep {
                unused.push(*host);
            }
            keep
        })
    });
    if desktop.main_note.is_some_and(|id| ids.contains(&id)) {
        desktop.main_note = None;
    }
    drop(desktop);
    for host in unused {
        Native::unwatch(host);
    }
    report(association_removed(app, ids));
    sync_recovery(app);
}

// Surface state belongs to the initiating note, including when a child picker submits.
pub fn attachment_context(window: &WebviewWindow, id: NoteId) -> Result<Option<bool>, String> {
    let label = window.label();
    if label == windows::MAIN || windows::document_id(label) == Some(id) {
        return Ok(None);
    }
    let state = window.state::<Mutex<Desktop>>();
    let desktop = state.lock().unwrap();
    if label == windows::QUICK && desktop.current_note() == Some(id) && !desktop.docked {
        return Ok(Some(desktop.mode == Mode::Edit(id)));
    }
    if windows::note_id(label) == Some(id)
        && let Some(note) = desktop.note_windows.get(&id).filter(|w| w.visible)
    {
        return Ok(Some(note.expanded || desktop.dock_note == Some(id)));
    }
    Err("请从当前文档修改便签与窗口".into())
}

pub fn attach_note(
    window: &WebviewWindow,
    id: NoteId,
    choice: Option<u64>,
    source: Option<&str>,
) -> Result<String, String> {
    let app = window.app_handle();
    let expanded = attachment_context(window, id)?;
    let quick = window.label() == windows::QUICK;
    let (host, name) = resolve_target(app, choice, source)?.ok_or("请选择目标窗口")?;
    let attached = app.library(|data| {
        let notes = &mut data.notes;
        let offline_origin = notes.offline_origin(id);
        let previous = notes.host(id).filter(|old| *old != host);
        let key = notes.attach_to_host(id, host, name).map_err(|error| {
            (
                error,
                notes.latest(host).is_none() && !notes.is_registered(host),
            )
        })?;
        let saved = notes.disk_path(id).is_some();
        let previous = previous.map(|h| (h, notes.latest(h), notes.is_registered(h)));
        Ok((offline_origin, previous, saved, key))
    });
    let (offline_origin, previous, saved, key) = attached.map_err(|(error, unused)| {
        if unused {
            Native::unwatch(host);
        }
        error
    })?;
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if let Some(origin) = offline_origin
        && !desktop.note_windows.contains_key(&id)
    {
        let desktop = &mut *desktop;
        app.library(|data| data.layouts.reattach(desktop, origin, id, host));
    }
    let has_window = desktop.note_windows.contains_key(&id);
    let next = desktop.attachments.entry(host).or_default();
    // Re-selecting the same binding must keep its explicit presentation choice.
    if !has_window {
        next.select(Some(id));
    }
    if quick {
        next.expanded = expanded == Some(true);
    }
    let mut mode = None;
    if let Some((host, latest, registered)) = previous {
        let unused = latest.is_none() && !registered;
        if unused {
            desktop.attachments.remove(&host);
        } else if let Some(attachment) = desktop.attachments.get_mut(&host)
            && attachment.selected == Some(id)
        {
            attachment.select(latest);
        }
        let refresh_summary = !quick
            && desktop.target.is_some_and(|target| target.id == host)
            && desktop.mode == Mode::Summary(id);
        mode = refresh_summary.then(|| desktop.summary(app));
    }
    if let Some(w) = desktop.note_windows.get_mut(&id) {
        w.host = Some(host);
    }
    drop(desktop);
    if let Some((host, None, false)) = previous {
        Native::unwatch(host);
    }
    if let Some(mode) = mode {
        report(transition(app, mode, false, false));
    }
    if saved {
        remember_host(app, host);
        sync_recovery(app);
    }
    let _ = app.emit_to(windows::MAIN, events::NOTES_CHANGED, ());
    if quick {
        app.state::<Mutex<Desktop>>().lock().unwrap().standalone = None;
    }
    match expanded {
        Some(true) => locate(app, id)?,
        Some(false) => {
            let state = app.state::<Mutex<Desktop>>();
            let desktop = state.lock().unwrap();
            let active = desktop.active_host;
            let summary = if desktop.pinned == Some(id) {
                Mode::Summary(id)
            } else {
                desktop.summary(app)
            };
            drop(desktop);
            if quick {
                transition(app, summary, false, true)?;
            } else {
                note_windows::follow(app, active, true)?;
            }
        }
        None => {}
    }
    Ok(key)
}

pub(super) fn resolve_target(
    app: &AppHandle,
    choice: Option<u64>,
    source: Option<&str>,
) -> Result<Option<(HostId, String)>, String> {
    match (choice, source) {
        (Some(choice), None) => {
            let host = Native::register_source(choice)?;
            Ok(Some((host.id, host.source())))
        }
        (None, Some(source)) => {
            let host = app.library(|data| data.notes.live_source(source))?;
            Ok(Some((host, String::new())))
        }
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err("一次只能选择一个应用窗口".into()),
    }
}

pub fn create_from_text(
    app: &AppHandle,
    text: String,
    choice: Option<u64>,
    source: Option<&str>,
) -> Result<NoteId, String> {
    if text.trim().is_empty() {
        return Err("文本为空".into());
    }
    let target = resolve_target(app, choice, source)?;
    let created = app.library(|data| {
        let notes = &mut data.notes;
        let id = if let Some(source) = source {
            notes.new_at_source(source).map_err(|error| (error, None))?
        } else if let Some((host, name)) = &target {
            notes.new_note(Some(*host), name.clone())
        } else {
            notes.new_note(None, "Jotiva".into())
        };
        if let Err(error) = notes.save(id, 0, text) {
            notes.discard_empty(id);
            let unused = target
                .as_ref()
                .map(|(host, _)| *host)
                .filter(|host| notes.latest(*host).is_none() && !notes.is_registered(*host));
            return Err((error, unused));
        }
        Ok(id)
    });
    let id = created.map_err(|(error, unused)| {
        if let Some(host) = unused {
            Native::unwatch(host);
        }
        error
    })?;
    if let Some((host, _)) = target {
        remember_host(app, host);
        let state = app.state::<Mutex<Desktop>>();
        let desktop = state.lock().unwrap();
        if matches!(desktop.mode, Mode::Dock(_)) {
            let mode = desktop.mode;
            drop(desktop);
            report(transition(app, mode, false, true));
        }
    }
    let _ = app.emit_to(windows::MAIN, crate::events::FILES_CHANGED, ());
    let _ = app.emit_to(windows::MAIN, events::NOTES_CHANGED, ());
    Ok(id)
}

pub fn float_note(app: &AppHandle, id: NoteId, standalone: bool) -> Result<(), String> {
    let card = app
        .library(|data| data.notes.card(id))
        .ok_or("找不到便签")?;
    if !standalone && card.attached {
        return locate(app, id);
    }
    let position = Native::pointer();
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if let Some(window) = desktop.note_windows.get_mut(&id) {
        window.host = None;
        drop(desktop);
        return note_windows::open(app, id, None, None);
    }
    if desktop.current_note().is_some_and(|current| current != id) {
        drop(desktop);
        return note_windows::open(
            app,
            id,
            None,
            app.get_webview_window(windows::QUICK).as_ref(),
        );
    }
    desktop.target = None;
    desktop.origin = 0;
    desktop.standalone = Some(id);
    desktop.free_layout = Attachment {
        position: Some(position),
        ..Attachment::default()
    };
    drop(desktop);
    transition(app, Mode::Edit(id), true, true)
}

pub fn detach(app: &AppHandle, id: NoteId) -> Result<(), String> {
    let previous = app.library(|data| {
        let notes = &mut data.notes;
        let previous = notes.host(id);
        notes.detach(id)?;
        Ok::<_, String>(previous.map(|host| (host, notes.latest(host), notes.is_registered(host))))
    })?;
    if let Some((host, latest, registered)) = previous {
        let state = app.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        if let Some(attachment) = desktop.attachments.get_mut(&host)
            && attachment.selected == Some(id)
        {
            attachment.select(latest);
        }
        if latest.is_none() && !registered {
            desktop.attachments.remove(&host);
            drop(desktop);
            Native::unwatch(host);
        }
    }
    sync_recovery(app);
    let _ = app.emit_to(windows::MAIN, events::NOTES_CHANGED, ());
    Ok(())
}

pub fn detach_note(app: &AppHandle, id: NoteId) -> Result<(), String> {
    detach(app, id)?;
    float_note(app, id, true)
}

pub fn remove_reference(app: &AppHandle, id: NoteId) -> Result<(), String> {
    detach(app, id)?;
    association_removed(app, &[id])
}

pub fn recall_note(app: &AppHandle, id: NoteId) -> Result<(), String> {
    remove_reference(app, id)?;
    open_main(app, Some(id))
}
