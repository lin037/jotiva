use crate::library::LibraryAccess;
use crate::platform::DesktopIntegration;
use crate::platform::WindowPlatform;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::{
    events,
    host::{Rect, Target},
    library::notes::NoteId,
};

pub type Builder<'a> = WebviewWindowBuilder<'a, tauri::Wry, AppHandle>;

fn builder(app: &AppHandle, label: impl AsRef<str>) -> Builder<'_> {
    let label = label.as_ref();
    let platform = serde_json::json!({
        "os": std::env::consts::OS,
        "hostWindows": crate::platform::host_windows(),
        "language": crate::i18n::language(),
        "updatesEnabled": crate::updates::enabled(app),
    });
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::default())
        .on_navigation(|url| url.scheme() != "file")
        .initialization_script(format!("window.__jotPlatform = {platform}"));
    crate::platform::Native::configure_window(builder, label)
}

/// Release the WebView IPC callback before creating another WebView2 controller.
/// AppKit operations in the same command must still run on the UI thread.
pub async fn on_main_thread<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    crate::desktop::app()
        .run_on_main_thread(move || {
            let _ = send.send(task());
        })
        .map_err(|e| e.to_string())?;
    receive.await.map_err(|e| e.to_string())?
}

pub const MAIN: &str = "main";
pub const SETTINGS: &str = "settings";
pub const QUICK: &str = "quick";

// Only independent, minimizable windows need a Dock or taskbar entry.
pub(crate) fn uses_taskbar(label: &str) -> bool {
    matches!(label, MAIN | SETTINGS) || document_id(label).is_some()
}

fn show_standard(window: &WebviewWindow) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    crate::desktop::tray::set_background(window.app_handle(), false);
    window.show()?;
    window.set_focus()
}

pub(crate) fn export_renderer(app: &AppHandle, label: &str) -> tauri::Result<()> {
    builder(app, label)
        .visible(false)
        .focused(false)
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .inner_size(1000.0, 900.0)
        .build()
        .map(|_| ())
}

#[derive(Clone, Copy)]
pub enum QuickSize {
    Summary,
    DockDrawer(usize),
    Edit,
    Search,
}

#[derive(Clone, Copy, Default)]
pub struct NoteSize {
    width: Option<f64>,
    edit_height: Option<f64>,
    summary_height: Option<f64>,
}

impl NoteSize {
    pub fn expanded(self, scale: f64) -> LogicalSize<f64> {
        LogicalSize::new(
            self.width.unwrap_or(384.0 * scale),
            self.edit_height.unwrap_or(352.0 * scale),
        )
    }

