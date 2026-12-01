use super::dock::active_notes;
use super::*;
use crate::library::LibraryAccess;

pub fn quick_view(app: &AppHandle, label: &str) -> QuickView {
    let state = app.state::<Mutex<Desktop>>();
    let desktop = state.lock().unwrap();
    if let Some(id) = windows::note_id(label) {
        return desktop.note_windows.get(&id).map_or(
            QuickView {
                epoch: desktop.epoch,
                view: View::Hidden,
            },
            |w| {
                let docked = desktop.dock_note == Some(id);
                app.library(|data| w.view(id, &data.notes, docked))
            },
        );
    }
    let view = match desktop.mode {
        Mode::Hidden => View::Hidden,
        Mode::Summary(id) => app
            .library(|data| data.notes.card(id))
            .map_or(View::Hidden, |note| View::Summary {
                note,
                pinned: desktop.pinned == Some(id),
            }),
        Mode::Edit(id) => View::Edit {
            id,
            cursor: desktop
                .bookmark
                .as_ref()
                .filter(|bookmark| bookmark.id == id)
                .map(|bookmark| bookmark.state.clone()),
            pinned: desktop.pinned == Some(id),
            standalone: desktop.standalone == Some(id) || desktop.target.is_none(),
            source: app
                .library(|data| data.notes.card(id))
                .filter(|card| card.attached)
                .map(|card| card.source),
        },
        Mode::Dock(expanded) => View::Dock {
            expanded,
            hover: app
                .state::<Mutex<Settings>>()
                .lock()
                .unwrap()
                .preferences
                .notes
                .dock_hover_expand,
        },
        Mode::Search(tiled) => View::Search {
            tiled,
            host: desktop
                .search_from
                .or(desktop.target)
                .filter(|target| target.id != 0)
                .map(|target| target.id),
        },
    };
    QuickView {
        view,
        epoch: desktop.epoch,
    }
}

pub(super) fn transition(
    app: &AppHandle,
    mode: Mode,
    focus: bool,
    refresh: bool,
) -> Result<(), String> {
    let state = app.state::<Mutex<Desktop>>();
    let dragged = state.lock().unwrap().dragged_layout;
    let origin = if dragged.is_some() {
        app.get_webview_window(windows::QUICK)
            .map(|w| Native::window_origin(&w))
            .transpose()
            .map_err(|e| e.to_string())?
    } else {
        None
    };
    let (changed, replace_note, waiting, floating) = {
        let mut desktop = state.lock().unwrap();
        if desktop.closing_for_quit.is_some() {
            return Ok(());
        }
        let changed = desktop.mode != mode || refresh;
        let warm = (desktop.mode == Mode::Hidden || desktop.mode == mode)
            && desktop.painted == Some(mode)
            && !desktop.docked;
        if changed && mode != Mode::Hidden && !warm {
            desktop.painted = None;
        }
        desktop.pending_locate = None;
        if matches!(desktop.mode, Mode::Search(_)) && !matches!(mode, Mode::Search(_)) {
            desktop.before_search = Mode::Hidden;
            desktop.search_from = None;
        }
        if mode == Mode::Hidden {
            desktop.standalone = None;
        }
        if let Some(owner) = dragged
            && desktop.dragged_layout == dragged
        {
            desktop.dragged_layout = None;
            if let Some(origin) = origin {
                match owner {
                    LayoutOwner::Independent => desktop.free_layout.position = Some(origin),
                    LayoutOwner::Host(id) => {
                        if let Some(layout) = desktop.attachments.get_mut(&id) {
                            layout.position = Some(origin);
                        }
                    }
                }
            }
        }
        let previous_note = desktop.current_note();
        let previous_mode = desktop.mode;
        desktop.mode = mode;
        if mode == Mode::Hidden
            || (desktop.current_note().is_some() && desktop.pinned != desktop.current_note())
        {
            desktop.pinned = None;
        }
        if changed {
            desktop.epoch += 1;
        }
        if mode != Mode::Hidden
            && let Some(idle) = desktop.idle.take()
        {
            idle.abort();
        }
        let replace_note = previous_note.is_some()
            && desktop.current_note().is_some()
            && previous_note != desktop.current_note();
        if mode == Mode::Hidden {
            desktop.pending_focus = None;
        } else if changed && !warm {
            desktop.pending_focus =
                Some(focus || (previous_mode == mode && desktop.pending_focus == Some(true)));
        } else if focus && desktop.pending_focus.is_some() {
            desktop.pending_focus = Some(true);
        }
        (
            changed,
            replace_note,
            desktop.pending_focus.is_some(),
            desktop.floats_above(),
        )
    };
    if mode == Mode::Hidden {
        if changed && let Some(window) = app.get_webview_window(windows::QUICK) {
            app.emit_to(
                windows::QUICK,
                events::QUICK_VIEW,
                quick_view(app, windows::QUICK),
            )
            .map_err(|err| err.to_string())?;
            window.hide().map_err(|err| err.to_string())?;
        }
    } else {
        let window = windows::quick(app).map_err(|err| err.to_string())?;
        if replace_note && window.is_visible().map_err(|e| e.to_string())? {
            window.hide().map_err(|e| e.to_string())?;
        }
        if window.is_always_on_top().map_err(|e| e.to_string())? != floating {
            window
                .set_always_on_top(floating)
                .map_err(|e| e.to_string())?;
        }
        if changed {
            app.emit_to(
                windows::QUICK,
                events::QUICK_VIEW,
                quick_view(app, windows::QUICK),
            )
            .map_err(|err| err.to_string())?;
        }
        if !waiting {
            present(app, &window, focus)?;
        }
    }
    Ok(())
}

