//! Compile-time selection of the desktop adapter. All three targets implement the same contracts.
pub(crate) mod associations;
mod contract;
mod credentials;
pub(crate) use contract::{
    CredentialStore, DesktopIntegration, FileManager, HostBackend, ShortcutBackend, StorageBackend,
    WindowPlatform,
};
pub(crate) use credentials::{CredentialError, CredentialKind, FILING_KEY_ACCOUNT, KeyAction};

#[cfg_attr(target_os = "macos", path = "macos/mod.rs")]
#[cfg_attr(windows, path = "windows/mod.rs")]
#[cfg_attr(target_os = "linux", path = "linux/mod.rs")]
mod native;
#[cfg(target_os = "macos")]
pub(crate) use native::dialogs::{choose_docx, choose_export};
#[cfg(windows)]
pub(crate) use native::system_window_menu;
pub(crate) use native::{Native, associations::file_associations};
#[cfg(target_os = "macos")]
pub(crate) use native::{file_drop, menu};

#[cfg(not(target_os = "macos"))]
mod tauri_std;
#[cfg(not(target_os = "macos"))]
pub(crate) use tauri_std::dialogs::{choose_docx, choose_export};
#[cfg(not(target_os = "macos"))]
pub(crate) use tauri_std::geometry;

#[cfg(unix)]
mod unix_storage;

pub const MACOS: bool = cfg!(target_os = "macos");
pub(crate) fn host_windows() -> bool {
    Native::supported()
}

#[cfg(test)]
pub mod test_links;
