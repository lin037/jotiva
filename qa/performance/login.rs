// Only compiled into the isolated QA copy. Never modifies login items.
use crate::{desktop, menus};
use tauri::{AppHandle, Manager, menu::MenuEvent};
use tauri_nspanel::{
    NSPoint,
    objc2::MainThreadMarker,
    objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventModifierFlags, NSEventType,
    },
};
use tauri_plugin_autostart::ManagerExt;

// Deliver a left click to this QA process's own status window only.
fn click_tray(app: &AppHandle) {
    assert!(desktop::tray::status(app) == desktop::tray::Status::Available);
    app.tray_by_id("main-tray").unwrap().with_inner_tray_icon(|icon| {
        let item = icon.ns_status_item().unwrap();
        assert!(item.isVisible());
        let button = item.button(MainThreadMarker::new().unwrap()).unwrap();
        assert!(button.image().is_some());
        let window = button.window().unwrap();
        let size = button.frame().size;
        let center = NSPoint::new(size.width / 2., size.height / 2.);
        let target = button.hitTest(center).unwrap();
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind, center, NSEventModifierFlags::empty(),
                0., window.windowNumber(), None, 1, 1, 1.,
            ).unwrap();
            if kind == NSEventType::LeftMouseDown {
                target.mouseDown(&event);
            } else {
                target.mouseUp(&event);
            }
        }
    }).unwrap();
}

fn snapshot(app: &AppHandle) {
    let policy =
        NSApplication::sharedApplication(MainThreadMarker::new().unwrap()).activationPolicy();
    let tray_frame = app.tray_by_id("main-tray").unwrap().rect().unwrap();
    let webviews = app.webview_windows();
    let quick_focused = webviews.iter().any(|(label, window)| {
        crate::windows::is_quick(label) && window.is_focused().unwrap_or(false)
    });
    let mut windows: Vec<_> = webviews.into_keys().collect();
    windows.sort();
    let minimized = app
        .get_webview_window(crate::windows::MAIN)
        .is_some_and(|window| window.is_minimized().unwrap());
    println!(
        "QA {}",
        serde_json::json!({
            "dock": policy == NSApplicationActivationPolicy::Regular,
            "trayFrame": tray_frame, "quickFocused": quick_focused,
            "windows": windows, "minimized": minimized, "tray": desktop::tray::status(app),
        })
    );
}

pub fn ready(app: &AppHandle) {
    snapshot(app);
    let handle = app.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            let command = line.unwrap();
            let app = handle.clone();
            handle
                .run_on_main_thread(move || {
                    match command.as_str() {
                        "click" => click_tray(&app),
                        "hide-icon" | "show-icon" => app
                            .tray_by_id("main-tray")
                            .unwrap()
                            .with_inner_tray_icon(move |icon| {
                                icon.ns_status_item()
                                    .unwrap()
                                    .setVisible(command == "show-icon")
                            })
                            .unwrap(),
                        "shortcut" => {
                            let state = app.state::<std::sync::Mutex<crate::settings::Settings>>();
                            let settings = state.lock().unwrap();
                            assert!(
                                settings.shortcut_error.is_none(),
                                "{:?}",
                                settings.shortcut_error
                            );
                            let key: global_hotkey::hotkey::HotKey = settings
                                .preferences
                                .open_workspace
                                .as_ref()
                                .unwrap()
                                .parse()
                                .unwrap();
                            let (action, _) = settings.bindings.get(key.id()).unwrap();
                            drop(settings);
                            desktop::dock::perform(&app, action).unwrap();
                        }
                        "restore" => {
                            app.autolaunch().is_enabled().unwrap();
                            desktop::tray::restore(&app).unwrap();
                        }
                        "minimize" => app
                            .get_webview_window(crate::windows::MAIN)
                            .unwrap()
                            .minimize()
                            .unwrap(),
                        "close-main" | "close-settings" => app
                            .get_webview_window(command.strip_prefix("close-").unwrap())
                            .unwrap()
                            .destroy()
                            .unwrap(),
                        "snapshot" => {}
                        id => menus::handle(&app, MenuEvent { id: id.into() }),
                    }
                    snapshot(&app);
                })
                .unwrap();
        }
    });
}
