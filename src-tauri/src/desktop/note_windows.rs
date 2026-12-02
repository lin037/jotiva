use crate::library::LibraryAccess;
use crate::platform::DesktopIntegration;
use crate::platform::WindowPlatform;
// Extra notes have stable native window identities. A hidden WebView
// may be reclaimed without losing the note's host, geometry or presentation.
use super::*;
use tauri::LogicalSize;

pub(super) struct NoteWindow {
    pub host: Option<HostId>,
    pub expanded: bool,
    pub pinned: bool,
    pub visible: bool,
    pub dragged: bool,
    pub search: Option<bool>,
    pub position: LogicalPosition<f64>,
    pub size: NoteSize,
    pub epoch: u64,
    pub(super) focus: Option<bool>,
    painted: Option<bool>,
    cursor: Option<events::Cursor>,
    idle: Option<JoinHandle<()>>,
}

impl NoteWindow {
    pub(super) fn new(
        host: Option<HostId>,
        position: LogicalPosition<f64>,
        expanded: bool,
    ) -> Self {
        Self {
            host,
            expanded,
            pinned: false,
            visible: false,
            dragged: false,
            search: None,
            position,
            size: NoteSize::default(),
            epoch: 0,
            focus: None,
            painted: None,
            cursor: None,
            idle: None,
        }
    }

    pub fn needs_visibility(&self, active: Option<HostId>, docked: bool) -> bool {
        // While docked, following the host must not reopen a pinned note the user put away.
        self.host.is_none()
            || (self.pinned && (!docked || self.visible))
            || (self.host == active && !docked)
    }

    pub fn view(&self, id: NoteId, notes: &Notes, from_dock: bool) -> QuickView {
        let view = if !self.visible {
            View::Hidden
        } else if let Some(tiled) = self.search {
            View::Search {
                tiled,
                host: self.host,
            }
        } else if self.expanded || from_dock {
            View::Edit {
                id,
                cursor: self.cursor.clone(),
                pinned: self.pinned,
                standalone: self.host.is_none(),
                source: notes.card(id).filter(|c| c.attached).map(|c| c.source),
            }
        } else {
            notes.card(id).map_or(View::Hidden, |note| View::Summary {
                note,
                pinned: self.pinned,
            })
        };
        QuickView {
            epoch: self.epoch,
            view,
        }
    }
}

pub(super) fn open(
    app: &AppHandle,
    id: NoteId,
    host: Option<HostId>,
    parent: Option<&WebviewWindow>,
) -> Result<(), String> {
    let state = app.state::<Mutex<Desktop>>();
    if !state.lock().unwrap().note_windows.contains_key(&id) {
        let screen = {
            let desktop = state.lock().unwrap();
            desktop
                .active_host
                .or(desktop.target)
                .filter(|t| Some(t.id) == host)
                .map(|t| t.screen)
        };
        let position = if let Some(parent) = parent {
            let at = crate::platform::Native::window_origin(parent).map_err(|e| e.to_string())?;
            let size = parent
                .outer_size()
                .map_err(|e| e.to_string())?
                .to_logical::<f64>(parent.scale_factor().map_err(|e| e.to_string())?);
            let mut occupied: Vec<_> = state
                .lock()
                .unwrap()
                .note_windows
                .values()
                .filter(|w| w.visible)
                .map(|w| w.position)
                .collect();
            if parent.label() != windows::QUICK
                && let Some(primary) = app.get_webview_window(windows::QUICK)
                && primary.is_visible().map_err(|e| e.to_string())?
            {
                occupied.push(
                    crate::platform::Native::window_origin(&primary).map_err(|e| e.to_string())?,
                );
            }
            let scale = app.library(|data| data.appearance.scale()).max(1.0);
            if let Some(target) = screen
                && crate::platform::Native::screen_at(at) != target
            {
                windows::default_note_position(target, scale)
            } else {
                windows::beside(
                    at,
                    size,
                    LogicalSize::new(384. * scale, 352. * scale),
                    crate::platform::Native::screen_at(at),
                    &occupied,
                )
            }
        } else if let Some(screen) = screen {
            let scale = app.library(|data| data.appearance.scale()).max(1.0);
            windows::default_note_position(screen, scale)
        } else {
            crate::platform::Native::pointer()
        };
        state
            .lock()
            .unwrap()
            .note_windows
            .insert(id, NoteWindow::new(host, position, true));
    }
    if let Some(note) = state.lock().unwrap().note_windows.get_mut(&id) {
        note.expanded = true;
        note.search = None;
    }
    update(app, id, true, true)
}

