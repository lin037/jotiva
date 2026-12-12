//! UI state is owned by Desktop. If both are needed, take Desktop first and
//! borrow the library only for an in-memory projection. Library transactions
//! never enter Desktop, dispatch a UI callback, or call back into Library.
//! Finish native window effects and network requests outside either boundary.
use self::dock::{WorkspaceRequest, perform};
use self::focus::{captured, host_event, sync_recovery};
use self::presentation::dismiss;
use self::quick_flow::transition;
use crate::library::LibraryAccess;
use crate::platform::DesktopIntegration;
use crate::platform::ShortcutBackend;
use crate::platform::WindowPlatform;
use crate::platform::{HostBackend, Native};
pub(crate) mod attachments;
pub(crate) mod dock;
pub(crate) mod focus;
pub mod layouts;
mod note_windows;
pub(crate) mod presentation;
pub(crate) mod quick_flow;
pub(crate) mod tray;
use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, WebviewWindow};

use crate::{
    events::{self, QuickView, View},
    host::{self, Target},
    library::notes::{HostId, NoteId, Notes},
    settings::{
        Settings,
        shortcuts::{Action, GlobalKey},
    },
    windows::{self, NoteSize, QuickSize},
};

static APP: OnceLock<AppHandle> = OnceLock::new();

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Hidden,
    Summary(NoteId),
    Edit(NoteId),
    Search,
    Dock,
}

#[derive(Clone, Copy, PartialEq)]
enum LayoutOwner {
    Host(HostId),
    Independent,
}

#[derive(Clone, Default)]
struct Attachment {
    screen: Option<host::Rect>,
    selected: Option<NoteId>,
    position: Option<LogicalPosition<f64>>,
    expanded: bool,
    size: NoteSize,
}

impl Attachment {
    fn select(&mut self, note: Option<NoteId>) {
        if self.selected != note {
            self.selected = note;
            self.expanded = false;
        }
    }
}

fn move_to_screen(point: &mut LogicalPosition<f64>, previous: host::Rect, next: host::Rect) {
    let x = ((point.x - previous.x) / previous.width).clamp(0.0, 1.0);
    let y = ((point.y - previous.y) / previous.height).clamp(0.0, 1.0);
    point.x = next.x + (x * next.width).min(next.width - 1.0);
    point.y = next.y + (y * next.height).min(next.height - 1.0);
}

pub struct Desktop {
    mode: Mode,
    painted: Option<Mode>,
    before_search: Mode,
    before_dock: Mode,
    search_from: Option<Target>,
    pending_locate: Option<PendingLocate>,
    cover: Option<presentation::Cover>,
    target: Option<Target>,
    // The shared panel can stay pinned to a different host.
    active_host: Option<Target>,
    recent_choice: Option<(u64, Target)>,
    standalone: Option<NoteId>,
    free_layout: Attachment,
    pinned: Option<NoteId>,
    dragging_note: bool,
    // None identifies the shared quick panel. Some(id) identifies a note's own window.
    accessibility_panels: HashSet<Option<NoteId>>,
    attach_next: Option<(NoteId, String)>,
    origin: i32,
    docked: bool,
    dock_note: Option<NoteId>,
    attachments: HashMap<HostId, Attachment>,
    note_windows: HashMap<NoteId, note_windows::NoteWindow>,
    // Layout to update on the next presentation after a native title-bar drag.
    dragged_layout: Option<LayoutOwner>,
    epoch: u64,
    // A visible view is ordered on screen only after its matching WebView render.
    pending_focus: Option<bool>,
    idle: Option<JoinHandle<()>>,
    bookmark: Option<events::QuickBookmark>,
    main_note: Option<NoteId>,
    document_order: Vec<NoteId>,
    workspace_requests: Vec<WorkspaceRequest>,
    editing: HashMap<String, NoteId>,
    closing_for_quit: Option<HashSet<String>>,
}

#[derive(Clone, Copy)]
struct PendingLocate {
    note: NoteId,
    host: HostId,
    pid: i32,
    from_pid: i32,
    previous: Option<HostId>,
    requested: Instant,
}

impl Default for Desktop {
    fn default() -> Self {
        Self {
            mode: Mode::Hidden,
            painted: None,
            before_search: Mode::Hidden,
            before_dock: Mode::Hidden,
            search_from: None,
            pending_locate: None,
            cover: None,
            target: None,
            active_host: None,
            recent_choice: None,
            standalone: None,
            free_layout: Attachment::default(),
            pinned: None,
            dragging_note: false,
            accessibility_panels: HashSet::new(),
            attach_next: None,
            origin: 0,
            docked: false,
            dock_note: None,
            attachments: HashMap::new(),
            note_windows: HashMap::new(),
            dragged_layout: None,
            epoch: 0,
            pending_focus: None,
            idle: None,
            bookmark: None,
            main_note: None,
            document_order: Vec::new(),
            workspace_requests: Vec::new(),
            editing: HashMap::new(),
            closing_for_quit: None,
        }
    }
}