    fn folded(self, scale: f64) -> LogicalSize<f64> {
        LogicalSize::new(
            self.expanded(scale).width,
            self.summary_height.unwrap_or(96.0 * scale),
        )
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub fn record(&mut self, width: f64, height: f64, expanded: bool) {
        self.width = Some(width);
        if expanded {
            self.edit_height = Some(height);
        } else {
            self.summary_height = Some(height);
        }
    }
}

pub fn main(app: &AppHandle) -> tauri::Result<()> {
    let window = match app.get_webview_window(MAIN) {
        Some(window) => {
            if window.is_minimized()? {
                window.unminimize()?;
            }
            window
        }
        None => builder(app, MAIN)
            .title("Jotiva")
            .inner_size(940.0, 640.0)
            .min_inner_size(580.0, 400.0)
            .visible(false)
            .build()?,
    };
    crate::platform::Native::prepare_caption(&window)?;
    show_standard(&window)
}

pub fn document_id(label: &str) -> Option<NoteId> {
    label.strip_prefix("document-")?.parse().ok()
}

pub fn document(app: &AppHandle, id: NoteId, title: &str, name_on_open: bool) -> tauri::Result<()> {
    let label = format!("document-{id}");
    let window = match app.get_webview_window(&label) {
        Some(window) => window,
        None => builder(app, label)
            .initialization_script(format!("window.__jotPlatform.nameOnOpen = {name_on_open}"))
            .title(title)
            .inner_size(700.0, 560.0)
            .min_inner_size(380.0, 280.0)
            .visible(false)
            .build()?,
    };
    window.unminimize()?;
    crate::platform::Native::prepare_caption(&window)?;
    show_standard(&window)
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsSection {
    Startup,
    Updates,
    Appearance,
    Editor,
    Images,
    ImageUpload,
    Filing,
    Shortcuts,
    Windows,
}

pub fn settings(app: &AppHandle, section: Option<SettingsSection>) -> tauri::Result<()> {
    let window = match app.get_webview_window(SETTINGS) {
        Some(window) => {
            if let Some(section) = section {
                app.emit_to(SETTINGS, events::SETTINGS_SECTION, section)?;
            }
            window
        }
        None => builder(app, SETTINGS)
            .title(crate::i18n::t("Jotiva 设置"))
            .inner_size(680.0, 510.0)
            .min_inner_size(475.0, 395.0)
            .initialization_script(format!(
                "window.__jotSettingsSection = {}",
                serde_json::to_string(&section.unwrap_or(SettingsSection::Appearance))
                    .expect("serialize settings section")
            ))
            .visible(false)
            .build()?,
    };

    crate::platform::Native::prepare_caption(&window)?;
    if window.is_minimized()? {
        window.unminimize()?;
    }
    if let Some(main) = app.get_webview_window(MAIN)
        && main.is_visible()?
        && !main.is_minimized()?
    {
        crate::platform::Native::center_over(&window, &main)?;
    }
    show_standard(&window)
}

pub fn picker_owner(label: &str) -> Option<(NoteId, &str)> {
    let (id, owner) = label.strip_prefix("attach-")?.split_once('-')?;
    Some((id.parse().ok()?, owner))
}

pub fn attachment_picker(owner: &WebviewWindow, id: NoteId) -> tauri::Result<()> {
    let app = owner.app_handle();
    let label = format!("attach-{id}-{}", owner.label());
    let picker = match app.get_webview_window(&label) {
        Some(window) => window,
        None => {
            let window = builder(app, label)
                .title(crate::i18n::t("贴靠到应用"))
                .inner_size(460.0, 380.0)
                .min_inner_size(320.0, 240.0)
                .parent(owner)?
                .visible(false)
                .build()?;
            crate::platform::Native::prepare_caption(&window)?;
            crate::platform::Native::center_over(&window, owner)?;
            window
        }
    };
    picker.unminimize()?;
    picker.show()?;
    picker.set_focus()
}

pub fn note_label(id: NoteId) -> String {
    format!("quick-{id}")
}

pub fn note_id(label: &str) -> Option<NoteId> {
    label.strip_prefix("quick-")?.parse().ok()
}

pub fn is_quick(label: &str) -> bool {
    label == QUICK || note_id(label).is_some()
}

pub fn quick(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    quick_window(app, QUICK, 0, false)
}

pub fn quick_window(
    app: &AppHandle,
    label: &str,
    id: NoteId,
    edit_on_open: bool,
) -> tauri::Result<WebviewWindow> {
    match app.get_webview_window(label) {
        Some(window) => Ok(window),
        None => {
            let window = builder(app, label)
                .initialization_script(format!("window.__jotPlatform.editOnOpen = {edit_on_open}"))
                .title(crate::i18n::t("Jotiva 便签"))
                .inner_size(384.0, 352.0)
                .resizable(true)
                .minimizable(false)
                .always_on_top(true)
                .accept_first_mouse(true)
                .focused(false)
                .visible(false)
                .build()?;
            crate::platform::Native::configure(&window, id)?;
            Ok(window)
        }
    }
}

pub fn present(
    window: &WebviewWindow,
    size: QuickSize,
    target: Option<Target>,
    docked: bool,
    saved_origin: Option<LogicalPosition<f64>>,
    note_size: NoteSize,
    focus: bool,
) -> tauri::Result<()> {
    let is_note = matches!(size, QuickSize::Edit | QuickSize::Summary);
    let saved_origin = saved_origin.filter(|_| is_note);
    let screen = match saved_origin {
        Some(point) => crate::platform::Native::screen_at(point),
        None => target.map_or_else(crate::platform::Native::visible_screen, |target| {
            target.screen
        }),
    };
    let scale = window.library(|data| data.appearance.scale()).max(1.0);
    let scaled = |width, height| LogicalSize::new(width * scale, height * scale);
    let preferred = match size {
        QuickSize::Summary => note_size.folded(scale),
        QuickSize::Edit => note_size.expanded(scale),
        QuickSize::DockDrawer(count) => LogicalSize::new(
            280.0,
            (128.0 + count as f64 * 56.0).clamp(220.0, (screen.height * 0.78).max(220.0)),
        ),
        QuickSize::Search => scaled(472.0, 458.0),
    };
    let limit = LogicalSize::new(
        (screen.width - 16.0).max(1.0),
        (screen.height - 16.0).max(1.0),
    );
    let width = preferred.width.min(limit.width);
    let height = preferred.height.min(limit.height);
    let minimum = match size {
        QuickSize::DockDrawer(_) => LogicalSize::new(240.0, 180.0),
        QuickSize::Summary => LogicalSize::new(248.0, 44.0),
        _ => LogicalSize::new(248.0, 145.0),
    };
    let centered = matches!(size, QuickSize::Search)
        || (target.is_none() && saved_origin.is_none() && !docked);
    // Reserve the same screen footprint for both states so rendering the
    // shorter view doesn't pick a new default anchor or relax edge clamping.
    let anchor_height = if is_note {
        note_size
            .expanded(scale)
            .height
            .max(note_size.folded(scale).height)
            .min(limit.height)
    } else {
        height
    };
    let origin = if matches!(size, QuickSize::DockDrawer(_)) {
        let left = window
            .state::<Mutex<crate::settings::Settings>>()
            .lock()
            .unwrap()
            .preferences
            .notes
            .dock_edge
            == crate::settings::Edge::Left;
        LogicalPosition::new(
            if left {
                screen.x
            } else {
                screen.x + screen.width - width
            },
            screen.y + (screen.height - height) / 2.,
        )
    } else {
        position(
            screen,
            width,
            anchor_height,
            centered,
            if docked { None } else { saved_origin },
        )
    };
    // Increasing the minimum on a folded window can resize it immediately.
    // Apply that constraint after placing the full-height frame in one step.
    let current = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let grow_minimum = minimum.width > current.width || minimum.height > current.height;
    if !grow_minimum {
        window.set_min_size(Some(minimum))?;
    }
    crate::platform::Native::place(window, origin, width, height, target, focus)?;
    if grow_minimum {
        window.set_min_size(Some(minimum))?;
    }
    Ok(())
}

pub fn default_note_position(screen: Rect, scale: f64) -> LogicalPosition<f64> {
    position(screen, 384. * scale, 352. * scale, false, None)
}

pub fn beside(
    parent: LogicalPosition<f64>,
    parent_size: LogicalSize<f64>,
    child_size: LogicalSize<f64>,
    screen: Rect,
    occupied: &[LogicalPosition<f64>],
) -> LogicalPosition<f64> {
    let (width, height) = (child_size.width, child_size.height);
    let offsets = [
        (parent_size.width + 8.0, 0.0),
        (-width - 8.0, 0.0),
        (0.0, parent_size.height + 8.0),
        (0.0, -height - 8.0),
    ];
    let at = |(x, y)| {
        position(
            screen,
            width,
            height,
            false,
            Some(LogicalPosition::new(parent.x + x, parent.y + y)),
        )
    };
    let distinct = |point: &LogicalPosition<f64>| {
        std::iter::once(&parent)
            .chain(occupied)
            .all(|other| (other.x - point.x).abs() >= 28.0 || (other.y - point.y).abs() >= 28.0)
    };
    let adjacent = offsets.into_iter().map(at).find(|p| {
        distinct(p)
            && (p.x >= parent.x + parent_size.width
                || p.x + width <= parent.x
                || p.y >= parent.y + parent_size.height
                || p.y + height <= parent.y)
    });
    adjacent
        .or_else(|| {
            let cascade = (1..=occupied.len() + 2).flat_map(|step| {
                let offset = 32.0 * step as f64;
                [
                    (-offset, offset),
                    (offset, -offset),
                    (-offset, -offset),
                    (offset, offset),
                ]
            });
            offsets.into_iter().chain(cascade).map(at).find(distinct)
        })
        .unwrap_or_else(|| at((0.0, 0.0)))
}

fn position(
    screen: Rect,
    width: f64,
    height: f64,
    centered: bool,
    saved_origin: Option<LogicalPosition<f64>>,
) -> LogicalPosition<f64> {
    if centered {
        return LogicalPosition::new(
            screen.x + (screen.width - width) / 2.0,
            screen.y + (screen.height - height) / 2.0,
        );
    }
    const GAP: f64 = 8.0;
    let right = screen.x + (screen.width - width - GAP).max(0.0);
    let left = (screen.x + GAP).min(right);
    let bottom = screen.y + (screen.height - height - GAP).max(0.0);
    let top = (screen.y + GAP).min(bottom);
    // Keep unsited notes out of the upper-right system notification banner area.
    let origin = saved_origin.unwrap_or(LogicalPosition::new(right, (top + bottom) / 2.0));
    LogicalPosition::new(origin.x.clamp(left, right), origin.y.clamp(top, bottom))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ordinary_windows_keep_a_taskbar_entry() {
        for label in [MAIN, SETTINGS, "document-43"] {
            assert!(uses_taskbar(label), "{label}");
        }
        for label in [
            QUICK,
            &note_label(43),
            "attach-43-main",
            crate::exports::RENDERER_LABEL_PREFIX,
        ] {
            assert!(!uses_taskbar(label), "{label}");
        }
    }

    #[test]
    fn new_note_fits_beside_a_folded_origin_even_at_the_right_screen_edge() {
        let screen = Rect {
            x: 0.,
            y: 0.,
            width: 1100.,
            height: 760.,
        };
        let folded = LogicalSize::new(320., 76.);
        let edit = LogicalSize::new(384., 352.);
        let parent = LogicalPosition::new(772., 120.);
        let first = beside(parent, folded, edit, screen, &[]);
        assert!(first.x + edit.width <= parent.x);
        let second = beside(parent, folded, edit, screen, &[first]);
        assert_ne!(first, second);
        assert_ne!(second, parent);
        assert!(second.x + edit.width <= screen.width && second.y + edit.height <= screen.height);
    }

    #[test]
    fn placement_uses_screen_coordinates_and_keeps_the_note_reachable() {
        let screen = Rect {
            x: -1440.0,
            y: 25.0,
            width: 1440.0,
            height: 850.0,
        };
        assert_eq!(
            position(screen, 320.0, 76.0, false, None),
            LogicalPosition::new(-328.0, 412.0)
        );
        let moved = LogicalPosition::new(-551.0, 238.0);
        assert_eq!(position(screen, 320.0, 76.0, false, Some(moved)), moved);
        let disconnected = LogicalPosition::new(1800.0, -400.0);
        assert_eq!(
            position(screen, 320.0, 76.0, false, Some(disconnected)),
            LogicalPosition::new(-328.0, 33.0)
        );
        let small = Rect {
            width: 50.0,
            height: 50.0,
            ..screen
        };
        assert_eq!(position(small, 320.0, 76.0, false, None).x, screen.x);
    }
}
