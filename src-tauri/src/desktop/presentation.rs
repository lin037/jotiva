use super::attachments::detach;
use super::focus::on_host_change;
use super::quick_flow::{edit, transition};
use super::*;
use crate::library::LibraryAccess;

pub fn close_quick(window: &WebviewWindow, epoch: u64) -> Result<(), String> {
    if let Some(id) = windows::note_id(window.label()) {
        return note_windows::close(window, id, epoch);
    }
    let app = window.app_handle();
    let state = app.state::<Mutex<Desktop>>();
    let desktop = state.lock().unwrap();
    let quitting = desktop.closing_for_quit.is_some();
    if desktop.epoch != epoch && !quitting {
        return Ok(());
    }
    // The search overlay does not own the document underneath it.
    if !quitting && matches!(desktop.mode, Mode::Search) {
        drop(desktop);
        return dismiss(app);
    }
    let mode = desktop.mode;
    if !quitting && mode == Mode::Dock {
        drop(desktop);
        return super::dock::perform(app, Action::Dock);
    }
    let note = desktop.current_note();
    let return_focus = !quitting && mode != Mode::Hidden;
    let (target, origin) = (desktop.target, desktop.origin);
    let independent = desktop.standalone.is_some();
    drop(desktop);
    if !quitting
        && matches!(mode, Mode::Edit(_))
        && app
            .state::<Mutex<Settings>>()
            .lock()
            .unwrap()
            .preferences
            .notes
            .close
            == crate::settings::Close::Collapse
    {
        return dismiss(app);
    }
    if let Some(id) = note
        && !quitting
        && !independent
    {
        detach(app, id)?;
    }
    crate::platform::Native::destroy_note(window).map_err(|error| error.to_string())?;
    let mut desktop = state.lock().unwrap();

    desktop.mode = Mode::Hidden;
    desktop.before_search = Mode::Hidden;
    desktop.bookmark = None;
    drop(desktop);
    if let Some(id) = note {
        release_note(app, id, true);
    }
    if return_focus {
        restore_host(target, origin);
    }
    Ok(())
}

pub(super) fn restore_host(target: Option<Target>, origin: i32) {
    let raised = target.and_then(|target| Native::raise(target.id)).is_some();
    if !raised && origin != 0 {
        Native::activate(origin);
    }
}

pub fn drag_quick(window: &WebviewWindow) -> Result<(), String> {
    if let Some(id) = windows::note_id(window.label()) {
        if let Some(w) = window
            .state::<Mutex<Desktop>>()
            .lock()
            .unwrap()
            .note_windows
            .get_mut(&id)
        {
            w.dragged = !w.search;
        }
        return window.start_dragging().map_err(|e| e.to_string());
    }
    let state = window.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if desktop.mode == Mode::Hidden || (matches!(desktop.mode, Mode::Summary(_)) && desktop.docked)
    {
        return Ok(());
    }
    if desktop.current_note().is_some() && !desktop.docked {
        desktop.dragged_layout = Some(
            desktop
                .target
                .map_or(LayoutOwner::Independent, |t| LayoutOwner::Host(t.id)),
        );
    }
    drop(desktop);
    window.start_dragging().map_err(|error| error.to_string())
}

#[cfg(any(windows, target_os = "macos"))]
pub extern "C" fn quick_resized(id: NoteId, x: f64, y: f64, width: f64, height: f64) {
    let app = APP.get().expect("native observers started");
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if id != 0 {
        let from_dock = desktop.dock_note == Some(id);
        if let Some(note) = desktop.note_windows.get_mut(&id)
            && !note.search
        {
            note.position = LogicalPosition::new(x, y);
            note.size.record(width, height, note.expanded || from_dock);
        }
        return;
    }
    let edit = matches!(desktop.mode, Mode::Edit(_));
    if !edit && !matches!(desktop.mode, Mode::Summary(_)) || desktop.docked {
        return;
    }
    let layout = if let Some(target) = desktop.target {
        desktop.attachments.entry(target.id).or_default()
    } else {
        &mut desktop.free_layout
    };
    layout.position = Some(LogicalPosition::new(x, y));
    layout.size.record(width, height, edit);
}

