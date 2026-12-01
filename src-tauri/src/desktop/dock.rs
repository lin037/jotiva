use super::presentation::{locate, set_pinned};
use super::quick_flow::{NewQuick, create_at, start_quick, transition};
use super::*;
use crate::library::LibraryAccess;

#[tauri::command]
pub fn recent_attachment(app: AppHandle, id: NoteId) -> Option<host::SourceChoice> {
    let (choice, target) = app
        .state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .recent_choice?;
    let excluded = app.library(|data| data.notes.host(id));
    Native::recent_choice(choice, target, excluded)
}

#[derive(Serialize)]
pub struct ActiveNote {
    pub(super) note: crate::library::notes::Card,
    pub(super) current: bool,
    pinned: bool,
}

#[derive(Serialize)]
pub struct WorkspaceRequest {
    action: String,
    id: Option<NoteId>,
}

pub fn request_workspace(
    app: &AppHandle,
    action: String,
    id: Option<NoteId>,
) -> Result<(), String> {
    open_main(app, None)?;
    app.state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .workspace_requests
        .push(WorkspaceRequest { action, id });
    app.emit_to(windows::MAIN, crate::events::WORKSPACE_REQUESTS, ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn workspace_request(
    app: AppHandle,
    action: String,
    id: Option<NoteId>,
) -> Result<(), String> {
    windows::on_main_thread(move || request_workspace(&app, action, id)).await
}

#[tauri::command]
pub fn take_workspace_requests(window: WebviewWindow) -> Vec<WorkspaceRequest> {
    if window.label() != windows::MAIN {
        return Vec::new();
    }
    std::mem::take(
        &mut window
            .state::<Mutex<Desktop>>()
            .lock()
            .unwrap()
            .workspace_requests,
    )
}

#[tauri::command]
pub fn overview_notes(app: AppHandle) -> Vec<ActiveNote> {
    let mut items = active_notes(app.clone());
    let mut seen: HashSet<_> = items.iter().map(|item| item.note.id).collect();
    app.library(|data| {
        items.extend(
            data.notes
                .inbox_cards()
                .filter(|note| seen.insert(note.id))
                .map(|note| ActiveNote {
                    note: note.clone(),
                    current: false,
                    pinned: false,
                }),
        )
    });
    items
}

#[tauri::command]
pub async fn overview_pin(app: AppHandle, id: NoteId, pinned: bool) -> Result<(), String> {
    windows::on_main_thread(move || {
        let owner = app.library(|data| data.notes.host(id));
        note_windows::open(&app, id, owner, None)?;
        let window = app
            .get_webview_window(&windows::note_label(id))
            .ok_or("便签已关闭")?;
        set_pinned(&window, id, pinned)
    })
    .await
}

#[tauri::command]
pub fn active_notes(app: AppHandle) -> Vec<ActiveNote> {
    let state = app.state::<Mutex<Desktop>>();
    let desktop = state.lock().unwrap();
    let desktop = &*desktop;
    app.library(|data| {
        let library = &data.notes;
        let mut ids: Vec<_> = library
            .attached_notes()
            .into_iter()
            .map(|(_, id)| id)
            .collect();
        ids.extend(desktop.note_windows.keys().copied());
        ids.extend(desktop.standalone);
        ids.sort_unstable_by(|a, b| b.cmp(a));
        ids.dedup();
        ids.into_iter()
            .filter_map(|id| {
                Some(ActiveNote {
                    note: library.card(id)?,
                    current: library.host(id).is_some_and(|host| {
                        desktop
                            .active_host
                            .or(desktop.target)
                            .is_some_and(|t| t.id == host)
                    }),
                    pinned: desktop.pinned == Some(id)
                        || desktop.note_windows.get(&id).is_some_and(|w| w.pinned),
                })
            })
            .collect()
    })
}

#[tauri::command]
pub async fn dock_drawer(window: WebviewWindow, expanded: bool, epoch: u64) -> Result<(), String> {
    windows::on_main_thread(move || {
        let app = window.app_handle();
        let state = app.state::<Mutex<Desktop>>();
        let desktop = state.lock().unwrap();
        if window.label() != windows::QUICK
            || desktop.epoch != epoch
            || !matches!(desktop.mode, Mode::Dock(_))
            || !expanded && desktop.dock_note.is_some()
        {
            return Ok(());
        }
        drop(desktop);
        transition(app, Mode::Dock(expanded), false, false)
    })
    .await
}

#[tauri::command]
pub fn new_global_note(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn(async move {
        let destination = NewQuick {
            host: None,
            parent: None,
            source: "Jotiva".into(),
            pinned: false,
        };
        report(create_at(app, windows::QUICK.into(), destination).await);
    });
    Ok(())
}

pub fn perform(app: &AppHandle, action: Action) -> Result<(), String> {
    if quitting(app) {
        return Ok(());
    }
    match action {
        Action::Standalone => start_quick(app),
        Action::Quick
            if app
                .state::<Mutex<Settings>>()
                .lock()
                .unwrap()
                .preferences
                .notes
                .capture
                == crate::settings::Capture::AttachCurrent =>
        {
            start_quick(app)
        }
        Action::Quick => new_global_note(app.clone()),
        Action::FocusNote => {
            let target = Native::focused(false);
            let state = app.state::<Mutex<Desktop>>();
            let desktop = state.lock().unwrap();
            let id = if target.own_app {
                desktop.current_note()
            } else {
                let desktop = &*desktop;
                app.library(|data| {
                    let notes = &data.notes;
                    desktop
                        .shared_note(notes, target.id)
                        .or_else(|| notes.latest(target.id))
                })
            };
            drop(desktop);
            if let Some(id) = id {
                locate(app, id)?;
            }
            Ok(())
        }
        Action::Search => show_find(app, false),
        Action::Dock => {
            let state = app.state::<Mutex<Desktop>>();
            let mut desktop = state.lock().unwrap();
            let mode = if desktop.docked {
                desktop.docked = false;
                match desktop.before_dock {
                    Mode::Summary(id) | Mode::Edit(id)
                        if desktop.standalone != Some(id) && desktop.pinned != Some(id) =>
                    {
                        desktop.target.map_or(Mode::Hidden, |t| {
                            desktop.restored_mode(desktop.summary(app), t.id)
                        })
                    }
                    other => other,
                }
            } else {
                desktop.before_dock = desktop.mode;
                desktop.docked = true;
                Mode::Dock(false)
            };
            desktop.dock_note = None;
            let active = desktop.active_host;
            drop(desktop);
            note_windows::follow(app, active, true)?;
            transition(app, mode, false, true)?;
            Ok(())
        }
    }
}

pub fn refresh_dock(app: &AppHandle) -> Result<(), String> {
    let mode = app.state::<Mutex<Desktop>>().lock().unwrap().mode;
    if matches!(mode, Mode::Dock(_)) {
        transition(app, mode, false, true)?;
    }
    Ok(())
}

pub fn appearance_changed(app: &AppHandle) -> Result<(), String> {
    let mode = app.state::<Mutex<Desktop>>().lock().unwrap().mode;
    if mode != Mode::Hidden {
        transition(app, mode, false, true)?;
    }
    Ok(())
}