pub(super) fn select_docked(
    app: &AppHandle,
    id: NoteId,
    owner: Option<HostId>,
) -> Result<(), String> {
    let pointer = Native::pointer();
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    let previous = desktop.dock_note.take();
    if previous == Some(id) {
        drop(desktop);
        return update(app, id, false, false);
    }
    if !desktop.note_windows.contains_key(&id) {
        let layout = owner.and_then(|host| desktop.attachments.get(&host));
        let position = layout.and_then(|layout| layout.position).unwrap_or(pointer);
        let mut note = NoteWindow::new(
            owner,
            position,
            layout.is_some_and(|layout| layout.selected == Some(id) && layout.expanded),
        );
        if let Some(layout) = layout {
            note.size = layout.size;
        }
        desktop.note_windows.insert(id, note);
    }
    desktop.dock_note = Some(id);
    drop(desktop);
    if let Some(other) = previous {
        update(app, other, false, false)?;
    }
    update(app, id, true, true)
}

pub(super) fn update(
    app: &AppHandle,
    id: NoteId,
    visible: bool,
    focus: bool,
) -> Result<(), String> {
    let label = windows::note_label(id);
    let state = app.state::<Mutex<Desktop>>();
    let dragged = state
        .lock()
        .unwrap()
        .note_windows
        .get(&id)
        .is_some_and(|note| note.dragged);
    let position = if dragged {
        app.get_webview_window(&label)
            .map(|window| Native::window_origin(&window))
            .transpose()
            .map_err(|e| e.to_string())?
    } else {
        None
    };
    let (view, floating, warm) = {
        let mut desktop = state.lock().unwrap();
        let from_dock = desktop.dock_note == Some(id);
        let Some(note) = desktop.note_windows.get_mut(&id) else {
            return Ok(());
        };
        if dragged && note.dragged {
            if let Some(position) = position {
                note.position = position;
            }
            note.dragged = false;
        }
        if let Some(idle) = note.idle.take() {
            idle.abort();
        }
        let warm =
            visible && note.search.is_none() && note.painted == Some(note.expanded || from_dock);
        if visible && !warm {
            note.painted = None;
        }
        note.epoch += 1;
        note.visible = visible;
        note.focus = visible.then_some(focus || note.focus == Some(true));
        (
            app.library(|data| note.view(id, &data.notes, from_dock)),
            note.host.is_some() || note.pinned || note.search.is_some(),
            warm,
        )
    };
    if visible {
        let window = windows::quick_window(app, &label, id).map_err(|e| e.to_string())?;
        if window.is_always_on_top().map_err(|e| e.to_string())? != floating {
            window
                .set_always_on_top(floating)
                .map_err(|e| e.to_string())?;
        }
        if warm {
            presented(&window, id, view.epoch)?;
        }
    } else if let Some(window) = app.get_webview_window(&label) {
        window.hide().map_err(|e| e.to_string())?;
    }
    app.emit_to(label.as_str(), events::QUICK_VIEW, view)
        .map_err(|e| e.to_string())
}

pub(super) fn presented(window: &WebviewWindow, id: NoteId, epoch: u64) -> Result<(), String> {
    let state = window.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    let from_dock = desktop.dock_note == Some(id);
    let Some(note) = desktop.note_windows.get_mut(&id) else {
        return Ok(());
    };
    if note.epoch != epoch {
        return Ok(());
    }
    let Some(focus) = note.focus.take() else {
        return Ok(());
    };
    let searching = note.search.is_some();
    note.painted = (!searching).then_some(note.expanded || from_dock);
    let size = match note.search {
        Some(true) => QuickSize::Overview,
        Some(false) => QuickSize::Search,
        None if note.expanded || from_dock => QuickSize::Edit,
        None => QuickSize::Summary,
    };
    let dimensions = note.size;
    let mut position = (!searching).then_some(note.position);
    let host = note.host;
    let target = desktop.active_host.filter(|t| host == Some(t.id));
    drop(desktop);
    if from_dock
        && !searching
        && let Some(rail) = window.app_handle().get_webview_window(windows::QUICK)
    {
        let origin = crate::platform::Native::window_origin(&rail).map_err(|e| e.to_string())?;
        let frame = rail
            .outer_size()
            .map_err(|e| e.to_string())?
            .to_logical(rail.scale_factor().map_err(|e| e.to_string())?);
        let scale = window.library(|data| data.appearance.scale()).max(1.0);
        position = Some(windows::beside(
            origin,
            frame,
            dimensions.expanded(scale),
            crate::platform::Native::screen_at(origin),
            &[],
        ));
    }
    windows::present(window, size, target, false, position, dimensions, focus)
        .map_err(|e| e.to_string())
}

