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

const GAP: f64 = 8.;

#[derive(Default)]
struct Rows {
    x: f64,
    y: f64,
    height: f64,
}

impl Rows {
    fn place(&mut self, area: host::Rect, frame: LogicalSize<f64>) -> Option<LogicalPosition<f64>> {
        if frame.width > area.width {
            return None;
        }
        let wrap = self.x + frame.width > area.width;
        let y = if wrap {
            self.y + self.height + GAP
        } else {
            self.y
        };
        if y + frame.height > area.height {
            return None;
        }
        if wrap {
            self.x = 0.;
            self.y = y;
            self.height = 0.;
        }
        let point = LogicalPosition::new(area.x + self.x, area.y + y);
        self.x += frame.width + GAP;
        self.height = self.height.max(frame.height);
        Some(point)
    }
}

struct Arrangement {
    editor_top: f64,
    areas: [host::Rect; 4],
    rows: [Rows; 4],
    screen: host::Rect,
    scale: f64,
    overflow: usize,
}

impl Arrangement {
    fn around(
        origin: LogicalPosition<f64>,
        size: LogicalSize<f64>,
        screen: host::Rect,
        scale: f64,
    ) -> Self {
        let (left, top) = (screen.x + GAP, screen.y + GAP);
        let (right, bottom) = (
            screen.x + screen.width - GAP,
            screen.y + screen.height - GAP,
        );
        let x = origin.x.clamp(left, right.max(left));
        let end = (origin.x + size.width).clamp(x, right.max(x));
        let y = origin.y.clamp(top, bottom.max(top));
        let lower = (origin.y + size.height).clamp(y, bottom.max(y));
        let area = |x, y, width, height| host::Rect {
            x,
            y,
            width,
            height,
        };
        let areas = [
            area(end + GAP, top, right - end - GAP, bottom - top),
            area(left, top, x - left - GAP, bottom - top),
            area(x, top, end - x, y - GAP - top),
            area(x, lower + GAP, end - x, bottom - lower - GAP),
        ];
        Self {
            editor_top: y,
            areas,
            rows: Default::default(),
            screen,
            scale,
            overflow: 0,
        }
    }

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
        Ok(Self::around(origin, size, screen, scale))
    }

    fn positions(
        mut self,
        sizes: impl Iterator<Item = NoteSize>,
    ) -> Vec<(NoteSize, LogicalPosition<f64>)> {
        let mut positions = Vec::with_capacity(sizes.size_hint().0);
        let mut sides = Vec::new();
        for size in sizes {
            let frame = size.expanded(self.scale);
            let slot = self
                .areas
                .iter()
                .zip(&mut self.rows)
                .enumerate()
                .find_map(|(i, (area, rows))| rows.place(*area, frame).map(|point| (i, point)));
            let point = match slot {
                Some((side, mut point)) => {
                    if side == 1 {
                        let left = self.areas[1];
                        point.x = left.x + left.width - (point.x - left.x) - frame.width;
                    }
                    if side < 2 {
                        sides.push((positions.len(), side));
                    }
                    point
                }
                None => self.overflow_position(frame),
            };
            positions.push((size, point));
        }
        // Align the whole stack with the editor while keeping the last note on screen.
        for (index, side) in sides {
            let area = self.areas[side];
            let row = &self.rows[side];
            let spare = (area.height - row.y - row.height).max(0.);
            positions[index].1.y += (self.editor_top - area.y).clamp(0., spare);
        }
        positions
    }

    fn overflow_position(&mut self, frame: LogicalSize<f64>) -> LogicalPosition<f64> {
        // When neither margin can hold a full window, keep the middle of the
        // editor accessible and expose the next window's title at the screen edge.
        let right_used = self.rows[0].height > 0.;
        let left_used = self.rows[1].height > 0.;
        let one_edge_free = right_used != left_used;
        let right = if one_edge_free {
            !right_used
        } else {
            self.overflow.is_multiple_of(2) == (self.areas[0].width >= self.areas[1].width)
        };
        let room = (self.screen.height - frame.height - 2. * GAP).max(0.);
        let rows = (room / (frame.height + GAP)).floor() as usize + 1;
        let index = if one_edge_free {
            self.overflow
        } else {
            self.overflow / 2
        };
        self.overflow += 1;
        let y =
            ((index % rows) as f64 * (frame.height + GAP) + (index / rows) as f64 * 32.).min(room);
        let x = if right {
            (self.screen.width - frame.width - 2. * GAP).max(0.)
        } else {
            0.
        };
        LogicalPosition::new(self.screen.x + GAP + x, self.screen.y + GAP + y)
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
    let layout = Arrangement::new(window)?;
    let state = app.state::<Mutex<Desktop>>();
    let mut desktop = state.lock().unwrap();
    let mut moves = Vec::new();
    let positions = layout.positions(desktop.gathered.values().map(|p| p.size));
    for ((&id, placement), (_, position)) in desktop.gathered.iter_mut().zip(positions) {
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
    let arrangement = Arrangement::new(window)?;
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
    let positions = arrangement.positions(ids.iter().map(|&(host, id)| {
        desktop
            .note_windows
            .get(&id)
            .map(|w| w.size)
            .or_else(|| desktop.attachments.get(&host).map(|a| a.size))
            .unwrap_or_default()
    }));
    for (&(host, id), (dimensions, position)) in ids.iter().zip(positions) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn left_editor() -> Arrangement {
        Arrangement::around(
            LogicalPosition::new(8., 8.),
            LogicalSize::new(640., 720.),
            host::Rect {
                x: 0.,
                y: 0.,
                width: 1200.,
                height: 760.,
            },
            1.,
        )
    }

    #[test]
    fn two_notes_fit_beside_the_editor_without_covering_text() {
        let frame = NoteSize::default().expanded(1.);
        let slots = left_editor().positions(std::iter::repeat_n(NoteSize::default(), 2));
        let (first, second) = (slots[0].1, slots[1].1);
        for point in [first, second] {
            assert!(point.x >= 648., "note overlaps main document at {point:?}");
            assert!(point.x + frame.width <= 1200. && point.y + frame.height <= 760.);
        }
        assert!(first.y + frame.height <= second.y || second.y + frame.height <= first.y);
    }

    #[test]
    fn stack_follows_editor_vertically_until_it_reaches_screen_edge() {
        let layout = Arrangement::around(
            LogicalPosition::new(8., 160.),
            LogicalSize::new(640., 560.),
            host::Rect {
                x: 0.,
                y: 0.,
                width: 1200.,
                height: 760.,
            },
            1.,
        );
        let slots = layout.positions(std::iter::once(NoteSize::default()));
        assert_eq!(slots[0].1.y, 160.);
    }

    #[test]
    fn overflow_leaves_the_two_readable_notes_uncovered() {
        let frame = NoteSize::default().expanded(1.);
        let slots = left_editor().positions(std::iter::repeat_n(NoteSize::default(), 3));
        let (first, second, third) = (slots[0].1, slots[1].1, slots[2].1);
        assert!(third.x + frame.width <= first.x.min(second.x));
    }

    #[test]
    #[ignore = "layout timing only"]
    fn gather_layout_workload() {
        for count in [2, 16, 64] {
            let start = Instant::now();
            for _ in 0..100 {
                std::hint::black_box(
                    left_editor().positions(std::iter::repeat_n(NoteSize::default(), count)),
                );
            }
            println!("{count} notes: {:?} per layout", start.elapsed() / 100);
        }
    }
}