pub fn quick_presented(window: &WebviewWindow, epoch: u64) -> Result<(), String> {
    if let Some(id) = windows::note_id(window.label()) {
        return note_windows::presented(window, id, epoch);
    }
    if window.label() != windows::QUICK {
        return Err("只有便签窗口可以确认显示".into());
    }
    let app = window.app_handle();
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if desktop.epoch != epoch || desktop.closing_for_quit.is_some() {
        return Ok(());
    }
    desktop.painted = Some(desktop.mode);
    let Some(focus) = desktop.pending_focus.take() else {
        return Ok(());
    };
    drop(desktop);
    present(app, window, focus)
}

pub(super) fn present(app: &AppHandle, window: &WebviewWindow, focus: bool) -> Result<(), String> {
    let state = app.state::<Mutex<Desktop>>();
    let desktop = state.lock().unwrap();
    let (mode, target, docked) = (desktop.mode, desktop.target, desktop.docked);
    let layout = if desktop.standalone.is_some() {
        Some(&desktop.free_layout)
    } else {
        target.and_then(|t| desktop.attachments.get(&t.id))
    };
    let offset = layout.and_then(|v| v.position);
    let dimensions = layout.map(|v| v.size).unwrap_or_default();
    drop(desktop);
    let size = match mode {
        Mode::Dock(false) => QuickSize::DockHandle,
        Mode::Dock(true) => QuickSize::DockDrawer(
            active_notes(app.clone())
                .into_iter()
                .filter(|n| !n.note.attached || n.current)
                .count(),
        ),
        Mode::Summary(_) => QuickSize::Summary,
        Mode::Edit(_) => QuickSize::Edit,
        Mode::Search(false) => QuickSize::Search,
        Mode::Search(true) => QuickSize::Overview,
        Mode::Hidden => return Ok(()),
    };
    windows::present(window, size, target, docked, offset, dimensions, focus)
        .map_err(|err| err.to_string())
}