pub fn set_pinned(window: &WebviewWindow, id: NoteId, pinned: bool) -> Result<(), String> {
    let app = window.app_handle();
    let state = app.state::<Mutex<Desktop>>();
    let individual = windows::note_id(window.label()) == Some(id);
    let floating = {
        let desktop = state.lock().unwrap();
        if individual {
            desktop
                .note_windows
                .get(&id)
                .ok_or("便签已关闭")?
                .host
                .is_some()
                || pinned
        } else {
            if desktop.current_note() != Some(id) {
                return Err("便签已切换".into());
            }
            desktop.target.is_some() || pinned
        }
    };
    window
        .set_always_on_top(floating)
        .map_err(|e| e.to_string())?;
    Native::note_spaces(window, floating).map_err(|e| e.to_string())?;
    let mut desktop = state.lock().unwrap();
    if individual {
        desktop
            .note_windows
            .get_mut(&id)
            .ok_or("便签已关闭")?
            .pinned = pinned;
    } else if desktop.current_note() == Some(id) {
        desktop.pinned = pinned.then_some(id);
    }
    Ok(())
}

pub fn observe_document_drag(window: &WebviewWindow, started: bool) {
    if windows::is_quick(window.label()) {
        window
            .state::<Mutex<Desktop>>()
            .lock()
            .unwrap()
            .dragging_note = started;
    }
    Native::watch_drag(started);
}

pub fn end_quick_drag(window: &WebviewWindow) {
    observe_document_drag(window, false);
    report(on_host_change(window.app_handle(), 0, false));
}

pub fn dismiss_window(window: &WebviewWindow) -> Result<(), String> {
    if let Some(id) = windows::note_id(window.label()) {
        return note_windows::dismiss(window.app_handle(), id);
    }
    dismiss(window.app_handle())
}

pub fn dismiss(app: &AppHandle) -> Result<(), String> {
    let (mode, target, origin, focus_editor) = {
        let state = app.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        if matches!(desktop.mode, Mode::Search) {
            let mode = std::mem::replace(&mut desktop.before_search, Mode::Hidden);
            match desktop.search_from.take() {
                Some(from) => (mode, (from.id != 0).then_some(from), from.pid, false),
                None => (
                    mode,
                    desktop.target,
                    desktop.origin,
                    matches!(mode, Mode::Edit(_)),
                ),
            }
        } else {
            if let Some(target) = desktop.target {
                desktop.attachments.entry(target.id).or_default().expanded = false;
            }
            let summary = desktop
                .standalone
                .map_or_else(|| desktop.summary(app), Mode::Summary);
            (summary, desktop.target, desktop.origin, false)
        }
    };
    transition(app, mode, focus_editor, false)?;
    if !focus_editor {
        restore_host(target, origin);
    }
    Ok(())
}

pub fn locate_from(window: &WebviewWindow, id: NoteId) -> Result<(), String> {
    let mut previous = None;
    if let Some(own) = windows::note_id(window.label()) {
        let state = window.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        let w = desktop.note_windows.get_mut(&own).ok_or("便签已关闭")?;
        let searching = std::mem::take(&mut w.search);
        let host = w.host;
        if own == id {
            w.expanded = true;
        }
        drop(desktop);
        if own == id && !searching {
            return note_windows::update(window.app_handle(), id, true, true);
        }
        if searching {
            previous = host;
            note_windows::update(window.app_handle(), own, true, false)?;
        }
        if own == id && host.is_none() {
            return note_windows::update(window.app_handle(), id, true, true);
        }
    } else if window.label() == windows::QUICK {
        let state = window.state::<Mutex<Desktop>>();
        let desktop = state.lock().unwrap();
        if desktop.mode == Mode::Search {
            previous = desktop
                .search_from
                .or(desktop.target)
                .map(|target| target.id);
        }
        if matches!(desktop.mode, Mode::Dock) {
            drop(desktop);
            let owner = window.library(|data| data.notes.host(id));
            return note_windows::select_docked(window.app_handle(), id, owner);
        }
        if desktop.mode == Mode::Summary(id) && !desktop.docked {
            drop(desktop);
            return edit(window.app_handle(), id);
        }
    }
    locate_from_host(window.app_handle(), id, previous)
}

