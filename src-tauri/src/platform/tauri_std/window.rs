use crate::platform::DesktopIntegration;
use crate::platform::tauri_std::Shell;
use crate::platform::{HostBackend, Native};
use crate::{host::Target, library::notes::NoteId, windows::Builder};
use tauri::{LogicalPosition, LogicalSize, PhysicalPosition, WebviewWindow};

impl crate::platform::WindowPlatform for crate::platform::Native {
    fn configure_window<'a>(builder: Builder<'a>, label: &str) -> Builder<'a> {
        builder
            .decorations(false)
            .shadow(true)
            .skip_taskbar(!crate::windows::uses_taskbar(label))
    }
    fn configure(window: &WebviewWindow, _id: NoteId) -> tauri::Result<()> {
        crate::platform::Native::prepare_caption(window)
    }
    fn destroy_note(window: &WebviewWindow) -> tauri::Result<()> {
        window.destroy()
    }
    fn activating_note() -> bool {
        false
    }
    fn note_spaces(_window: &WebviewWindow, _follows_spaces: bool) -> tauri::Result<()> {
        Ok(())
    }
    fn tile(
        caller: &WebviewWindow,
        left: &WebviewWindow,
        right: &WebviewWindow,
    ) -> tauri::Result<()> {
        if !Native::can_position_windows() {
            return Err(tauri::Error::Io(std::io::Error::other(
                "请使用当前桌面的窗口总览命令",
            )));
        }
        if let Some(m) = caller.current_monitor()? {
            let work = m.work_area();
            let half = work.size.width / 2;
            for (window, x, width) in [
                (left, work.position.x, half),
                (right, work.position.x + half as i32, work.size.width - half),
            ] {
                window.unmaximize()?;
                let outer = window.outer_size()?;
                let inner = window.inner_size()?;
                window.set_position(tauri::PhysicalPosition::new(x, work.position.y))?;
                window.set_size(tauri::PhysicalSize::new(
                    width.saturating_sub(outer.width.saturating_sub(inner.width)),
                    work.size
                        .height
                        .saturating_sub(outer.height.saturating_sub(inner.height)),
                ))?;
            }
        }
        Ok(())
    }
    fn center_over(window: &WebviewWindow, owner: &WebviewWindow) -> tauri::Result<()> {
        if !Native::can_position_windows() {
            return Ok(());
        }
        let origin = owner.outer_position()?;
        let anchor = owner.outer_size()?;
        let monitor = owner.current_monitor()?;
        let size = window
            .outer_size()?
            .to_logical::<f64>(window.scale_factor()?)
            .to_physical::<u32>(owner.scale_factor()?);
        let centered =
            |start, extent, size| i64::from(start) + (i64::from(extent) - i64::from(size)) / 2;
        let mut x = centered(origin.x, anchor.width, size.width);
        let mut y = centered(origin.y, anchor.height, size.height);
        if let Some(monitor) = monitor {
            let work = monitor.work_area();
            let left = i64::from(work.position.x);
            let top = i64::from(work.position.y);
            x = x.clamp(
                left,
                left + i64::from(work.size.width.saturating_sub(size.width)),
            );
            y = y.clamp(
                top,
                top + i64::from(work.size.height.saturating_sub(size.height)),
            );
        }
        window.set_position(PhysicalPosition::new(x as i32, y as i32))
    }
    fn place(
        window: &WebviewWindow,
        origin: LogicalPosition<f64>,
        width: f64,
        height: f64,
        _target: Option<Target>,
        focus: bool,
    ) -> tauri::Result<()> {
        if Native::can_position_windows() {
            let requested = super::geometry::physical(origin);
            if window.outer_position()? != requested {
                window.set_position(requested)?;
            }
        }
        let size = LogicalSize::new(width, height);
        if window.inner_size()? != size.to_physical(window.scale_factor()?) {
            window.set_size(size)?;
        }
        if focus {
            window.show()?;
            window.set_focus()
        } else {
            Native::show_passive(window)
        }
    }
    fn close_active(app: &tauri::AppHandle, multiple: bool) -> Result<(), String> {
        use tauri::{Emitter, Manager};
        if let Some((label, window)) = app
            .webview_windows()
            .into_iter()
            .find(|(_, w)| w.is_focused().unwrap_or(false))
        {
            if label == crate::windows::MAIN && multiple {
                app.emit_to(label, crate::events::EDITOR_ACTION, "close-tab")
                    .map_err(|e| e.to_string())?
            } else {
                window.close().map_err(|e| e.to_string())?
            }
        }
        Ok(())
    }
}
