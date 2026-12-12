use super::{CredentialError, CredentialKind};
use crate::host::{DropTarget, SourceChoice, Target, WindowIdentity};
use crate::{library::notes::NoteId, windows::Builder};
use std::{collections::BTreeMap, path::Path};
use std::{
    fs::{File, OpenOptions},
    io,
};
use tauri::LogicalPosition;
use tauri::WebviewWindow;

pub(crate) trait HostBackend {
    fn supported() -> bool;
    fn watch(callback: extern "C" fn(u64, bool));
    fn focused(attach: bool) -> Target;
    fn permission(prompt: bool) -> bool;
    fn request_accessibility() -> Result<bool, String>;
    fn resigned() -> bool;
    fn raise(host: u64) -> Option<Target>;
    fn editor_target_after_denied_raise(_host: u64) -> Option<Target> {
        None
    }
    fn covering_app(_previous: u64, _destination: u64) -> Option<String> {
        None
    }
    fn set_cover_hidden(_previous: u64, _destination: u64, _hidden: bool) -> bool {
        false
    }
    fn activate(pid: i32);
    fn unwatch(host: u64);
    fn watch_drag(_started: bool) {}
    fn recent_choice(choice: u64, target: Target, excluded: Option<u64>) -> Option<SourceChoice> {
        if target.id != 0 && excluded == Some(target.id) {
            return None;
        }
        let title = target.source();
        let app = title.split(" · ").next()?.to_owned();
        (!app.is_empty()).then_some(SourceChoice { choice, app, title })
    }
    fn focused_choice() -> Result<Option<u64>, String>;
    fn source_at_drop() -> Result<DropTarget, String>;
    async fn sources(owner: &str) -> Result<Option<Vec<SourceChoice>>, String>;
    fn clear_sources(owner: &str);
    fn register_source(choice: u64) -> Result<Target, String>;
    fn show_passive(window: &WebviewWindow) -> tauri::Result<()>;
    // Only restore when the host supplies an unambiguous window or document identity.
    fn identity(_host: u64) -> Option<WindowIdentity> {
        None
    }
    fn capture_identity(_host: u64, _done: fn(u64, WindowIdentity)) {}
    fn recover(
        _pending: &BTreeMap<u64, WindowIdentity>,
        _restored: fn(u64, u64, WindowIdentity) -> bool,
    ) {
    }
}

pub(crate) trait FileManager {
    type TrashRecord;
    fn reveal(path: &Path) -> Result<(), String>;
    fn move_to(from: &Path, to: &Path) -> Result<(), String>;
    fn copy(from: &Path, to: &Path) -> Result<(), String>;
    fn trash(from: &Path) -> Result<Self::TrashRecord, String>;
    fn restore(record: Self::TrashRecord, destination: &Path) -> Result<(), String>;
}

pub(crate) trait CredentialStore {
    fn has_key(service: &str, kind: CredentialKind, url: &str) -> Result<bool, CredentialError> {
        Self::read_key(service, kind, url).map(|v| v.is_some())
    }
    fn read_key(
        service: &str,
        kind: CredentialKind,
        url: &str,
    ) -> Result<Option<String>, CredentialError>;
    fn prompt_and_save(
        service: &str,
        kind: CredentialKind,
        url: &str,
    ) -> Result<(), CredentialError>;
    fn remove_key(service: &str, kind: CredentialKind, url: &str) -> Result<(), CredentialError>;
}

pub(crate) trait WindowPlatform {
    fn note_spaces(window: &WebviewWindow, follows_spaces: bool) -> tauri::Result<()>;
    fn activating_note() -> bool;
    fn tile(
        caller: &WebviewWindow,
        left: &WebviewWindow,
        right: &WebviewWindow,
    ) -> tauri::Result<()>;
    fn center_over(window: &WebviewWindow, owner: &WebviewWindow) -> tauri::Result<()>;
    fn configure_window<'a>(builder: Builder<'a>, label: &str) -> Builder<'a>;
    fn configure(window: &WebviewWindow, id: NoteId) -> tauri::Result<()>;
    fn destroy_note(window: &WebviewWindow) -> tauri::Result<()>;
    fn place(
        window: &WebviewWindow,
        origin: LogicalPosition<f64>,
        width: f64,
        height: f64,
        target: Option<Target>,
        focus: bool,
    ) -> tauri::Result<()>;
    fn close_active(app: &tauri::AppHandle, multiple: bool) -> Result<(), String>;
}

pub(crate) trait ShortcutBackend {
    fn record(window: Option<&tauri::WebviewWindow>) -> Result<(), String>;
    fn watch_shortcuts(callback: extern "C" fn(u32, bool)) -> Result<(), String>;
    fn register(key: global_hotkey::hotkey::HotKey) -> Result<(), String>;
    fn unregister(
        keys: impl IntoIterator<Item = global_hotkey::hotkey::HotKey>,
    ) -> Result<(), String>;
}

pub(crate) trait DesktopIntegration {
    fn app_builder() -> tauri::Builder<tauri::Wry>;
    fn startup_files() -> Vec<std::path::PathBuf>;
    fn system_font_size() -> f64;
    fn prepare_caption(window: &WebviewWindow) -> tauri::Result<()>;
    fn clipboard_files() -> Result<Vec<std::path::PathBuf>, String>;
    async fn choose() -> Result<Option<String>, String>;
    async fn choose_css() -> Result<Option<String>, String>;
    async fn choose_markdown() -> Result<Option<String>, String>;
    fn show_error(message: &str);
    fn pointer() -> LogicalPosition<f64>;
    fn screen_at(at: LogicalPosition<f64>) -> crate::host::Rect;
    fn visible_screen() -> crate::host::Rect;
    fn window_origin(window: &WebviewWindow) -> tauri::Result<LogicalPosition<f64>>;
}

/// Operations whose atomicity, file identity and metadata rules depend on the OS.
pub(crate) trait StorageBackend {
    const TEMP_ROOTS: &'static [&'static str];
    fn open_options(mode: u32) -> OpenOptions;
    fn reserved_name(name: &str) -> bool;
    fn invalid_name_char(ch: char) -> bool;
    fn file_revision(path: &Path) -> Option<(u64, impl std::hash::Hash)>;
    fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()>;
    fn swap(from: &Path, to: &Path) -> io::Result<()>;
    fn copy_metadata(original: &File, staged: &File) -> io::Result<()>;
}