pub fn suspend(window: &WebviewWindow, epoch: u64, bookmark: Option<events::QuickBookmark>) {
    let app = window.app_handle();
    if let Some(id) = windows::note_id(window.label()) {
        return note_windows::inactive(app, id, epoch, bookmark);
    }
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if desktop.mode != Mode::Hidden || desktop.epoch != epoch || desktop.idle.is_some() {
        return;
    }
    // A summary-only WebView never opened the editor and has no newer position.
    if let Some(position) = bookmark {
        desktop.bookmark = Some(position);
    }
    let app = app.clone();
    let keep = if matches!(desktop.painted, Some(Mode::Edit(_))) {
        90
    } else {
        15
    };
    desktop.idle = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(keep)).await;
        let main = app.clone();
        let _ = app.run_on_main_thread(move || {
            let state = main.state::<Mutex<Desktop>>();
            {
                let mut desktop = state.lock().unwrap();
                if desktop.mode != Mode::Hidden || desktop.epoch != epoch {
                    return;
                }
                desktop.idle = None;
            }
            if let Some(window) = main.get_webview_window(windows::QUICK) {
                report(
                    crate::platform::Native::destroy_note(&window)
                        .map_err(|error| error.to_string()),
                );
            }
        });
    }));
}

pub(super) fn start_quick(app: &AppHandle) -> Result<(), String> {
    if quitting(app) {
        return Ok(());
    }
    let target = Native::focused(true);
    if target.own_app
        && let Some((label, _)) = app.webview_windows().into_iter().find(|(label, window)| {
            windows::is_quick(label) && window.is_focused().unwrap_or(false)
        })
    {
        return app
            .emit_to(label, events::EDITOR_ACTION, "new-quick")
            .map_err(|e| e.to_string());
    }
    let destination = {
        let state = app.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        if !target.own_app {
            if target.id != 0 {
                desktop.standalone = None;
            }
            desktop.origin = target.pid;
            desktop.target = (target.id != 0).then_some(target);
        }
        NewQuick::primary(&desktop)
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        report(create_at(app, windows::QUICK.into(), destination).await);
    });
    Ok(())
}

pub(super) struct NewQuick {
    pub(super) pinned: bool,
    pub(super) host: Option<HostId>,
    pub(super) parent: Option<NoteId>,
    pub(super) source: String,
}

impl NewQuick {
    fn primary(desktop: &Desktop) -> Self {
        let target = desktop.target.filter(|_| desktop.standalone.is_none());
        Self {
            pinned: false,
            host: target.map(|t| t.id),
            parent: target
                .and_then(|t| desktop.attachments.get(&t.id)?.selected)
                .or(desktop.standalone),
            source: target.map_or_else(|| "Jotiva".into(), |t| t.source()),
        }
    }
}

pub async fn create_quick(app: AppHandle, label: String, epoch: u64) -> Result<(), String> {
    let destination = {
        let state = app.state::<Mutex<Desktop>>();
        let desktop = state.lock().unwrap();
        if desktop.closing_for_quit.is_some() {
            return Ok(());
        }
        if let Some(id) = windows::note_id(&label) {
            let w = desktop.note_windows.get(&id).ok_or("便签已关闭")?;
            if w.epoch != epoch {
                return Ok(());
            }
            NewQuick {
                pinned: false,
                host: w.host,
                parent: Some(id),
                source: String::new(),
            }
        } else {
            if desktop.epoch != epoch {
                return Ok(());
            }
            NewQuick::primary(&desktop)
        }
    };
    create_at(app, label, destination).await
}

