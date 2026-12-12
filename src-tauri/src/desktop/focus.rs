use super::attachments::attach_note;
use super::quick_flow::{edit, present, transition};
use super::*;
use crate::library::LibraryAccess;

pub(super) extern "C" fn host_event(closed: u64, space_changed: bool) {
    let app = APP.get().expect("native observers started");
    report(on_host_change(app, closed, space_changed));
}

pub(super) fn sync_recovery(app: &AppHandle) {
    let pending = app.library(|data| data.notes.pending_bindings());
    Native::recover(&pending, restored);
}

pub(super) fn restored(origin: NoteId, host: HostId, identity: host::WindowIdentity) -> bool {
    let app = APP.get().expect("native observers started");
    let restored = app.library(|data| {
        if !data.notes.restore(origin, host, &identity) {
            return false;
        }
        report(data.notes.remember(host, identity));
        true
    });
    if !restored {
        return false;
    }
    {
        let state = app.state::<Mutex<Desktop>>();
        let mut guard = state.lock().unwrap();
        let desktop = &mut *guard;
        app.library(|data| data.layouts.restore(desktop, &data.notes, origin, host));
    }
    sync_recovery(app);
    report(on_host_change(app, 0, false));
    let _ = app.emit(events::NOTES_CHANGED, ());
    true
}

pub fn remember_host(app: &AppHandle, host: HostId) {
    let missing = app.library(|data| data.notes.needs_identity(host));
    if missing && let Some(identity) = Native::identity(host) {
        report(app.library(|data| data.notes.remember(host, identity)));
        sync_recovery(app);
    }
}

pub(super) fn captured(host: HostId, identity: host::WindowIdentity) {
    let app = APP.get().expect("native observers started");
    report(app.library(|data| data.notes.remember(host, identity)));
    sync_recovery(app);
}

pub fn own_window_focused(app: &AppHandle, label: &str) {
    if crate::platform::Native::activating_note() || !Native::focused(false).own_app {
        return;
    }
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if let Some(id) = windows::document_id(label)
        && desktop.document_order.last() != Some(&id)
    {
        desktop.document_order.retain(|open| *open != id);
        desktop.document_order.push(id);
    }
    // Activating Jotiva can temporarily make its old main window key on another
    // display while WebKit prepares the explicitly requested note.
    if desktop.pending_focus == Some(true)
        || desktop.note_windows.values().any(|w| w.focus == Some(true))
    {
        return;
    }
    desktop.pending_locate = None;
    drop(desktop);
    report(note_windows::follow(app, None, false));
    let mut desktop = state.lock().unwrap();
    if desktop.keeps_visible() || desktop.dragging_note {
        return;
    }
    desktop.target = None;
    desktop.origin = 0;
    drop(desktop);
    report(transition(app, Mode::Hidden, false, false));
}

