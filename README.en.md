<p align="center">
  <img src="src/assets/jot.svg" alt="Jotiva" width="76" height="76">
</p>
<h1 align="center">Jotiva</h1>
<p align="center"><strong>Jot a note beside your work window, then keep writing in a local Markdown file.</strong></p>
<p align="center">A free, open-source desktop Markdown note-taking and writing app for macOS, Windows, and Linux.</p>
<p align="center">
  <a href="https://lin037.github.io/jotiva/en/"><strong>Website</strong></a> ·
  <a href="https://github.com/lin037/jotiva/releases/latest"><strong>Download</strong></a> ·
  <a href="docs/en/HelloJotiva.md">Sample Note</a> ·
  <a href="docs/en/user-guide.md">User Guide</a> ·
  <a href="docs/en/shortcuts.md">Shortcuts</a> ·
  <a href="docs/en/themes.md">Themes</a> ·
  <a href="README.md">简体中文</a>
</p>
<p align="center">
  <a href="docs/en/user-guide.md#installation"><img src="https://img.shields.io/badge/macOS-14%2B-343940?logo=apple&amp;logoColor=white" alt="macOS 14+"></a>
  <a href="docs/en/user-guide.md#installation"><img src="https://img.shields.io/badge/Windows-x64-2B579A" alt="Windows x64"></a>
  <a href="docs/en/user-guide.md#installation"><img src="https://img.shields.io/badge/Linux-x86__64-83561B?logo=linux&amp;logoColor=white" alt="Linux x86_64"></a>
  <a href="https://github.com/lin037/jotiva/actions/workflows/ci.yml"><img src="https://github.com/lin037/jotiva/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://v2.tauri.app/"><img src="https://img.shields.io/badge/Tauri-2-14788A?logo=tauri&amp;logoColor=white" alt="Tauri 2"></a>
  <a href="https://rust-lang.org/"><img src="https://img.shields.io/badge/Rust-B5411A?logo=rust&amp;logoColor=white" alt="Rust"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-426c5a" alt="MIT License"></a>
</p>

<p align="center">
  <a href="docs/assets/screenshots/macos-themes.webp"><img src="docs/assets/screenshots/macos-themes.webp" alt="HelloJotiva.md on macOS. Blueprint Light shows the table, Ink and Steel Dark shows code, and Default Light shows a flowchart. A Material Dark note holds the checklist." width="960"></a>
</p>

## Editor performance

| First text visible | First edit visible | First save complete |
| :---: | :---: | :---: |
| **17.9 ms** | **50.1 ms** | **138.6 ms** |

All three times start when the editor begins opening a **1 MiB Markdown document**. They exclude desktop app startup. The last column measures when the browser finishes writing the edited file.

