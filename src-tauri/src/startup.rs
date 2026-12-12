use crate::ai::local_filing;
use crate::library::LibraryAccess;
use crate::platform::{DesktopIntegration, HostBackend, Native, ShortcutBackend};
use crate::{desktop, i18n, images, menus, platform, storage, terminal, updates, windows};
use std::sync::Mutex;

use crate::library::{folders::Folders, notes::Notes, workspace};
use crate::settings::{Settings, appearance::Appearance, filing::Filing, shortcuts::Action};
use tauri::{
    AppHandle, Manager, RunEvent, WindowEvent,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};

use crate::commands::workspace::open_settings;
pub(crate) struct TrayLabels(pub(crate) Vec<(MenuItem<tauri::Wry>, &'static str)>);

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::new(app)?;
    let mut labels = Vec::new();
    for (id, source) in [
        ("open-main", "打开 Jotiva"),
        ("new-quick", "新建全局便签"),
        ("search", "查找便签和文档"),
        ("standalone", "为当前应用新建贴靠便签"),
        ("dock", "靠边收起 / 展开"),
        ("open-settings", "设置…"),
        ("quit", "退出 Jotiva"),
    ] {
        let item = MenuItem::with_id(app, id, i18n::t(source), true, None::<&str>)?;
        menu.append(&item)?;
        labels.push((item, source));
    }
    app.manage(TrayLabels(labels));
    TrayIconBuilder::new()
        .icon(tauri::include_image!("icons/tray.png"))
        .icon_as_template(true)
        .tooltip("Jotiva")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open-main" => desktop::report(desktop::open_main(app, None)),
            "new-quick" => desktop::report(desktop::dock::perform(app, Action::Quick)),
            "search" => desktop::report(desktop::dock::perform(app, Action::Search)),
            "standalone" => desktop::report(desktop::dock::perform(app, Action::Standalone)),
            "dock" => desktop::report(desktop::dock::perform(app, Action::Dock)),
            "open-settings" => desktop::report(open_settings(app, None)),
            "quit" => desktop::report(desktop::request_quit(app)),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

pub(crate) fn run() {
    let mut startup_files = crate::platform::Native::startup_files();
    let builder = crate::platform::Native::app_builder()
        .register_asynchronous_uri_scheme_protocol("asset", images::serve)
        .plugin(tauri_plugin_updater::Builder::new().build())
        .menu(menus::build)
        .on_menu_event(menus::handle)
        .setup(|app| {
            let data = storage::library_path(&app.path().app_data_dir()?)?;
            app.manage(storage::lock_library(&data)?);
            let local_data = app
                .path()
                .app_local_data_dir()
                .unwrap_or_else(|_| data.clone());
            app.manage(local_filing::Models::new(local_data));
            let cache = app
                .path()
                .app_cache_dir()
                .ok()
                .map(|dir| dir.join("note-records-v1"));
            let (notes, pending) = Notes::load_cached(data.join("notes"), cache)?;
            app.manage(crate::library::Library::new(crate::library::LibraryData {
                notes,
                workspace: workspace::Workspace::load(data.join("workspace.json"))?,
                folders: Folders::load(data.join("folders.json"))?,
                images: images::Images::load(data.join("images.json"))?,
                filing: Filing::load(data.join("filing.json")),
                appearance: Appearance::load(data.join("appearance.json"))?,
                layouts: desktop::layouts::Layouts::load(data.join("note-layouts.json"))?,
            })?);
            let settings = Settings::load(data.join("settings.json"))?;
            let bindings = settings.bindings.clone();
            app.manage(Mutex::new(settings));
            app.manage(terminal::Terminal::default());
            app.manage(updates::Updates::default());
            app.manage(crate::exports::Exports::load(
                data.join("export-directory.json"),
            ));
            app.manage(workspace::DroppedTabs::default());
            app.manage(workspace::NativeDrops::default());
            app.manage(Mutex::new(desktop::Desktop::default()));
            crate::library::document_watch::start(app.handle());
            app.manage(Mutex::new(menus::Context::default()));
            let (language, mode, has_stylesheet) = app.library(|data| {
                let appearance = &data.appearance;
                (
                    appearance.language(),
                    appearance.mode(),
                    appearance.has_stylesheet(),
                )
            });
            i18n::set_language(language);
            app.set_theme(mode.native());
            menus::sync_theme(app.handle(), mode, has_stylesheet)?;
            let keys = app
                .state::<Mutex<Settings>>()
                .lock()
                .unwrap()
                .preferences
                .clone();
            if !keys.local.is_empty() || language == i18n::Language::English {
                menus::apply_keys(app.handle(), &keys)?;
            }
            desktop::start(app.handle())?;
            let error = bindings.install().err();
            app.state::<Mutex<Settings>>()
                .lock()
                .unwrap()
                .shortcut_error = error;
            tray(app.handle())?;
            windows::main(app.handle())?;
            if !pending.legacy.is_empty() || !pending.retired.is_empty() {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    // Keep fsync off the single library thread. Revalidate under its
                    // exclusive access before publishing each staged record.
                    for (id, bytes) in pending.retired {
                        if desktop::quitting(&handle) {
                            return;
                        }
                        if let Err(err) =
                            handle.library(|data| data.notes.remove_retired(id, &bytes))
                        {
                            eprintln!("已保留外部文档记录 {id}：{err}");
                        }
                    }
                    for job in pending.legacy {
                        if desktop::quitting(&handle) {
                            break;
                        }
                        let Some((path, bytes)) = handle.library(|data| job.prepare(&data.notes))
                        else {
                            continue;
                        };
                        if let Err(err) = storage::stage_atomic(&path, &bytes).and_then(|staged| {
                            handle.library(|data| job.publish(&data.notes, staged))
                        }) {
                            eprintln!("无法精简文档记录 {}：{err}", path.display());
                        }
                    }
                });
            }
            updates::start(app.handle());
            local_filing::start(app.handle());
            // Start one light shell during launch. Its normal idle timeout also
            // applies before the first capture and no editor Worker starts here.
            desktop::report(
                windows::quick(app.handle())
                    .map(|_| ())
                    .map_err(|error| error.to_string()),
            );
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event
                && window.label() != windows::SETTINGS
                && windows::picker_owner(window.label()).is_none()
                && !platform::MACOS
            {
                if window.label() == windows::MAIN {
                    window
                        .state::<workspace::NativeDrops>()
                        .received(paths.clone());
                } else {
                    workspace::open_drop(window.app_handle(), paths.clone());
                }
            }
            if window.label() == windows::SETTINGS
                && matches!(event, WindowEvent::Focused(false) | WindowEvent::Destroyed)
            {
                window
                    .state::<Mutex<Settings>>()
                    .lock()
                    .unwrap()
                    .capture
                    .session = None;
                let _ = crate::platform::Native::record(None);
            }
            if matches!(event, WindowEvent::Destroyed) {
                crate::exports::window_destroyed(window.app_handle(), window.label());
                if window.label() == windows::MAIN {
                    window.state::<terminal::Terminal>().shutdown();
                }
                desktop::window_destroyed(window.app_handle(), window.label());
                let _ = menus::window_destroyed(window.app_handle(), window.label());
                Native::clear_sources(window.label());
            }
            if matches!(event, WindowEvent::Focused(true))
                && !window
                    .label()
                    .starts_with(crate::exports::RENDERER_LABEL_PREFIX)
                && !windows::is_quick(window.label())
                && windows::picker_owner(window.label()).is_none()
                && window.is_focused().unwrap_or(false)
            {
                desktop::focus::own_window_focused(window.app_handle(), window.label());
            }
            if matches!(event, WindowEvent::Focused(true)) {
                let _ = menus::sync(window.app_handle(), Some(window.label()));
            }
        });
    crate::commands::register(builder)
        .build(tauri::generate_context!())
        .expect("initialize Jotiva")
        .run(move |app, event| match event {
            RunEvent::Exit => {
                crate::library::document_watch::stop(app);
                app.state::<terminal::Terminal>().shutdown();
            }
            RunEvent::Ready if !startup_files.is_empty() => {
                workspace::open_paths(app, std::mem::take(&mut startup_files));
            }
            RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            #[cfg(target_os = "macos")]
            RunEvent::Opened { urls } => {
                let paths = urls
                    .into_iter()
                    .filter_map(|url| url.to_file_path().ok())
                    .collect::<Vec<_>>();
                if app.try_state::<crate::library::Library>().is_none() {
                    // AppKit may deliver the launch document before Tauri runs setup.
                    startup_files.extend(paths);
                } else if !paths.is_empty() {
                    workspace::open_paths(app, paths);
                }
            }
            #[cfg(target_os = "macos")]
            RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } => {
                desktop::report(desktop::open_main(app, None));
            }
            _ => {}
        });
}