impl Desktop {
    fn current_note(&self) -> Option<NoteId> {
        match self.mode {
            Mode::Edit(id) | Mode::Summary(id) => Some(id),
            _ => None,
        }
    }

    fn keeps_visible(&self) -> bool {
        matches!(self.mode, Mode::Dock)
            || self.accessibility_panels.contains(&None)
            || self.standalone.is_some()
            || (self.pinned.is_some() && self.pinned == self.current_note())
    }

    fn floats_above(&self) -> bool {
        matches!(self.mode, Mode::Search | Mode::Dock)
            || self.target.is_some()
            || self.pinned.is_some()
    }

    fn restored_mode(&self, summary: Mode, host: HostId) -> Mode {
        match summary {
            Mode::Summary(id)
                if !self.docked
                    && self
                        .attachments
                        .get(&host)
                        .is_some_and(|a| a.expanded && a.selected == Some(id)) =>
            {
                Mode::Edit(id)
            }
            mode => mode,
        }
    }

    fn shared_note(&self, notes: &Notes, host: HostId) -> Option<NoteId> {
        let available = |id| self.docked || !self.note_windows.contains_key(&id);
        self.attachments
            .get(&host)
            .and_then(|layout| layout.selected)
            .filter(|&id| notes.host(id) == Some(host) && available(id))
            .or_else(|| notes.on_host(host).find(|&id| available(id)))
    }

    fn summary(&self, app: &AppHandle) -> Mode {
        self.target
            .and_then(|target| app.library(|data| self.shared_note(&data.notes, target.id)))
            .map_or(Mode::Hidden, Mode::Summary)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowCounts {
    pub webviews: usize,
    pub main: bool,
    pub settings: bool,
    pub quick: bool,
}

pub(crate) fn app() -> &'static AppHandle {
    APP.get().expect("desktop initialized")
}

pub fn start(app: &AppHandle) -> Result<(), String> {
    assert!(APP.set(app.clone()).is_ok());
    Native::watch(host_event);
    sync_recovery(app);
    Native::watch_shortcuts(global_key_event)
}

#[derive(Clone, Serialize)]
struct CapturedShortcut<'a> {
    session: u32,
    chord: &'a str,
}

fn emit_captured_shortcut(app: &AppHandle, session: u32, chord: &str) {
    report(
        app.emit_to(
            windows::SETTINGS,
            events::SHORTCUT_RECORDED,
            CapturedShortcut { session, chord },
        )
        .map_err(|error| error.to_string()),
    );
}

#[cfg(target_os = "macos")]
pub extern "C" fn recorded_shortcut(chord: *const std::ffi::c_char) {
    let app = app();
    let session = app
        .state::<Mutex<Settings>>()
        .lock()
        .unwrap()
        .capture
        .session;
    if let Some(session) = session {
        // The native monitor calls synchronously with a NUL-terminated UTF-8 chord.
        let chord = unsafe { std::ffi::CStr::from_ptr(chord) }.to_string_lossy();
        emit_captured_shortcut(app, session, &chord);
    }
}

extern "C" fn global_key_event(id: u32, pressed: bool) {
    let app = app();
    let (key_event, binding) = {
        let state = app.state::<Mutex<Settings>>();
        let mut settings = state.lock().unwrap();
        (
            settings.capture.global_key(id, pressed),
            settings.bindings.get(id),
        )
    };
    if let Some((action, key)) = binding {
        match key_event {
            GlobalKey::Ignore => {}
            GlobalKey::Capture(session) => emit_captured_shortcut(app, session, &key.to_string()),
            GlobalKey::Invoke => report(perform(app, action)),
        }
    }
}

pub fn report(result: Result<(), String>) {
    if let Err(error) = result {
        eprintln!("Jotiva: {error}");
    }
}

pub fn main_note(app: &AppHandle) -> Option<NoteId> {
    app.state::<Mutex<Desktop>>().lock().unwrap().main_note
}

