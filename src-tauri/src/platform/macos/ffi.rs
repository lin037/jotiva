use crate::{
    host::{Point, Rect, Target},
    library::notes::NoteId,
};
use std::ffi::{CString, c_char, c_void};

pub(super) fn to_cstring(value: &str) -> Result<CString, String> {
    CString::new(value).map_err(|e| e.to_string())
}

unsafe extern "C" {
    pub(super) fn jot_host_watch(callback: extern "C" fn(u64, bool));
    pub(super) fn jot_host_focused(attach: bool) -> Target;
    pub(super) fn jot_host_permission(prompt: bool) -> bool;
    pub(super) fn jot_open_accessibility_settings() -> bool;
    pub(super) fn jot_host_resigned() -> bool;
    pub(super) fn jot_host_raise(id: u64) -> Target;
    pub(super) fn jot_covering_app(previous: u64, destination: u64) -> *mut c_char;
    pub(super) fn jot_set_cover_hidden(previous: u64, destination: u64, hidden: bool) -> bool;
    pub(super) fn jot_host_activate(pid: i32);
    pub(super) fn jot_host_unwatch(id: u64);
    pub(super) fn jot_show_passive(window: *mut c_void);
    pub(super) fn jot_visible_screen() -> Rect;
    pub(super) fn jot_screen_at(x: f64, y: f64) -> Rect;
    pub(super) fn jot_window_origin(window: *mut c_void) -> Point;
    pub(super) fn jot_begin_source_choices(owner: *const c_char) -> u64;
    pub(super) fn jot_source_choices(owner: *const c_char, generation: u64) -> *mut c_char;
    pub(super) fn jot_clear_source_choices(owner: *const c_char);
    pub(super) fn jot_register_source(choice: u64) -> Target;
    pub(super) fn jot_drag_started();
    pub(super) fn jot_drag_ended();
    pub(super) fn jot_recent_choice(pid: i32, excluded: u64) -> *mut c_char;
    pub(super) fn jot_focused_choice() -> i64;
    pub(super) fn jot_source_at_drop() -> i64;
    pub(super) fn jot_pointer_position() -> Point;
    pub(super) fn jot_window_identity(host: u64) -> *mut c_char;
    pub(super) fn jot_capture_window_identity(host: u64, done: extern "C" fn(u64, *const c_char));
    pub(super) fn jot_set_recovery(
        json: *const c_char,
        callback: extern "C" fn(u64, u64, *const c_char) -> bool,
    );
    pub(super) fn free(pointer: *mut c_void);
    pub(super) fn jot_record_shortcut(
        window: *mut std::ffi::c_void,
        callback: extern "C" fn(*const c_char),
    );
    pub(super) fn jot_hotkeys_start(callback: extern "C" fn(u32, bool)) -> i32;
    pub(super) fn jot_hotkey_register(id: u32, key: *const c_char, modifiers: u32) -> i32;
    pub(super) fn jot_hotkey_unregister(id: u32) -> i32;
    pub(super) fn jot_filing_credential(
        service: *const c_char,
        scope: *const c_char,
        endpoint: *const c_char,
        action: i32,
        labels: *const *const c_char,
    ) -> i32;
    pub(super) fn jot_read_endpoint_key(
        service: *const c_char,
        scope: *const c_char,
        endpoint: *const c_char,
        out: *mut *mut c_char,
    ) -> i32;
    pub(super) fn jot_tile_documents(
        caller: *mut std::ffi::c_void,
        left: *mut std::ffi::c_void,
        right: *mut std::ffi::c_void,
    );
    pub(super) fn jot_center_over(window: *mut std::ffi::c_void, owner: *mut std::ffi::c_void);
    pub(super) fn jot_activating_note() -> bool;
    pub(super) fn jot_note_spaces(window: *mut std::ffi::c_void, follows_spaces: bool);
    pub(super) fn jot_focus_note(window: *mut std::ffi::c_void, move_to_host_space: bool);
    pub(super) fn jot_place_note(
        window: *mut std::ffi::c_void,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        follows_spaces: bool,
    );
    pub(super) fn jot_configure_quick_titlebar(
        window: *mut std::ffi::c_void,
        id: NoteId,
        resized: extern "C" fn(NoteId, f64, f64, f64, f64),
    );
    pub(super) fn jot_close_key_window(tabbed_workspace: *mut std::ffi::c_void) -> bool;
    pub(super) fn jot_manage_path(
        action: i32,
        source: *const c_char,
        target: *const c_char,
        trashed: *mut *mut c_char,
    ) -> *mut c_char;
    pub(super) fn jot_reveal_path(path: *const c_char);
    pub(super) fn jot_system_font_size() -> f64;
    pub(super) fn jot_choose_markdown() -> *mut c_char;
    pub(super) fn jot_choose_docx() -> *mut c_char;
    pub(super) fn jot_choose_css() -> *mut c_char;
    pub(super) fn jot_file_error(message: *const c_char);
    pub(super) fn jot_choose_folder() -> *mut c_char;
    pub(super) fn jot_choose_export(
        directory: *const c_char,
        name: *const c_char,
        extension: *const c_char,
    ) -> *mut c_char;
    pub(super) fn jot_pasteboard_file_paths(dragging: bool) -> *mut std::ffi::c_char;
    pub(super) fn jot_popup_menu(
        window: *mut c_void,
        labels: *const *const c_char,
        count: usize,
        checked_index: isize,
        x: f64,
        y: f64,
    ) -> isize;
    pub(super) fn jot_copy_text(text: *const c_char) -> bool;
}