pub(super) async fn create_at(
    app: AppHandle,
    label: String,
    destination: NewQuick,
) -> Result<(), String> {
    let NewQuick {
        pinned,
        host,
        parent,
        source,
    } = destination;
    let caller = windows::note_id(&label);
    let handle = app.clone();
    let id = tauri::async_runtime::spawn_blocking(move || {
        handle.library(|data| {
            let notes = &mut data.notes;
            let source = if let Some(parent) = parent {
                if host.is_some() && notes.host(parent) != host {
                    return Err("原便签的贴靠窗口已改变，请重新新建".into());
                }
                if host.is_some() {
                    notes.card(parent).ok_or("原便签已关闭")?.source
                } else {
                    "Jotiva".into()
                }
            } else {
                source
            };
            notes.create_window_note(host, source)
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    let handle = app;
    windows::on_main_thread(move || {
        note_saved(&handle, id);
        let _ = handle.emit(crate::events::FILES_CHANGED, ());
        let _ = handle.emit(events::NOTES_CHANGED, ());
        if parent.is_none() && host.is_none() {
            let position = Native::pointer();
            let state = handle.state::<Mutex<Desktop>>();
            let mut desktop = state.lock().unwrap();
            if desktop.closing_for_quit.is_some() {
                return Ok(());
            }
            let mut window = note_windows::NoteWindow::new(None, position, true);
            window.pinned = pinned;
            desktop.note_windows.insert(id, window);
            if desktop.docked {
                desktop.dock_note = Some(id);
            }
            drop(desktop);
            note_windows::update(&handle, id, true, true)?;
            let _ = handle.emit(events::NOTES_CHANGED, ());
            return Ok(());
        }
        let (current, has_parent) = {
            let state = handle.state::<Mutex<Desktop>>();
            let desktop = state.lock().unwrap();
            let current = desktop.closing_for_quit.is_none()
                && match caller {
                    Some(id) => desktop
                        .note_windows
                        .get(&id)
                        .is_some_and(|w| w.host == host),
                    None => {
                        desktop
                            .target
                            .filter(|_| desktop.standalone.is_none())
                            .map(|t| t.id)
                            == host
                    }
                };
            let has_parent = parent.is_some()
                || desktop.standalone.is_some()
                || host.is_some_and(|h| {
                    desktop
                        .attachments
                        .get(&h)
                        .is_some_and(|a| a.selected.is_some())
                });
            (current, has_parent)
        };
        if !current {
            Ok(())
        } else if has_parent {
            note_windows::open(
                &handle,
                id,
                host,
                handle.get_webview_window(&label).as_ref(),
            )
        } else {
            edit(&handle, id)
        }
    })
    .await
}

pub(super) fn edit(app: &AppHandle, id: NoteId) -> Result<(), String> {
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    let target = desktop.target;
    desktop.dock_note = None;
    desktop.docked = false;
    let existing = desktop.note_windows.contains_key(&id);
    let primary = target.and_then(|t| desktop.attachments.get(&t.id)?.selected);
    let another_host_open = primary.is_none()
        && target.is_some_and(|t| {
            desktop.attachments.iter().any(|(&host, a)| {
                host != t.id
                    && a.expanded
                    && a.selected
                        .is_some_and(|id| !desktop.note_windows.contains_key(&id))
            })
        });
    if existing
        || another_host_open
        || primary.is_some_and(|other| other != id && !desktop.note_windows.contains_key(&other))
    {
        let previous_mode = desktop.mode;
        let restore = if another_host_open {
            Mode::Hidden
        } else {
            let summary = desktop.summary(app);
            target.map_or(summary, |t| desktop.restored_mode(summary, t.id))
        };
        let desktop_can_restore = desktop.pinned.is_none() && desktop.standalone.is_none()
            || matches!(previous_mode, Mode::Search(_));
        let host = if existing {
            desktop.note_windows[&id].host
        } else {
            target.map(|t| t.id)
        };
        let active = target.filter(|t| Some(t.id) == host);
        if let Some(target) = active {
            desktop.active_host = Some(target);
        }
        drop(desktop);
        if previous_mode != restore && desktop_can_restore {
            transition(app, restore, false, false)?;
        }
        note_windows::open(
            app,
            id,
            host,
            app.get_webview_window(windows::QUICK).as_ref(),
        )?;
        if active.is_some() {
            note_windows::follow(app, active, false)?;
        }
        return Ok(());
    }
    if let Some(target) = desktop.target {
        desktop.standalone = None;
        let attachment = desktop.attachments.entry(target.id).or_default();
        attachment.screen = Some(target.screen);
        attachment.select(Some(id));
        attachment.expanded = true;
    } else {
        desktop.standalone = Some(id);
    }
    drop(desktop);
    if target.is_some() {
        note_windows::follow(app, target, false)?;
    }
    transition(app, Mode::Edit(id), true, true)
}