pub fn open_main(app: &AppHandle, note: Option<NoteId>) -> Result<(), String> {
    if quitting(app) {
        return Ok(());
    }
    if let Some(id) = note {
        app.state::<Mutex<Desktop>>().lock().unwrap().main_note = Some(id);
    }
    let keep_note = app
        .state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .keeps_visible();
    if !keep_note {
        transition(app, Mode::Hidden, false, false)?;
    }
    windows::main(app).map_err(|err| err.to_string())?;
    if let Some(id) = note {
        app.emit_to(windows::MAIN, events::MAIN_NOTE, id)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

pub fn recent_document(app: &AppHandle) -> Option<NoteId> {
    app.state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .document_order
        .last()
        .copied()
}

pub fn find_from(window: &WebviewWindow) -> Result<(), String> {
    let Some(id) = windows::note_id(window.label()) else {
        return show_find(window.app_handle());
    };
    let state = window.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    let note = desktop.note_windows.get_mut(&id).ok_or("便签已关闭")?;
    if note.search {
        drop(desktop);
        return note_windows::dismiss(window.app_handle(), id);
    }
    note.search = true;
    drop(desktop);
    note_windows::update(window.app_handle(), id, true, true)
}

pub fn show_find(app: &AppHandle) -> Result<(), String> {
    let target = Native::focused(false);
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if desktop.mode == Mode::Search {
        drop(desktop);
        return dismiss(app);
    }
    desktop.search_from = (!target.own_app).then_some(target);
    if !target.own_app && !desktop.keeps_visible() {
        desktop.origin = target.pid;
        desktop.target = (target.id != 0).then_some(target);
    }
    desktop.before_search = desktop.mode;
    drop(desktop);
    transition(app, Mode::Search, true, false)
}

pub fn counts(app: &AppHandle) -> WindowCounts {
    let windows = app.webview_windows();
    WindowCounts {
        webviews: windows.len(),
        main: app.get_webview_window(windows::MAIN).is_some(),
        settings: app.get_webview_window(windows::SETTINGS).is_some(),
        quick: windows.keys().any(|label| windows::is_quick(label)),
    }
}

pub fn retain_editor(app: &AppHandle, label: &str, id: NoteId) {
    app.state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .editing
        .insert(label.into(), id);
    crate::library::document_watch::retarget(app);
}

pub(crate) fn open_editor_ids(app: &AppHandle) -> std::collections::HashSet<NoteId> {
    app.state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .editing
        .values()
        .copied()
        .collect()
}

pub fn release_editor(app: &AppHandle, label: &str, id: NoteId) {
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if desktop.editing.get(label) == Some(&id) {
        desktop.editing.remove(label);
    }
    drop(desktop);
    crate::library::document_watch::retarget(app);
    release_note(app, id, label == windows::QUICK);
}

pub fn release_note(app: &AppHandle, id: NoteId, from_quick: bool) {
    let state = app.state::<Mutex<Desktop>>();
    let desktop = state.lock().unwrap();
    if desktop.editing.values().any(|open| *open == id)
        || desktop.mode == Mode::Edit(id)
        || (from_quick && desktop.main_note == Some(id))
    {
        return;
    }
    // Returning to an expanded host also restores an untouched, in-memory draft.
    if from_quick
        && let Some(host) = app.library(|data| data.notes.host(id))
        && desktop
            .attachments
            .get(&host)
            .is_some_and(|layout| layout.expanded && layout.selected == Some(id))
    {
        return;
    }
    let summary = desktop.mode == Mode::Summary(id);
    drop(desktop);
    let Some((owner, next, explicitly_registered)) = app.library(|data| {
        let notes = &mut data.notes;
        let owner = notes.host(id);
        if !notes.discard_empty(id) {
            return None;
        }
        Some((
            owner,
            owner.and_then(|h| notes.latest(h)),
            owner.is_some_and(|h| notes.is_registered(h)),
        ))
    }) else {
        return;
    };
    let empty_host = owner.filter(|_| next.is_none() && !explicitly_registered);
    if let Some(owner) = empty_host {
        Native::unwatch(owner);
    }
    let mut desktop = state.lock().unwrap();
    if let Some(owner) = empty_host {
        desktop.attachments.remove(&owner);
        if desktop.target.is_some_and(|target| target.id == owner) {
            desktop.target = None;
        }
    } else if let Some(attachment) = owner.and_then(|owner| desktop.attachments.get_mut(&owner))
        && attachment.selected == Some(id)
    {
        attachment.select(next);
    }
    if desktop.main_note == Some(id) {
        desktop.main_note = None;
    }
    drop(desktop);
    if summary {
        report(transition(
            app,
            next.map_or(Mode::Hidden, Mode::Summary),
            false,
            false,
        ));
    }
}

pub fn note_saved(app: &AppHandle, id: NoteId) {
    let host = app.library(|data| {
        data.notes
            .host(id)
            .filter(|host| data.notes.needs_identity(*host))
    });
    if let Some(host) = host {
        Native::capture_identity(host, captured);
    }
    let state = app.state::<Mutex<Desktop>>();
    let desktop = state.lock().unwrap();
    let summary = desktop
        .note_windows
        .get(&id)
        .is_some_and(|w| w.visible && !w.expanded && !w.search);
    let current = desktop.mode;
    drop(desktop);
    if summary {
        report(note_windows::update(app, id, true, false));
    }
    if current == Mode::Summary(id) {
        report(transition(app, current, false, true));
    }
}

pub fn quitting(app: &AppHandle) -> bool {
    app.state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .closing_for_quit
        .is_some()
}

pub fn request_quit(app: &AppHandle) -> Result<(), String> {
    if quitting(app) {
        return Ok(());
    }
    layouts::save(app, None)?;
    let windows = app.webview_windows();
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    if desktop.closing_for_quit.is_some() {
        return Ok(());
    }
    desktop.closing_for_quit = Some(windows.keys().cloned().collect());
    drop(desktop);
    if windows.is_empty() {
        crate::updates::finish_quit(app);
    }
    // The workspace owns terminal sessions and can veto quitting. Close it first.
    if let Some(main) = windows.get(crate::windows::MAIN) {
        if let Err(error) = main
            .unminimize()
            .and_then(|_| main.show())
            .and_then(|_| main.set_focus())
            .and_then(|_| main.close())
        {
            cancel_quit(app);
            return Err(error.to_string());
        }
        return Ok(());
    }
    for window in windows.values() {
        if let Err(error) = window.close() {
            cancel_quit(app);
            return Err(error.to_string());
        }
    }
    Ok(())
}

pub fn cancel_quit(app: &AppHandle) {
    crate::updates::cancel(app);
    app.state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .closing_for_quit = None;
}

pub fn hold_for_accessibility(window: &WebviewWindow, hold: bool) {
    if windows::is_quick(window.label()) {
        let state = window.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        let panel = windows::note_id(window.label());
        if hold {
            desktop.accessibility_panels.insert(panel);
        } else {
            desktop.accessibility_panels.remove(&panel);
        }
    }
}

pub fn window_destroyed(app: &AppHandle, label: &str) {
    let (exit, opened, stop_drag) = {
        let state = app.state::<Mutex<Desktop>>();
        let mut desktop = state.lock().unwrap();
        if windows::is_quick(label) {
            desktop
                .accessibility_panels
                .remove(&windows::note_id(label));
        }
        if let Some(id) = windows::document_id(label) {
            desktop.document_order.retain(|open| *open != id);
        }
        if desktop
            .attach_next
            .as_ref()
            .is_some_and(|(_, owner)| owner == label)
        {
            desktop.attach_next = None;
        }
        let stop_drag = label == windows::MAIN || windows::is_quick(label) && desktop.dragging_note;
        if label == windows::QUICK {
            desktop.painted = None;
            desktop.dragging_note = false;
            desktop.dragged_layout = None;
            desktop.pinned = None;
            desktop.mode = Mode::Hidden;
            desktop.pending_focus = None;
            desktop.before_search = Mode::Hidden;
            desktop.search_from = None;
            desktop.standalone = None;
            desktop.epoch += 1;
            if let Some(idle) = desktop.idle.take() {
                idle.abort();
            }
        }
        let exit = desktop.closing_for_quit.as_mut().is_some_and(|closing| {
            closing.remove(label);
            closing.is_empty()
        });
        (exit, desktop.editing.remove(label), stop_drag)
    };
    if stop_drag {
        Native::watch_drag(false);
    }
    if let Some(id) = opened {
        crate::library::document_watch::retarget(app);
        release_note(app, id, label == windows::QUICK);
    }
    if !exit && label == windows::MAIN && quitting(app) {
        for (label, window) in app.webview_windows() {
            if label != windows::MAIN
                && let Err(e) = window.close()
            {
                cancel_quit(app);
                report(Err(e.to_string()));
                break;
            }
        }
    }
    if exit {
        // A first save can finish just before the last window closes, while its
        // asynchronous AX identity capture is still waiting on a host application.
        let missing = app.library(|data| data.notes.hosts_needing_identity());
        for host in missing {
            if let Some(identity) = Native::identity(host) {
                report(app.library(|data| data.notes.remember(host, identity)));
            }
        }
        crate::updates::finish_quit(app);
    }
}

#[cfg(test)]
mod tests;
