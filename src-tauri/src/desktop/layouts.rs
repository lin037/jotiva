use crate::library::LibraryAccess;
use crate::platform::DesktopIntegration;
// Host ids belong to the current OS session. Persist the layout under the
// library's stable source id and only restore documents still on that source.
use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
struct Placement {
    position: Option<LogicalPosition<f64>>,
    expanded: bool,
}

#[derive(Serialize, Deserialize)]
struct Layout {
    screen: host::Rect,
    primary: Option<NoteId>,
    notes: BTreeMap<NoteId, Placement>,
}

impl Layout {
    fn place(&self, desktop: &mut Desktop, host: HostId, id: NoteId, primary: bool) {
        let Some(saved) = self.notes.get(&id) else {
            return;
        };
        let attachment = desktop.attachments.entry(host).or_default();
        let screen = *attachment.screen.get_or_insert(self.screen);
        let mut position = saved.position;
        if screen != self.screen
            && let Some(point) = position.as_mut()
        {
            move_to_screen(point, self.screen, screen);
        }
        if primary {
            attachment.selected = Some(id);
            attachment.expanded = saved.expanded;
            attachment.position = position;
        } else if let Some(position) = position {
            desktop.note_windows.insert(
                id,
                note_windows::NoteWindow::new(Some(host), position, saved.expanded),
            );
        }
    }
}

struct Snapshot {
    attachments: HashMap<HostId, Attachment>,
    notes: HashMap<NoteId, Placement>,
}
impl From<&Desktop> for Snapshot {
    fn from(desktop: &Desktop) -> Self {
        Self {
            attachments: desktop.attachments.clone(),
            notes: desktop
                .note_windows
                .iter()
                .map(|(&id, w)| {
                    (
                        id,
                        Placement {
                            position: Some(w.position),
                            expanded: w.expanded,
                        },
                    )
                })
                .collect(),
        }
    }
}

pub struct Layouts {
    file: PathBuf,
    hosts: BTreeMap<NoteId, Layout>,
}

impl Layouts {
    pub fn load(file: PathBuf) -> io::Result<Self> {
        let hosts = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(e),
        };
        Ok(Self { file, hosts })
    }

    fn capture(&mut self, snapshot: &Snapshot, library: &Notes, host: HostId) {
        let Some(origin) = library.origin_for_host(host) else {
            return;
        };
        let Some(attachment) = snapshot.attachments.get(&host) else {
            return;
        };
        let Some(screen) = attachment.screen.filter(|s| s.width > 0. && s.height > 0.) else {
            return;
        };
        let mut notes = BTreeMap::new();
        for id in library.saved_on_host(host) {
            let placement = if let Some(window) = snapshot.notes.get(&id) {
                Placement {
                    position: window.position,
                    expanded: window.expanded,
                }
            } else if attachment.selected == Some(id) {
                Placement {
                    position: attachment.position,
                    expanded: attachment.expanded,
                }
            } else {
                continue;
            };
            notes.insert(id, placement);
        }
        if !notes.is_empty() {
            self.hosts.insert(
                origin,
                Layout {
                    screen,
                    primary: attachment.selected,
                    notes,
                },
            );
        }
    }

    pub(super) fn reattach(&self, desktop: &mut Desktop, origin: NoteId, id: NoteId, host: HostId) {
        if let Some(layout) = self.hosts.get(&origin) {
            let primary = desktop
                .attachments
                .get(&host)
                .is_none_or(|a| a.selected.is_none());
            layout.place(desktop, host, id, primary);
        }
    }

    pub(super) fn restore(
        &self,
        desktop: &mut Desktop,
        library: &Notes,
        origin: NoteId,
        host: HostId,
    ) {
        let Some(layout) = self.hosts.get(&origin) else {
            return;
        };
        for &id in layout.notes.keys() {
            if library.host(id) == Some(host) {
                layout.place(desktop, host, id, Some(id) == layout.primary);
            }
        }
    }
}