fn prepare_host_notes(app: &AppHandle, desktop: &mut Desktop, target: Target) {
    let missing = app.library(|data| {
        let notes = &data.notes;
        // The shared panel owns one slot. Every other saved attachment can be
        // presented independently, even before this run has created its WebView.
        let primary = if desktop.keeps_visible() {
            desktop.current_note()
        } else {
            let primary = desktop.shared_note(notes, target.id);
            if primary.is_some() {
                desktop
                    .attachments
                    .entry(target.id)
                    .or_default()
                    .select(primary);
            }
            primary
        };
        notes
            .saved_on_host(target.id)
            .filter(|id| Some(*id) != primary && !desktop.note_windows.contains_key(id))
            .collect::<Vec<_>>()
    });
    if missing.is_empty() {
        return;
    }
    let scale = app.library(|data| data.appearance.scale()).max(1.0);
    let size = LogicalSize::new(384. * scale, 352. * scale);
    let layout = desktop.attachments.get(&target.id);
    let anchor = layout
        .and_then(|layout| layout.position)
        .unwrap_or_else(|| windows::default_note_position(target.screen, scale));
    let anchor_size = layout.map_or(size, |layout| layout.size.expanded(scale));
    let mut occupied: Vec<_> = desktop
        .note_windows
        .values()
        .filter(|note| {
            note.host == Some(target.id)
                || note.visible && note.needs_visibility(Some(target.id), false)
        })
        .map(|note| note.position)
        .collect();
    for id in missing {
        let position = windows::beside(anchor, anchor_size, size, target.screen, &occupied);
        occupied.push(position);
        desktop
            .note_windows
            .insert(id, NoteWindow::new(Some(target.id), position, false));
    }
}

pub(super) fn follow(
    app: &AppHandle,
    target: Option<Target>,
    reposition: bool,
) -> Result<(), String> {
    let state = app.state::<Mutex<Desktop>>();
    let active = target.map(|target| target.id);
    let mut changes: Vec<_> = {
        let mut desktop = state.lock().unwrap();
        if desktop.closing_for_quit.is_some() {
            return Ok(());
        }
        if desktop.active_host.map(|t| t.id) != active {
            desktop.dock_note = None;
        }
        desktop.active_host = target;
        if !desktop.docked
            && let Some(target) = target
        {
            prepare_host_notes(app, &mut desktop, target);
        }
        desktop
            .note_windows
            .iter()
            .filter_map(|(&id, w)| {
                let from_dock =
                    desktop.dock_note == Some(id) && (w.host.is_none() || w.host == active);
                let show = !desktop.docked && w.needs_visibility(active, false)
                    || from_dock
                    || desktop.accessibility_panels.contains(&Some(id));
                let refresh = show
                    && ((reposition && active.is_some() && w.host == active)
                        || w.search.is_none()
                            && w.painted
                                .is_some_and(|painted| painted != (w.expanded || from_dock)));
                (show != w.visible || refresh).then_some((show, id))
            })
            .collect()
    };
    changes.sort_unstable();
    let mut result = Ok(());
    for (show, id) in changes {
        let updated = update(app, id, show, false);
        result = result.and(updated);
    }
    result
}

