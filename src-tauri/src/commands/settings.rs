use crate::library::LibraryAccess;
use crate::platform::{DesktopIntegration, HostBackend, Native, ShortcutBackend};
use crate::{desktop, events, i18n, menus, settings, windows};
use std::sync::Mutex;

use crate::settings::{
    Preferences, Settings,
    appearance::{
        Appearance, AppearanceView, Preferences as AppearancePreferences, Stylesheet, ThemeMode,
        WorkspaceLayout,
    },
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use tauri_plugin_autostart::ManagerExt;

#[tauri::command]
pub(crate) async fn file_associations(
    window: WebviewWindow,
    change: Option<String>,
) -> Result<Vec<crate::platform::associations::Association>, String> {
    if window.label() != windows::SETTINGS {
        return Err(i18n::t("请在设置窗口管理文件关联").into());
    }
    crate::platform::file_associations(change).await
}

#[tauri::command]
pub(crate) async fn login_start(
    window: WebviewWindow,
    enabled: Option<bool>,
) -> Result<bool, String> {
    if window.label() != windows::SETTINGS {
        return Err(i18n::t("请在设置窗口管理启动与托盘").into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let login = window.autolaunch();
        if let Some(value) = enabled {
            if value {
                login.enable()
            } else {
                login.disable()
            }
            .map_err(|e| e.to_string())?;
        }
        login.is_enabled().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn system_tray(
    window: WebviewWindow,
    restore: bool,
) -> Result<desktop::tray::Status, String> {
    if window.label() != windows::SETTINGS {
        return Err(i18n::t("请在设置窗口管理启动与托盘").into());
    }
    let app = window.app_handle().clone();
    if restore {
        windows::on_main_thread(move || {
            desktop::tray::restore(&app).map_err(|e| e.to_string())?;
            Ok(desktop::tray::status(&app))
        })
        .await
    } else {
        Ok(desktop::tray::status(&app))
    }
}

#[tauri::command]
pub(crate) fn read_appearance(app: AppHandle) -> AppearanceView {
    app.library(|data| data.appearance.view())
}

#[tauri::command]
pub(crate) fn save_workspace(window: WebviewWindow, layout: WorkspaceLayout) -> Result<(), String> {
    if window.label() != windows::MAIN {
        return Err("只有主窗口可以保存分栏宽度".into());
    }
    window.library(|data| data.appearance.save_workspace(layout))
}

#[tauri::command]
pub(crate) fn save_appearance(
    app: AppHandle,
    preferences: AppearancePreferences,
) -> Result<(), String> {
    let (view, resized, mode_changed) = app.library(|data| {
        let appearance = &mut data.appearance;
        let previous = appearance.scale();
        let mode_changed = appearance.mode() != preferences.mode;
        let view = appearance.save(preferences)?;
        Ok::<_, String>((view, previous != appearance.scale(), mode_changed))
    })?;
    if mode_changed {
        app.set_theme(view.mode().native());
    }
    if view.language() != i18n::language() {
        i18n::set_language(view.language());
        let keys = app
            .state::<Mutex<Settings>>()
            .lock()
            .unwrap()
            .preferences
            .clone();
        menus::apply_keys(&app, &keys).map_err(|e| e.to_string())?;
        desktop::tray::translate(&app).map_err(|e| e.to_string())?;
        for (label, window) in app.webview_windows() {
            let title = if label == windows::SETTINGS {
                "Jotiva 设置"
            } else if windows::is_quick(&label) {
                "Jotiva 便签"
            } else {
                continue;
            };
            window
                .set_title(i18n::t(title))
                .map_err(|e| e.to_string())?;
        }
    }
    publish_appearance(&app, view)?;
    if resized {
        desktop::dock::appearance_changed(&app)?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn palette_theme(app: AppHandle, dark: bool) -> Result<(), String> {
    set_theme_mode(
        &app,
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
    )
}

pub(crate) fn set_theme_mode(app: &AppHandle, mode: ThemeMode) -> Result<(), String> {
    let view = app.library(|data| data.appearance.set_mode(mode))?;
    app.set_theme(mode.native());
    publish_appearance(app, view)
}

#[tauri::command]
pub(crate) fn set_stylesheet(app: AppHandle, stylesheet: Option<Stylesheet>) -> Result<(), String> {
    let view = app.library(|data| data.appearance.set_stylesheet(stylesheet))?;
    publish_appearance(&app, view)
}

#[tauri::command]
pub(crate) async fn choose_theme_css() -> Result<Option<Stylesheet>, String> {
    let Some(path) = crate::platform::Native::choose_css().await? else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        Appearance::read_theme_source(std::path::Path::new(&path)).map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) fn install_theme(
    app: AppHandle,
    stylesheet: Stylesheet,
    title: Option<String>,
    replace: Option<String>,
) -> Result<Option<String>, String> {
    let (conflict, view) = app.library(|data| {
        data.appearance
            .install_theme(stylesheet, title.as_deref(), replace.as_deref())
    })?;
    if let Some(view) = view {
        publish_appearance(&app, view)?;
    }
    Ok(conflict)
}

#[tauri::command]
pub(crate) fn delete_theme(window: WebviewWindow, file: String) -> Result<(), String> {
    if window.label() != windows::SETTINGS {
        return Err("找不到已安装的主题".into());
    }
    let view = window.library(|data| data.appearance.delete_theme(&file))?;
    if let Some(view) = view {
        publish_appearance(window.app_handle(), view)?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn rename_theme(app: AppHandle, file: String, title: String) -> Result<(), String> {
    let view = app.library(|data| data.appearance.rename_theme(&file, &title))?;
    if let Some(view) = view {
        publish_appearance(&app, view)?;
    }
    Ok(())
}

fn publish_appearance(app: &AppHandle, view: AppearanceView) -> Result<(), String> {
    menus::sync_theme(app, view.mode(), view.has_stylesheet())
        .map_err(|error| error.to_string())?;
    app.emit(events::APPEARANCE_CHANGED, view)
        .map_err(|error| error.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsView {
    preferences: Preferences,
    defaults: Preferences,
    trusted: bool,
    shortcut_error: Option<String>,
    windows: desktop::WindowCounts,
}

#[tauri::command]
pub(crate) fn read_settings(app: AppHandle) -> SettingsView {
    let state = app.state::<Mutex<Settings>>();
    let settings = state.lock().unwrap();
    let preferences = settings.preferences.clone();
    let shortcut_error = settings.shortcut_error.clone();
    drop(settings);
    SettingsView {
        preferences,
        defaults: Preferences::default(),
        trusted: Native::permission(false),
        shortcut_error,
        windows: desktop::counts(&app),
    }
}

#[tauri::command]
pub(crate) async fn save_settings(
    window: WebviewWindow,
    preferences: Preferences,
) -> Result<(), String> {
    if window.label() != windows::SETTINGS {
        return Err("请在设置窗口保存快捷键".into());
    }
    windows::on_main_thread(move || {
        let app = window.app_handle();
        let state = app.state::<Mutex<Settings>>();
        let mut updated = state.lock().unwrap().clone();
        let previous = updated.preferences.clone();
        let notes_changed = previous.notes != preferences.notes;
        let hide_dock_when_closed = preferences.hide_dock_when_closed;
        if (notes_changed || previous.hide_dock_when_closed != hide_dock_when_closed)
            && (Preferences {
                notes: preferences.notes,
                hide_dock_when_closed,
                ..previous.clone()
            }) == preferences
        {
            updated.update_windows(preferences.notes, hide_dock_when_closed)?;
            state.lock().unwrap().preferences = updated.preferences;
            if notes_changed {
                desktop::dock::refresh_dock(app)?;
            }
            return Ok(());
        }
        settings::shortcuts::validate_local(&preferences)?;
        let dock = preferences.dock.clone();
        let local = preferences.local.clone();
        let changed = previous.local != local;
        let menu_result = if changed {
            menus::apply_keys(app, &preferences)
        } else {
            Ok(())
        };
        let result = menu_result
            .map_err(|error| error.to_string())
            .and_then(|_| updated.update(preferences));
        if let Err(error) = result {
            if changed {
                menus::apply_keys(app, &previous)
                    .map_err(|restore| format!("{error}。恢复菜单键位失败：{restore}"))?;
            }
            return Err(error);
        }
        {
            let mut settings = state.lock().unwrap();
            updated.capture = std::mem::take(&mut settings.capture);
            updated.capture.retain_registered(&updated.bindings);
            *settings = updated;
        }
        if previous.dock != dock {
            app.emit(crate::events::DOCK_SHORTCUT_CHANGED, dock)
                .map_err(|e| e.to_string())?;
        }
        app.emit(crate::events::SHORTCUTS_CHANGED, local)
            .map_err(|error| error.to_string())
    })
    .await
}

#[tauri::command]
pub(crate) async fn record_shortcut(
    window: WebviewWindow,
    session: Option<u32>,
) -> Result<bool, String> {
    if window.label() != windows::SETTINGS {
        return Err("在设置窗口录入快捷键".into());
    }
    windows::on_main_thread(move || {
        let session = session.filter(|_| window.is_focused().unwrap_or(false));
        Native::record(session.map(|_| &window))?;
        window
            .state::<Mutex<Settings>>()
            .lock()
            .unwrap()
            .capture
            .session = session;
        Ok(session.is_some())
    })
    .await
}

#[tauri::command]
pub(crate) fn accessibility_trusted() -> bool {
    Native::permission(false)
}

#[tauri::command]
pub(crate) fn running_app_path() -> Result<std::path::PathBuf, String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(executable
        .ancestors()
        .find(|p| p.extension().is_some_and(|ext| ext == "app"))
        .unwrap_or(&executable)
        .to_path_buf())
}

#[tauri::command]
pub(crate) fn request_accessibility(window: WebviewWindow) -> Result<bool, String> {
    desktop::hold_for_accessibility(&window, true);
    let result = Native::request_accessibility();
    if !matches!(result, Ok(false)) {
        desktop::hold_for_accessibility(&window, false);
    }
    result
}

#[tauri::command]
pub(crate) fn finish_accessibility_request(window: WebviewWindow) {
    desktop::hold_for_accessibility(&window, false);
}