pub fn locate(app: &AppHandle, id: NoteId) -> Result<(), String> {
    locate_from_host(app, id, None)
}

fn locate_from_host(app: &AppHandle, id: NoteId, previous: Option<HostId>) -> Result<(), String> {
    {
        let state = app.state::<Mutex<Desktop>>();
        let desktop = state.lock().unwrap();
        if desktop
            .note_windows
            .get(&id)
            .is_some_and(|w| w.host.is_none())
        {
            drop(desktop);
            return note_windows::open(app, id, None, None);
        }
        if desktop.standalone == Some(id) && !matches!(desktop.mode, Mode::Search) {
            drop(desktop);
            return edit(app, id);
        }
    }
    let owner = app.library(|data| data.notes.host(id));
    let Some(owner) = owner else {
        return open_main(app, Some(id));
    };
    let current = Native::focused(false);
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    // Searching inside a note on this host already has the right window behind it.
    let searching_here = current.own_app
        && matches!(desktop.mode, Mode::Search)
        && matches!(desktop.before_search, Mode::Edit(_) | Mode::Summary(_))
        && desktop.pinned.is_none()
        && desktop.target.is_some_and(|target| target.id == owner);
    if current.id == owner {
        desktop.target = Some(current);
    } else if !searching_here {
        drop(desktop);
        let Some(target) = Native::raise(owner) else {
            let target = Native::editor_target_after_denied_raise(owner)
                .ok_or("无法激活贴靠窗口，请重试")?;
            {
                let mut desktop = state.lock().unwrap();
                desktop.pending_locate = None;
                desktop.origin = target.pid;
                desktop.target = Some(target);
            }
            return edit(app, id);
        };
        desktop = state.lock().unwrap();
        // AXRaise acknowledges a request before Workspace transfers keyboard ownership.
        // Resume when the selected document is frontmost and Jotiva has resigned activation.
        desktop.pending_locate = Some(PendingLocate {
            note: id,
            host: target.id,
            pid: target.pid,
            from_pid: current.pid,
            previous: previous.filter(|&host| host != 0 && host != owner),
            requested: Instant::now(),
        });
        drop(desktop);
        return on_host_change(app, 0, false);
    }
    drop(desktop);
    edit(app, id)
}

pub(super) struct Cover {
    pub note: NoteId,
    pub previous: HostId,
    pub destination: HostId,
    pub app: events::CoveringApp,
}

impl Desktop {
    pub(super) fn covering_app(&self, id: NoteId) -> Option<events::CoveringApp> {
        self.cover
            .as_ref()
            .filter(|c| c.note == id)
            .map(|c| c.app.clone())
    }
}

// Only the current editing window may act on a previously verified obstruction.
// The WebView supplies neither a process ID nor a window handle.
pub fn set_cover_hidden(window: &WebviewWindow, epoch: u64, hidden: bool) -> Result<(), String> {
    let state = window.state::<Mutex<Desktop>>();
    let stale = "窗口已变化，请重新搜索";
    let (previous, destination) = {
        let desktop = state.lock().unwrap();
        let cover = desktop.cover.as_ref().ok_or(stale)?;
        let editing = if let Some(id) = windows::note_id(window.label()) {
            id == cover.note
                && desktop.note_windows.get(&id).is_some_and(|w| {
                    w.epoch == epoch
                        && w.visible
                        && w.expanded
                        && !w.search
                        && w.host == Some(cover.destination)
                })
        } else {
            window.label() == windows::QUICK
                && desktop.epoch == epoch
                && desktop.mode == Mode::Edit(cover.note)
                && desktop.target.is_some_and(|t| t.id == cover.destination)
        };
        if !editing || hidden == cover.app.hidden {
            return Err(stale.into());
        }
        (cover.previous, cover.destination)
    };
    if !Native::set_cover_hidden(previous, destination, hidden) {
        return Err(stale.into());
    }
    if let Some(cover) = state.lock().unwrap().cover.as_mut()
        && (cover.previous, cover.destination) == (previous, destination)
    {
        cover.app.hidden = hidden;
    }
    Ok(())
}
