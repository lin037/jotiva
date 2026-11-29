// Temporary placements belong to the workspace, never to the saved host layout.
use super::*;
use std::collections::BTreeMap;

pub(super) type Gathered = BTreeMap<NoteId, Placement>;

pub(super) struct Placement {
    pub position: LogicalPosition<f64>,
    original: Original,
    pub(super) size: NoteSize,
    host: HostId,
}

enum Original {
    Shared(Mode),
    Existing {
        position: LogicalPosition<f64>,
        expanded: bool,
        visible: bool,
        search: Option<bool>,
    },
    Temporary,
}

pub fn active(app: &AppHandle) -> bool {
    !app.state::<Mutex<Desktop>>()
        .lock()
        .unwrap()
        .gathered
        .is_empty()
}

struct Arrangement {
    origin: LogicalPosition<f64>,
    size: LogicalSize<f64>,
    screen: host::Rect,
    scale: f64,
    occupied: Vec<(LogicalPosition<f64>, LogicalSize<f64>)>,
}

impl Arrangement {
    fn new(window: &WebviewWindow) -> Result<Self, String> {
        let app = window.app_handle();
        let origin = host::window_origin(window).map_err(|e| e.to_string())?;
        let size = window
            .outer_size()
            .map_err(|e| e.to_string())?
            .to_logical(window.scale_factor().map_err(|e| e.to_string())?);
        let screen = host::screen_at(origin);
        let scale = app
            .state::<Mutex<crate::settings::appearance::Appearance>>()
            .lock()
            .unwrap()
            .scale()
            .max(1.);
        Ok(Self {
            origin,
            size,
            screen,
            scale,
            occupied: Vec::new(),
        })
    }

    fn next(&mut self, frame: LogicalSize<f64>) -> LogicalPosition<f64> {
        let points: Vec<_> = self.occupied.iter().map(|(p, _)| *p).collect();
        let adjacent = windows::beside(self.origin, self.size, frame, self.screen, &points);
        let fits = |p: LogicalPosition<f64>| {
            self.occupied.iter().all(|(other, size)| {
                p.x + frame.width <= other.x
                    || other.x + size.width <= p.x
                    || p.y + frame.height <= other.y
                    || other.y + size.height <= p.y
            })
        };
        let position = if fits(adjacent) {
            adjacent
        } else {
            self.occupied
                .iter()
                .map(|(p, size)| LogicalPosition::new(p.x, p.y + size.height + 8.))
                .find(|p| {
                    p.y + frame.height <= self.screen.y + self.screen.height
                        && p.x + frame.width <= self.screen.x + self.screen.width
                        && fits(*p)
                })
                .unwrap_or(adjacent)
        };
        self.occupied.push((position, frame));
        position
    }
}

pub fn follow_main(window: &WebviewWindow) -> Result<(), String> {
    let app = window.app_handle();
    if !active(app) {
        return Ok(());
    }
    if window.is_minimized().map_err(|e| e.to_string())? {
        return restore(app);
    }
    let mut layout = Arrangement::new(window)?;
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    let mut moves = Vec::new();
    for (&id, placement) in &mut desktop.gathered {
        let position = layout.next(placement.size.expanded(layout.scale));
        if placement.position != position {
            placement.position = position;
            moves.push((
                id,
                position,
                matches!(placement.original, Original::Shared(_)),
            ));
        }
    }
    drop(desktop);
    for (id, position, shared) in moves {
        let label = if shared {
            windows::QUICK.into()
        } else {
            windows::note_label(id)
        };
        if let Some(note) = app.get_webview_window(&label)
            && note.is_visible().map_err(|e| e.to_string())?
        {
            let size = note
                .inner_size()
                .map_err(|e| e.to_string())?
                .to_logical::<f64>(note.scale_factor().map_err(|e| e.to_string())?);
            crate::platform::window::place(&note, position, size.width, size.height, None, false)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn toggle(window: &WebviewWindow) -> Result<(), String> {
    let app = window.app_handle();
    if active(app) {
        return restore(app);
    }
    if window.label() != windows::MAIN || !crate::platform::host_windows() {
        return Ok(());
    }
    let mut arrangement = Arrangement::new(window)?;
    let ids = app
        .state::<RwLock<Notes>>()
        .read()
        .unwrap()
        .attached_notes();
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    // A parked shared panel may still contain the last host's live editor.
    let shared = desktop
        .current_note()
        .or_else(|| match (desktop.mode, desktop.painted) {
            (Mode::Hidden, Some(Mode::Edit(id) | Mode::Summary(id)))
                if !desktop.note_windows.contains_key(&id)
                    && app.get_webview_window(windows::QUICK).is_some() =>
            {
                Some(id)
            }
            _ => None,
        });
    for &(host, id) in &ids {
        let dimensions = desktop
            .note_windows
            .get(&id)
            .map(|w| w.size)
            .or_else(|| desktop.attachments.get(&host).map(|a| a.size))
            .unwrap_or_default();
        let frame = dimensions.expanded(arrangement.scale);
        let position = arrangement.next(frame);
        let original = if shared == Some(id) {
            Original::Shared(desktop.mode)
        } else if let Some(note) = desktop.note_windows.get_mut(&id) {
            let old = Original::Existing {
                position: note.position,
                expanded: note.expanded,
                visible: note.visible,
                search: note.search.take(),
            };
            note.expanded = true;
            old
        } else {
            let mut note = note_windows::NoteWindow::new(Some(host), position, true);
            note.size = dimensions;
            desktop.note_windows.insert(id, note);
            Original::Temporary
        };
        desktop.gathered.insert(
            id,
            Placement {
                position,
                original,
                size: dimensions,
                host,
            },
        );
    }
    drop(desktop);
    for (_, id) in ids {
        let result = if shared == Some(id) {
            transition(app, Mode::Edit(id), false, true)
        } else {
            note_windows::update(app, id, true, false)
        };
        if let Err(error) = result {
            report(restore(app));
            return Err(error);
        }
    }
    Ok(())
}

pub fn restore(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<Desktop>>();
    let saved = std::mem::take(&mut state.lock().unwrap().gathered);
    let mut result = Ok(());
    for (id, placement) in saved {
        if app.state::<RwLock<Notes>>().read().unwrap().host(id) != Some(placement.host) {
            continue;
        }
        let restored = match placement.original {
            Original::Shared(mode) => {
                if state.lock().unwrap().current_note() != Some(id) {
                    continue;
                }
                transition(app, mode, false, true)
            }
            Original::Existing {
                position,
                expanded,
                visible,
                search,
            } => {
                let mut desktop = state.lock().unwrap();
                let Some(note) = desktop.note_windows.get_mut(&id) else {
                    continue;
                };
                if note.host.is_none() {
                    continue;
                }
                note.position = position;
                note.size = placement.size;
                note.expanded = expanded;
                note.search = search;
                note.dragged = false;
                drop(desktop);
                note_windows::update(app, id, visible, false)
            }
            Original::Temporary => note_windows::release_gathered(app, id),
        };
        result = result.and(restored);
    }
    result
}