pub(super) fn dismiss(app: &AppHandle, id: NoteId) -> Result<(), String> {
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if desktop.dock_note == Some(id)
        && desktop
            .note_windows
            .get(&id)
            .is_some_and(|w| w.search.is_none())
    {
        desktop.dock_note = None;
        let active = desktop.active_host;
        drop(desktop);
        return follow(app, active, false);
    }
    let Some(note) = desktop.note_windows.get_mut(&id) else {
        return Ok(());
    };
    let editing = note.search.take().is_some() && note.expanded;
    if !editing {
        note.expanded = false;
    }
    let host = note.host;
    drop(desktop);
    update(app, id, true, editing)?;
    if !editing && let Some(host) = host {
        Native::raise(host);
    }
    Ok(())
}

pub(super) fn inactive(
    app: &AppHandle,
    id: NoteId,
    epoch: u64,
    bookmark: Option<events::QuickBookmark>,
) {
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    let Some(note) = desktop.note_windows.get_mut(&id) else {
        drop(desktop);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !handle
                .state::<Mutex<Desktop>>()
                .lock()
                .unwrap()
                .note_windows
                .contains_key(&id)
                && let Some(window) = handle.get_webview_window(&windows::note_label(id))
            {
                report(crate::platform::Native::destroy_note(&window).map_err(|e| e.to_string()));
            }
        });
        return;
    };
    if note.epoch != epoch || note.visible || note.idle.is_some() {
        return;
    }
    if let Some(bookmark) = bookmark.filter(|b| b.id == id) {
        note.cursor = Some(bookmark.state);
    }
    let app = app.clone();
    note.idle = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        let main = app.clone();
        let _ = app.run_on_main_thread(move || {
            let state = main.state::<Mutex<Desktop>>();
            let mut desktop = state.lock().unwrap();
            let Some(note) = desktop.note_windows.get_mut(&id) else {
                return;
            };
            if note.epoch != epoch || note.visible {
                return;
            }
            note.idle = None;
            note.painted = None;
            drop(desktop);
            if let Some(window) = main.get_webview_window(&windows::note_label(id)) {
                report(crate::platform::Native::destroy_note(&window).map_err(|e| e.to_string()));
            }
        });
    }));
}

pub(super) fn close(window: &WebviewWindow, id: NoteId, epoch: u64) -> Result<(), String> {
    let app = window.app_handle();
    let state = app.state::<Mutex<Desktop>>();
    let desktop = state.lock().unwrap();
    let quitting = desktop.closing_for_quit.is_some();
    let Some(note) = desktop.note_windows.get(&id) else {
        drop(desktop);
        return crate::platform::Native::destroy_note(window).map_err(|e| e.to_string());
    };
    if !quitting && note.epoch != epoch {
        return Ok(());
    }
    if !quitting
        && (note.search.is_some()
            || note.expanded
                && app
                    .state::<Mutex<super::Settings>>()
                    .lock()
                    .unwrap()
                    .preferences
                    .notes
                    .close
                    == crate::settings::Close::Collapse)
    {
        drop(desktop);
        return dismiss(app, id);
    }
    let host = note.host;
    drop(desktop);
    if !quitting && host.is_some() && app.library(|data| data.notes.host(id)).is_some() {
        super::attachments::detach(app, id)?;
    }
    let removed = {
        let mut desktop = state.lock().unwrap();
        if desktop.dock_note == Some(id) {
            desktop.dock_note = None;
        }
        desktop.note_windows.remove(&id)
    };
    let _ = app.emit(events::NOTES_CHANGED, ());
    if let Some(idle) = removed.and_then(|note| note.idle) {
        idle.abort();
    }
    crate::platform::Native::destroy_note(window).map_err(|e| e.to_string())?;
    if !quitting && let Some(host) = host {
        Native::raise(host);
    }
    Ok(())
}

// Closing a host or removing its association uses the usual save-before-close
// handshake. An already reclaimed window has no live editor to flush.
pub(super) fn retire(app: &AppHandle, ids: &[NoteId]) {
    for &id in ids {
        let state = app.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        let Some(note) = desktop.note_windows.get_mut(&id) else {
            continue;
        };
        note.host = None;
        note.search = None;
        if let Some(idle) = note.idle.take() {
            idle.abort();
        }
        let window = app.get_webview_window(&windows::note_label(id));
        if window.is_none() {
            desktop.note_windows.remove(&id);
        }
        drop(desktop);
        if let Some(window) = window {
            report(window.close().map_err(|e| e.to_string()));
        }
    }
}
