# Jotiva Architecture

[Developer Guide](developer-guide.md) · [Verification & Releasing](verification.md) · [简体中文](../architecture.md)

This document summarizes Jotiva's platform boundaries, window and editor lifecycle, conflict-safe saving, local data layout, and Jev filing protocol.

---

## 1. Platform Boundaries

Jotiva decouples **document identity (document ID)** from **OS window handles**. Even after a host window closes, the note keeps its identity and content so it can be reattached to another window or opened in the main workspace and standalone document windows.

Business logic interacts with the OS through `HostBackend` and `FileManager` traits in `src-tauri/src/platform/contract.rs`, backed by per-OS modules under `src-tauri/src/platform/{macos,windows,linux}/` and shared Tauri helpers in `platform/tauri_std/`:

| Capability | macOS | Windows | Linux |
| --- | --- | --- | --- |
| **Main, settings, document windows** | AppKit titlebar with native traffic lights | Custom titlebar, WebView2 | Custom titlebar, WebKitGTK |
| **Floating notes & host tracking** | `NSPanel`, Spaces, Accessibility (can restore attachments across restarts when the host window can be identified unambiguously) | Win32 window enumeration, foreground & close hooks (per-session) | X11/EWMH tracking; standalone notes on native Wayland |
| **Reveal in file manager** | Finder selection | Windows Shell reveal/select | Tauri opener via desktop file service |
| **Atomic file swap** | Darwin exchange | `ReplaceFileW` | Linux `renameat2` |
| **Credential storage** | macOS Keychain | Windows Credential Manager | Secret Service (`secret-tool` & `zenity`) |

---

## 2. Windows & Editor Lifecycle

- **Single entry, label-based routing**: `src/main.ts` mounts the workspace (`main`), settings (`settings`), shared quick panel (`quick`), individual note panels (`quick-<id>`), separate document editors (`document-<id>`), and attachment pickers (`attach-<id>-<owner>`) by their Tauri labels. Floating search and the dock drawer reuse the quick panel WebView. The workspace opens search below its title-bar field. Both search surfaces share the All, Notes, and Workspace filters. Open and attached status comes from the note windows.
- **One active workspace editor**: The main window keeps only the active tab's editor and worker live. Switching tabs flushes pending edits and saves undo history, selection, scroll position, and mode (`live-preview` or `source`). Standalone document windows each run their own session.
- **Epoch handshake & reclamation**: `desktop/quick_flow.rs` tags quick-note view switches with a monotonically increasing `epoch` and drops stale acknowledgments. Folding a note keeps its window, title bar, width, and screen anchor, and hides the editor and status bar. The folded note retains its editor, worker, and undo history until the note changes or the window closes. Idle hidden windows can release their WebView while staying reachable via a registered global shortcut or the menu bar / system tray.

---

## 3. Incremental Parsing, Saving & Sync

1. **Immediate input, worker parsing**: Keystrokes appear immediately in the editor while the Rust/Wasm engine in `editor.worker.ts` parses incrementally and prioritizes the viewport. Auto-save waits for worker confirmation before writing.
2. **Atomic disk replacement**: Rust looks up the document record by ID, verifies the expected revision and on-disk contents, writes a temporary file in the same directory, and performs an atomic swap—preserving the original `CRLF` or `LF` line endings.
3. **Cross-window sync & conflict recovery**: When the same document is open in multiple windows, Jotiva tries to merge non-overlapping edits (`document-sync.ts`). Overlapping edits or external disk changes prompt **Keep a copy and reload**, saving local unsaved edits into **Archive → Unfiled** before reloading.

---

## 4. Local Data Layout

Application state lives under Tauri's `app_data_dir()` (`~/Library/Application Support/io.github.lin037.jot.desktop/` on macOS, `%APPDATA%\io.github.lin037.jot.desktop` on Windows, `$XDG_DATA_HOME/io.github.lin037.jot.desktop` on Linux, using `~/.local/share` if `XDG_DATA_HOME` is unset).

| Path | Contents |
| --- | --- |
| `notes/inbox/*.md` | Plain Markdown files shown under Unfiled (created empty when you start a window note). |
| `notes/recent-files-v1.json` | Up to 256 unassociated external files with path, ID, revision, update time and content fingerprint. After a restart, reopening an evicted file registers it again. |
| `notes/<id>.json` | Revision, title, path, source, and a content fingerprint. Normal documents load their text from disk. A record can carry recovery text when first publication is pending or the original file is unavailable. |
| `notes/window-bindings.json`, `notes/sources.json` | Window attachments and registered sources (`notes/closing-sources/` tracks pending unbinds across restarts). |
| `note-layouts.json` | Per-source note positions, folded state, and original screen bounds for restoring on the current display. |
| `workspace.json`, `folders.json` | Registered workspace roots (read lazily per expanded level) and archive folder metadata/Jev flags. |
| `appearance.json`, `settings.json` | Selected theme, typography, global CSS tweaks, and shortcut overrides. |
| `themes/` | Imported CSS theme files. |
| `filing.json` | Jev filing toggle, protocol, service URL, and model name (API keys stay in the OS credential store). |

For large libraries, Jotiva caches record pages under `app_cache_dir()/note-records-v1/`. Jotiva can rebuild it from the records and documents on disk. It checks registered files when loading the library and using search. Records remain available for synchronization when the original files become readable again.

On startup, numbered records take precedence over the external file index. After atomic writes of the next ID and index, cleanup removes only byte-identical, recognized metadata without text. Managed documents, window associations, recovery text and unknown records are retained. Individual updates compact on the next launch. Moves and trash operations first materialize affected records for rollback.

The desktop host connects `surface.table.widthStorage` to IndexedDB. It loads preferences by document ID, matches section and header fingerprints and column count, and retains the 1,024 most recently adjusted tables. See the [developer guide](developer-guide.md#develop-against-a-local-editor-build) for local editor development. Release builds use the pinned npm package `@jot-md/editor 0.6.0`.

Documents without a pipe skip the width lookup and can still save widths for tables added later. During export the static renderer resolves the same keys against the snapshot, reads manual proportions without writing and scales them to the paper. Ambiguous headers and column-count mismatches use automatic layout.

---

## 5. Jev Filing Protocol

```mermaid
sequenceDiagram
    actor U as User
    participant E as Editor
    participant R as Rust Backend
    participant J as Jev Service
    U->>E: Click "File with Jev"
    E->>R: Save note, send document ID & revision
    R->>R: Verify toggle, note body & eligible folders
    R->>J: Send excerpt + folder choices
    J-->>R: Return a folder choice or "other"
    alt Folder match
        R-->>E: Present suggestion
        U->>E: Confirm move
        E->>R: Apply move
        R->>R: Verify target & move Markdown file (preserving ID)
    else No match
        R-->>E: Show that the document stays in its current folder
    end
```

- OpenAI Chat sends a system prompt and a JSON Schema, then uses `choice` to match a candidate folder ID. Sampling defaults to temperature 0 and top_p 1. If the service explicitly rejects a sampling parameter, only that parameter is omitted. Structured output can fall back to strict tool calling or JSON mode. All results use the same validation. Jev SystemOne sends a `choice` question at `questions.destination` and reads `answers.destination.choice`. Both protocols receive folder names, descriptions, and filing preferences, and use `other` for no match. System credentials are scoped to the protocol.
- Remote endpoints require HTTPS (HTTP is restricted to `127.0.0.1` and `[::1]`), redirects are disabled, each request times out after 25s, and timeouts, connection failures, or HTTP 502/503/504 retry once after 750ms. See [settings/filing.rs](../../src-tauri/src/settings/filing.rs).