// Snapshot at the two lifecycle boundaries which discard host/window state.
// Opening or activating a host never reads a file or writes a snapshot.
pub(super) fn save(app: &AppHandle, closed: Option<HostId>) -> Result<(), String> {
    let state = app.state::<Mutex<Desktop>>();
    let (mut snapshot, dragged, notes) = {
        let desktop = state.lock().unwrap();
        if closed.is_some_and(|h| {
            desktop
                .attachments
                .get(&h)
                .is_none_or(|a| a.selected.is_none())
        }) {
            return Ok(());
        }
        let notes: Vec<_> = desktop
            .note_windows
            .iter()
            .filter_map(|(&id, w)| w.dragged.then_some(id))
            .collect();
        (Snapshot::from(&*desktop), desktop.dragged_layout, notes)
    };
    if let Some(LayoutOwner::Host(host)) = dragged
        && let Some(window) = app.get_webview_window(windows::QUICK)
        && let Some(layout) = snapshot.attachments.get_mut(&host)
    {
        layout.position = Some(Native::window_origin(&window).map_err(|e| e.to_string())?);
    }
    for id in notes {
        if let Some(window) = app.get_webview_window(&windows::note_label(id))
            && let Some(note) = snapshot.notes.get_mut(&id)
        {
            note.position = Some(Native::window_origin(&window).map_err(|e| e.to_string())?);
        }
    }
    app.library(|data| {
        let layouts = &mut data.layouts;
        layouts
            .hosts
            .retain(|origin, _| data.notes.has_origin(*origin));
        if let Some(host) = closed {
            layouts.capture(&snapshot, &data.notes, host);
        } else {
            for &host in snapshot.attachments.keys() {
                layouts.capture(&snapshot, &data.notes, host);
            }
        }
        crate::storage::write_json(&layouts.file, &layouts.hosts).map_err(|e| e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_restores_both_notes_under_the_new_host_id() {
        let directory = std::env::temp_dir().join(format!("jot-layouts-{}", uuid::Uuid::new_v4()));
        let notes_path = directory.join("notes");
        let file = directory.join("layouts.json");
        let mut library = Notes::load(notes_path.clone()).unwrap();
        let first = library.create_window_note(Some(4), "Test".into()).unwrap();
        let second = library.create_window_note(Some(4), "Test".into()).unwrap();
        let origin = library.origin_for_host(4).unwrap();
        let identity = host::WindowIdentity {
            app: "test".into(),
            instance: None,
            ambiguous: false,
            session: Some("window".into()),
            document: None,
            title: None,
        };
        library.remember(4, identity.clone()).unwrap();
        let screen = host::Rect {
            x: 0.,
            y: 0.,
            width: 1200.,
            height: 800.,
        };
        let point = LogicalPosition::new(90., 180.);
        let other = LogicalPosition::new(540., 260.);
        let mut desktop = Desktop::default();
        desktop.attachments.insert(
            4,
            Attachment {
                screen: Some(screen),
                selected: Some(first),
                expanded: true,
                position: Some(point),
                ..Default::default()
            },
        );
        desktop
            .note_windows
            .insert(second, note_windows::NoteWindow::new(Some(4), other, false));
        let mut layouts = Layouts::load(file.clone()).unwrap();
        layouts.capture(&Snapshot::from(&desktop), &library, 4);
        crate::storage::write_json(&file, &layouts.hosts).unwrap();
        // Platforms without durable host identity can still restore one note when
        // its owner explicitly selects a destination after restarting.
        let mut manual = Desktop::default();
        layouts.reattach(&mut manual, origin, second, 99);
        assert_eq!(manual.attachments[&99].selected, Some(second));
        assert_eq!(manual.attachments[&99].position, Some(other));
        assert!(!manual.attachments[&99].expanded);
        layouts.reattach(&mut manual, origin, first, 99);
        assert_eq!(manual.attachments[&99].selected, Some(second));
        assert!(manual.note_windows[&first].expanded);
        assert_eq!(manual.note_windows[&first].position, point);
        let mut library = Notes::load(notes_path).unwrap();
        assert!(library.restore(origin, 99, &identity));
        let mut desktop = Desktop::default();
        Layouts::load(file)
            .unwrap()
            .restore(&mut desktop, &library, origin, 99);
        let primary = &desktop.attachments[&99];
        assert!(
            primary.expanded && primary.selected == Some(first) && primary.position == Some(point)
        );
        let sibling = &desktop.note_windows[&second];
        assert!(!sibling.expanded && sibling.position == other && sibling.host == Some(99));
        fs::remove_dir_all(directory).unwrap();
    }
}
