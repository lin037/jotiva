use std::ffi::CString;

use super::ffi::{jot_copy_text, jot_popup_menu};

use crate::desktop::tray::Status;
use tauri_nspanel::{NSRect, objc2::MainThreadMarker, objc2_foundation::NSString};

pub(crate) fn remember_status_item_position(
    icon: &tauri::tray::TrayIcon,
    identifier: &str,
) -> tauri::Result<()> {
    let name = format!("{identifier}.{}", icon.id().as_ref());
    icon.with_inner_tray_icon(move |tray| {
        if let Some(item) = tray.ns_status_item() {
            item.setAutosaveName(Some(&NSString::from_str(&name)));
        }
    })
}

// AppKit keeps isVisible true when a registered item is squeezed behind
// the camera housing. Compare the frame and display in the same point space.
// Only check horizontal space: auto-hiding the entire menu bar changes Y.
fn fits_menu_bar(item: NSRect, display: NSRect, right: NSRect) -> bool {
    let area = if right.size.width > 0.0 {
        right
    } else {
        display
    };
    item.size.width > 0.0
        && item.origin.x >= area.origin.x
        && item.origin.x + item.size.width <= area.origin.x + area.size.width
}

pub(crate) fn status_item_state(icon: &tauri::tray::TrayIcon) -> Status {
    icon.with_inner_tray_icon(|tray| {
        let Some(item) = tray.ns_status_item() else {
            return Status::Missing;
        };
        if !item.isVisible() {
            return Status::Hidden;
        }
        let Some(window) = MainThreadMarker::new()
            .and_then(|mtm| item.button(mtm))
            .and_then(|button| button.window())
        else {
            return Status::Hidden;
        };
        let Some(screen) = window.screen() else {
            return Status::Crowded;
        };
        if fits_menu_bar(
            window.frame(),
            screen.frame(),
            screen.auxiliaryTopRightArea(),
        ) {
            Status::Available
        } else {
            Status::Crowded
        }
    })
    .unwrap_or(Status::Hidden)
}

pub fn context_menu(
    window: tauri::WebviewWindow,
    labels: Vec<Option<String>>,
    checked_index: Option<isize>,
    x: f64,
    y: f64,
) -> Result<Option<usize>, String> {
    let strings: Vec<_> = labels
        .into_iter()
        .map(|label| label.map(CString::new).transpose())
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let labels: Vec<_> = strings
        .iter()
        .map(|label| label.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()))
        .collect();
    let index = unsafe {
        jot_popup_menu(
            window.ns_window().map_err(|e| e.to_string())?,
            labels.as_ptr(),
            labels.len(),
            checked_index.unwrap_or(-1),
            x,
            y,
        )
    };
    Ok(usize::try_from(index).ok())
}

pub fn copy_text(text: String) -> Result<(), String> {
    let text = CString::new(text).map_err(|e| e.to_string())?;
    if unsafe { jot_copy_text(text.as_ptr()) } {
        Ok(())
    } else {
        Err("无法写入剪贴板".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_nspanel::{NSPoint, NSSize};

    #[test]
    fn menu_bar_excludes_camera_and_respects_display_origin() {
        let rect = |x, width| NSRect::new(NSPoint::new(x, 0.), NSSize::new(width, 32.));
        let screen = rect(0., 1470.);
        let right = rect(825., 645.);
        assert!(!fits_menu_bar(rect(803., 36.), screen, right));
        assert!(!fits_menu_bar(rect(755., 36.), screen, right));
        assert!(fits_menu_bar(rect(825., 36.), screen, right));
        assert!(fits_menu_bar(
            rect(-45., 36.),
            rect(-1440., 1440.),
            NSRect::default()
        ));
        assert!(!fits_menu_bar(rect(-45., 36.), screen, NSRect::default()));
        assert!(!fits_menu_bar(rect(1450., 36.), screen, right));
    }
}