Apple M3 · Chrome 158 · Median of 5 runs after one warm-up · [Raw data, Dec 12, 2026](website/data/first-edit-2026-12-12.json) · [Method](https://github.com/lin037/jot-md-engine/tree/main/benchmarks)

## Platform Support & Getting Started

| Platform | Requirements & Window Attachment |
| --- | --- |
| **macOS** | macOS 14+ (Universal for Apple silicon & Intel). Grant Accessibility permission under **Settings → Window attachments** to attach notes to other windows. |
| **Windows** | Windows x64 (requires Microsoft Edge WebView2). Pick a target window from the list or drag a document onto it. |
| **Linux** | Linux x86_64. Window attachment works on EWMH-compatible X11 sessions; native Wayland supports standalone notes and main windows. |

1. Download the installer for your platform from the [latest stable release](https://github.com/lin037/jotiva/releases/latest). See the [installation guide](docs/en/user-guide.md#installation) for setup.
2. Download the [sample files for the latest release](https://github.com/lin037/jotiva/releases/latest/download/HelloJotiva.zip) and open `docs/en/HelloJotiva.md` in Jotiva. The screenshots show the [current sample](docs/en/HelloJotiva.md) and its [checklist](docs/en/assets/hello-jotiva/Tomorrow.md).

The features below describe the current source. See the release notes for what is available in each installer.

## Product film (1:14)

[![Watch Jotiva · Write at the speed of thought](docs/assets/films/jotiva-en.png)](https://lin037.github.io/jotiva/en/watch/)

[Watch in landscape · 16:9](https://lin037.github.io/jotiva/en/watch/) · [Watch in portrait · 9:16](https://lin037.github.io/jotiva/en/watch/portrait/) · [Credits](docs/assets/films/CREDITS.md)

## Features

### 1. Window-Attached Quick Notes

Press `Option+Shift+Space` on macOS or `Alt+Shift+Space` on Windows or X11 to attach a note to the current window. Use `Ctrl+Shift+Space` for a standalone note. On Wayland, use the tray menu.

- **Start in the background.** Enable [Start at login](docs/en/user-guide.md#startup-and-tray) and set a global shortcut to open the workspace. The shortcut is unassigned by default.
- **Window-specific notes.** Unpinned notes hide when you switch away and reappear when you return. They stay in the same place on screen when you move the window. You can attach several notes to one window. Press `Esc` to collapse a note or pin it to keep it above other windows.
- **Jump from a note back to its window**: Press `Cmd+K` / `Ctrl+K` to search and filter by **All**, **Notes**, or **Workspace**. Selecting an attached note brings you straight back to its host window. If the window has closed, find its notes under **Window notes → Closed apps**.
- **Reuse a note.** Choose **Edit in main window** to keep writing in the same file. To insert a note into another document, open **Reference notes** with `Cmd+Shift+Y` / `Ctrl+Shift+Y`, choose a note and press Enter.

### 2. AI Filing and Local Files

Jotiva edits standard `.md`, `.markdown`, and UTF-8 `.txt` files directly on disk, separating **Workspace** (active project folders) from **Archive** (incoming quick notes and filed references):

- **Write first, file later**. New quick notes land in **Archive → Unfiled**. Enable optional **AI Filing**, describe the folders it can suggest, and confirm a suggestion before moving the file. Download Jotiva Cascade to use it offline, or configure an online service.
- **Local files.** Drop a folder into the workspace to edit its files in place. Removing the folder only removes its sidebar entry. UTF-8 TXT files open as plain text. Choose [default apps for Markdown and TXT](docs/en/user-guide.md#default-applications-and-txt) separately.
- **Multi-window editing and conflict recovery**. Jotiva can merge edits to different parts of a file. If changes conflict, choose **Keep a copy and reload**.

### 3. Keyboard Shortcuts

- **Return to the host window after writing**. In an attached note, press `Cmd+Shift+R` (macOS) or `Ctrl+Shift+R` (Windows / Linux) to hand keyboard focus right back to the host window.
- **Move between the editor and sidebar**. Press `F6` to cycle through regions, or use `1`, `2`, or `3` with `Option` on macOS or `Alt` on Windows / Linux to focus the editor, Workspace, or Archive.
- **Integrated terminal at the active document's path**: Press `` Ctrl+Shift+` `` to open a terminal in the current file's folder for blog previews or Git commands. Sessions stay alive across tab switches, and scripts can use `JOTIVA_INBOX_DIR` to drop generated `.md` files straight into **Unfiled**.
- **Command palette & customizable bindings**: Open the command palette with `Cmd+Shift+P` / `Ctrl+Shift+P` and rebind common shortcuts under **Settings → Shortcuts**.

### 4. Markdown Live Preview

Quick notes, workspace tabs, and standalone document windows share the same editor core: CodeMirror handles typing, IME input, and undo history, while Jotiva's Rust/Wasm engine parses Markdown incrementally in a background worker.

- **Distraction-free Live Preview**: Markdown syntax reveals only inside the active block around your cursor and hides when you move away. Click directly into table cells to edit or tick checkboxes to update the file. Toggle full Markdown source anytime with `Cmd+/` or `Ctrl+/`.
- **Math, diagrams and outlines.** Write inline and block LaTeX math, wrap long lines of code and fold sections from their headings. Mermaid flowcharts, sequence diagrams and Gantt charts follow the light or dark theme. Flowcharts can wrap to fit the editor width. Jump between sections with the outline.
- **Preview tabs.** A single click opens a file in a reusable preview tab. Double-click or start editing to keep it open. Choose **Open in new window** to compare documents side by side.
- **Long documents**. The editor updates the visible area first and keeps the scroll position, selection, and undo history when switching tabs. Enable typewriter mode to keep the caret near the middle while typing.
- **Table widths.** Drag a header divider or focus it and use the arrow keys. Jotiva stores [column widths](docs/en/user-guide.md#table-widths) locally.
- **Document export.** Preview page breaks before exporting [PDFs or paginated PNGs](docs/en/user-guide.md#export-pdf-and-images). Long PNGs have separate width and scale controls. Install the official Pandoc build to export [Word documents and LaTeX projects](docs/en/user-guide.md#export-word-and-latex).

### 5. Per-Folder Image Management

Different folders need different asset layouts. Configure image behavior globally or per folder, and subfolders automatically inherit the nearest parent folder's rule:

- **Beside the document (default)**: Save pasted screenshots into a relative subfolder beside the note (e.g., `_assets` or a per-document subfolder) so notes and images stay portable together.
- **Shared directory**: Store all images for a blog or project in a central folder (such as `../assets`) using relative paths.
- **HTTP upload**: Automatically upload pasted images to your image host or gateway and insert the returned URL.
- **Automatic size optimization**: Automatically numbers duplicate filenames and optionally compresses static PNG/JPEG images without resizing (keeping the result only when smaller, leaving animations untouched).

---

## Themes and Typography

Switching themes preserves your typography settings. Use an installed font or [import a TTF or OTF file](docs/en/user-guide.md#choose-and-import-writing-fonts) for use within Jotiva.

- **Single-file CSS themes**: Switch between **Default**, **Ink and Steel**, **Material**, and **Blueprint** (light and dark modes), or import any `.css` theme file with live updates across open windows and terminals.
- **Typography and layout.** Set the base font size, writing font, H1–H6 scales, ruled paper and accent color. Global CSS tweaks also carry over when you change themes.

---

## Contributing & License

Start here to build from source or contribute.

- [Developer Guide](docs/en/developer-guide.md) · [Architecture](docs/en/architecture.md) · [Source architecture map](ARCHITECTURE.md) · [Verification & Releasing](docs/en/verification.md) · [Contributing](docs/en/contributing.md)
- If Jotiva helps your workflow, consider giving it a **Star** or sharing ideas in [GitHub Discussions](https://github.com/lin037/jotiva/discussions). Report problems under [Issues](https://github.com/lin037/jotiva/issues/new/choose).

Jotiva is open-source software licensed under the [MIT License](LICENSE).
