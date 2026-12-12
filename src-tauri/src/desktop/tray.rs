//! One native menu per process. Icon recovery must not register another
//! global menu listener or keep old menu items alive.
use crate::i18n::t;
use tauri::{
    AppHandle, Manager,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
};

const ID: &str = "main-tray";

struct Tray {
    #[cfg(target_os = "macos")]
    background: std::sync::atomic::AtomicBool,
    menu: Menu<tauri::Wry>,
    labels: Vec<(MenuItem<tauri::Wry>, &'static str)>,
}

fn build_menu(app: &AppHandle) -> tauri::Result<Tray> {
    let menu = Menu::new(app)?;
    let mut labels = Vec::new();
    for group in [
        &[
            ("tray-main", "打开 Jotiva"),
            ("jot-quick", "新建全局便签"),
            ("tray-search", "查找便签和文档"),
            ("jot-standalone", "为当前应用新建贴靠便签"),
            ("jot-dock", "靠边收起 / 展开"),
        ][..],
        &[
            ("tray-startup", "启动与托盘…"),
            ("tray-updates", "软件更新…"),
            ("jot-settings", "设置…"),
        ],
        &[("jot-quit", "退出 Jotiva")],
    ] {
        if !labels.is_empty() {
            menu.append(&PredefinedMenuItem::separator(app)?)?;
        }
        for &(id, source) in group {
            let item = MenuItem::with_id(app, id, t(source), true, None::<&str>)?;
            menu.append(&item)?;
            labels.push((item, source));
        }
    }
    Ok(Tray {
        menu,
        labels,
        #[cfg(target_os = "macos")]
        background: false.into(),
    })
}

pub(crate) fn translate(app: &AppHandle) -> tauri::Result<()> {
    let Some(tray) = app.try_state::<Tray>() else {
        return Ok(());
    };
    for (item, source) in &tray.labels {
        item.set_text(t(source))?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Status {
    Missing,
    #[cfg(target_os = "macos")]
    Hidden,
    #[cfg(target_os = "macos")]
    Crowded,
    Available,
}

pub(crate) fn status(app: &AppHandle) -> Status {
    let Some(icon) = app.tray_by_id(ID) else {
        return Status::Missing;
    };
    #[cfg(target_os = "macos")]
    {
        crate::platform::menu::status_item_state(&icon)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = icon;
        Status::Available
    }
}

pub(crate) fn restore(app: &AppHandle) -> tauri::Result<()> {
    if app.try_state::<Tray>().is_none() {
        app.manage(build_menu(app)?);
    }
    // Recreating an existing macOS status item cannot make space for it.
    #[cfg(target_os = "macos")]
    if app.tray_by_id(ID).is_some() {
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    app.remove_tray_by_id(ID);
    let builder = TrayIconBuilder::with_id(ID)
        .icon(tauri::include_image!("icons/tray.png"))
        .icon_as_template(true)
        .tooltip(&app.package_info().name)
        .menu(&app.state::<Tray>().menu);
    #[cfg(target_os = "macos")]
    let builder = builder
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|icon, event| {
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                super::report(super::open_main(icon.app_handle(), None));
            }
        });
    let _icon = builder.build(app)?;
    #[cfg(target_os = "macos")]
    crate::platform::menu::remember_status_item_position(&_icon, &app.config().identifier)?;
    Ok(())
}

/// macOS lists applications in the Dock, even after their last window closes.
/// Run on the main thread, only at login and ordinary window lifecycle boundaries.
#[cfg(target_os = "macos")]
pub(crate) fn set_background(app: &AppHandle, background: bool) {
    use std::sync::atomic::Ordering;
    use tauri::ActivationPolicy;
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    if tray.background.load(Ordering::Relaxed) == background {
        return;
    }
    // A registered status item can still be hidden by macOS. Keep the Dock
    // unless the user has confirmed the menu bar entry in Settings.
    if background {
        let settings = app.state::<std::sync::Mutex<crate::settings::Settings>>();
        let opted_in = settings.lock().unwrap().preferences.hide_dock_when_closed;
        if !opted_in || status(app) != Status::Available {
            return;
        }
    }
    let policy = if background {
        ActivationPolicy::Accessory
    } else {
        ActivationPolicy::Regular
    };
    match app.set_activation_policy(policy) {
        Ok(()) => tray.background.store(background, Ordering::Relaxed),
        Err(error) => eprintln!("Jotiva Dock: {error}"),
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn window_destroyed(app: &AppHandle, closed: &str) {
    use crate::windows::uses_taskbar;
    if uses_taskbar(closed)
        && !super::quitting(app)
        && !app
            .webview_windows()
            .keys()
            .any(|label| label != closed && uses_taskbar(label))
    {
        set_background(app, true);
    }
}