pub(super) fn on_host_change(
    app: &AppHandle,
    closed: u64,
    space_changed: bool,
) -> Result<(), String> {
    if closed != 0 {
        if !quitting(app) {
            report(layouts::save(app, Some(closed)));
        }
        let siblings: Vec<_> = app
            .state::<Mutex<Desktop>>()
            .lock()
            .unwrap()
            .note_windows
            .iter()
            .filter_map(|(&id, w)| (w.host == Some(closed)).then_some(id))
            .collect();
        note_windows::retire(app, &siblings);
        let selected = app
            .state::<Mutex<Desktop>>()
            .lock()
            .unwrap()
            .attachments
            .remove(&closed)
            .and_then(|layout| layout.selected);
        let returned = app.library(|data| data.notes.return_to_main(closed));
        if let Some(id) = selected {
            release_note(app, id, true);
        }
        if returned {
            sync_recovery(app);
            app.emit(events::NOTES_CHANGED, ())
                .map_err(|err| err.to_string())?;
        }
    }

    let state = app.state::<Mutex<Desktop>>();
    let pending = {
        let mut desktop = state.lock().unwrap();
        if closed != 0
            && desktop
                .cover
                .as_ref()
                .is_some_and(|c| c.previous == closed || c.destination == closed)
        {
            desktop.cover = None;
        }
        desktop.pending_locate
    };
    if let Some(pending) = pending {
        let target = Native::focused(false);
        let resigned = Native::resigned();
        let mut desktop = state.lock().unwrap();
        let on_target = target.pid == pending.pid;
        let cancelled = closed == pending.host
            || pending.requested.elapsed() > Duration::from_secs(2)
            || (!on_target && !target.own_app && target.pid != pending.from_pid);
        if !cancelled {
            if !on_target || !resigned || !target.has_window {
                return Ok(());
            }
            let owner = app.library(|data| data.notes.host(pending.note));
            if target.id == pending.host && owner == Some(target.id) {
                desktop.pending_locate = None;
                desktop.origin = target.pid;
                desktop.target = Some(target);
                drop(desktop);
                let cover = pending.previous.and_then(|previous| {
                    Native::covering_app(previous, target.id).map(|name| presentation::Cover {
                        note: pending.note,
                        previous,
                        destination: target.id,
                        app: events::CoveringApp {
                            name,
                            hidden: false,
                        },
                    })
                });
                state.lock().unwrap().cover = cover;
                return edit(app, pending.note);
            }
        }
        desktop.pending_locate = None;
    }
    let waiting = state.lock().unwrap().attach_next.is_some();
    if waiting {
        match Native::focused_choice() {
            Ok(None) => {}
            result => {
                let pending = state.lock().unwrap().attach_next.take();
                if let Some((id, label)) = pending {
                    let outcome = result.and_then(|choice| {
                        let window = app
                            .get_webview_window(&label)
                            .ok_or("发起关联的窗口已关闭")?;
                        attach_note(&window, id, choice, None)
                    });
                    let _ =
                        app.emit_to(label.as_str(), crate::events::ATTACHMENT_FINISHED, outcome);
                }
            }
        }
    }
    let target = Native::focused(false);
    if !target.own_app && !state.lock().unwrap().dragging_note {
        let choice = if crate::platform::MACOS {
            Some(0)
        } else {
            Native::focused_choice().ok().flatten()
        };
        state.lock().unwrap().recent_choice = choice.map(|choice| (choice, target));
    }
    let mut moved_screen = false;
    if target.id != 0 {
        let mut desktop = state.lock().unwrap();
        let layout = desktop.attachments.entry(target.id).or_default();
        if let Some(old) = layout.screen.replace(target.screen)
            && old != target.screen
        {
            moved_screen = true;
            if let Some(p) = layout.position.as_mut() {
                move_to_screen(p, old, target.screen);
            }
            for note in desktop
                .note_windows
                .values_mut()
                .filter(|w| w.host == Some(target.id))
            {
                move_to_screen(&mut note.position, old, target.screen);
            }
        }
    }
    if !target.own_app {
        let dragging = state.lock().unwrap().dragging_note;
        if !dragging {
            note_windows::follow(
                app,
                (target.id != 0).then_some(target),
                moved_screen || space_changed,
            )?;
        }
    }
    {
        let mut desktop = state.lock().unwrap();
        if matches!(desktop.mode, Mode::Dock) {
            if !target.own_app {
                let next = (target.id != 0).then_some(target);
                let changed = desktop.target.map(|t| t.id) != next.map(|t| t.id);
                desktop.target = next;
                desktop.origin = target.pid;
                if changed || moved_screen || space_changed {
                    let mode = desktop.mode;
                    drop(desktop);
                    transition(app, mode, false, true)?;
                }
            }
            return Ok(());
        }
        let current_host_closed =
            closed != 0 && desktop.target.is_some_and(|target| target.id == closed);
        if !current_host_closed && (desktop.keeps_visible() || desktop.dragging_note) {
            return Ok(());
        }
    }
    if target.own_app {
        let state = app.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        if desktop.target.is_some_and(|target| target.id == closed) {
            desktop.target = None;
            desktop.origin = 0;
            desktop.before_search = Mode::Hidden;
            let mode = match desktop.mode {
                Mode::Search => desktop.mode,
                _ => Mode::Hidden,
            };
            drop(desktop);
            return transition(app, mode, false, true);
        }
        return Ok(());
    }
    let (current_mode, same_host, mode) = {
        let state = app.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        let same_host = desktop.target.is_some_and(|old| old.id == target.id);
        desktop.origin = target.pid;
        desktop.target = (target.id != 0).then_some(target);
        (
            desktop.mode,
            same_host,
            desktop.restored_mode(desktop.summary(app), target.id),
        )
    };
    if same_host && current_mode == mode {
        if (moved_screen || space_changed)
            && mode != Mode::Hidden
            && let Some(window) = app.get_webview_window(windows::QUICK)
            && state.lock().unwrap().painted == Some(mode)
        {
            present(app, &window, false)?;
        }
        return Ok(());
    }
    transition(app, mode, false, moved_screen)
}
