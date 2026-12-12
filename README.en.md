<p align="center">
  <img src="src/assets/jot.svg" alt="Jotiva" width="76" height="76">
</p>
<h1 align="center">Jotiva</h1>
<p align="center"><strong>Jot a note beside your work window, then keep writing in a local Markdown file.</strong></p>
<p align="center">A free, open-source desktop Markdown note-taking and writing app for macOS, Windows, and Linux.</p>
<p align="center">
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
  <img src="docs/assets/screenshots/macos-themes.webp" alt="Jotiva on macOS showing Default Light, Ink and Steel Light, and Blueprint Dark alongside a quick note" width="960">
</p>

## Platform Support & Getting Started

| Platform | Requirements & Window Attachment |
| --- | --- |
| **macOS** | macOS 14+ (Universal for Apple silicon & Intel). Grant Accessibility permission under **Settings → Window attachments** to attach notes to other windows. |
| **Windows** | Windows x64 (requires Microsoft Edge WebView2). Pick a target window from the list or drag a document onto it. |
| **Linux** | Linux x86_64. Window attachment works on EWMH-compatible X11 sessions; native Wayland supports standalone notes and main windows. |

1. Download the installer for your platform from the [latest stable release](https://github.com/lin037/jotiva/releases/latest). See the [installation guide](docs/en/user-guide.md#installation) for setup.
2. Download and unzip [HelloJotiva.zip](https://github.com/lin037/jotiva/releases/latest/download/HelloJotiva.zip). Open `docs/en/HelloJotiva.md` in Jotiva to try tables, tasks, and local images, or [preview the sample on GitHub](docs/en/HelloJotiva.md).

The features below describe the current source. See the release notes for what is available in each installer.

## Product Demo (2:06)

https://github.com/user-attachments/assets/ea493f74-81ef-4c1c-a88b-c0b335f949dd

<sub>Chinese on-screen text. Credits: [Gymnopédie No. 1](https://incompetech.com/music/royalty-free/index.html?Search=Search&isrc=USUAN1100787) (Erik Satie, performed by Kevin MacLeod, excerpted and mixed) and Boat Under The Bridge (Hendrick Tomas, cropped and color adjusted) are credited in the original video under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Sound effects by [Kenney](https://kenney.nl/assets/interface-sounds) and Joseph Sardin (BigSoundBank).</sub>

## Features

### 1. Window-Attached Quick Notes

In the window you want to attach a note to, press `Option+Shift+Space` on macOS or `Alt+Shift+Space` on Windows / Linux. Use `Ctrl+Shift+Space` to create a global note.

- **Start in the tray**. With [Start at login](docs/en/user-guide.md#startup-and-tray) enabled, Jotiva creates windows on demand when you open the workspace or use a shortcut.

- **Follows the window, stays out of the way**: Different windows of the same app can hold separate notes, and one window can hold several. Unpinned notes hide when you leave the window and reappear when you come back. Press `Esc` to collapse a note into a summary bar, click the pin icon to keep it above all windows, or attach any existing sidebar document beside a reference window.
- **Jump from a note back to its window**: Press `Cmd+K` / `Ctrl+K` to search and filter by **All**, **Notes**, or **Workspace**. Selecting an attached note brings you straight back to its host window. If the window has closed, find its notes under **Window notes → Closed apps**.
- **Keep writing in the main window**. Choose **Edit in main window** from the note menu to continue working in the same Markdown file.

### 2. AI Filing and Local Files

Jotiva edits standard `.md`, `.markdown`, and UTF-8 `.txt` files directly on disk, separating **Workspace** (active project folders) from **Archive** (incoming quick notes and filed references):

- **Write first, file later**. New quick notes land in **Archive → Unfiled**. Enable optional **AI Filing**, describe the folders it can suggest, and confirm a suggestion before moving the file. Download Jotiva Cascade to use it offline, or configure an online service.
- **Work in your existing folders**. Add a repository, blog, or notes folder to the Workspace sidebar and edit its files in place. Removing a workspace folder takes it out of the sidebar.
- **Multi-window editing and conflict recovery**. Jotiva can merge edits to different parts of a file. If changes conflict, choose **Keep a copy and reload**.

### 3. Keyboard Shortcuts

- **Return to the host window after writing**. In an attached note, press `Cmd+Shift+R` (macOS) or `Ctrl+Shift+R` (Windows / Linux) to hand keyboard focus right back to the host window.
- **Move between the editor and sidebar**. Press `F6` to cycle through regions, or use `1`, `2`, or `3` with `Option` on macOS or `Alt` on Windows / Linux to focus the editor, Workspace, or Archive.
- **Integrated terminal at the active document's path**: Press `` Ctrl+Shift+` `` to open a terminal in the current file's folder for blog previews or Git commands. Sessions stay alive across tab switches, and scripts can use `JOTIVA_INBOX_DIR` to drop generated `.md` files straight into **Unfiled**.
- **Command palette & customizable bindings**: Open the command palette with `Cmd+Shift+P` / `Ctrl+Shift+P` and rebind common shortcuts under **Settings → Shortcuts**.

### 4. Markdown Live Preview

Quick notes, workspace tabs, and standalone document windows share the same editor core: CodeMirror handles typing, IME input, and undo history, while Jotiva's Rust/Wasm engine parses Markdown incrementally in a background worker.

- **Distraction-free Live Preview**: Markdown syntax reveals only inside the active block around your cursor and hides when you move away. Click directly into table cells to edit or tick checkboxes to update the file. Toggle full Markdown source anytime with `Cmd+/` or `Ctrl+/`.
- **Complete technical writing toolkit**: Write inline and block LaTeX math, code blocks (wrapped or horizontally scrollable), theme-aware Mermaid diagrams (flowcharts, sequence diagrams, Gantt charts), collapsible headings, and a live document outline in one `.md` file.
- **Long documents**. The editor updates the visible area first and keeps the scroll position, selection, and undo history when switching tabs. Enable typewriter mode to keep the caret near the middle while typing.
- **Document export**. Use **File → Export…** to preview actual page breaks and export a PDF, paginated PNGs, or one long PNG. With Pandoc installed, export Word and LaTeX projects as well. [Export guide](docs/en/user-guide.md#export-pdf-and-images)

### 5. Per-Folder Image Management

Different folders need different asset layouts. Configure image behavior globally or per folder, and subfolders automatically inherit the nearest parent folder's rule:

- **Beside the document (default)**: Save pasted screenshots into a relative subfolder beside the note (e.g., `_assets` or a per-document subfolder) so notes and images stay portable together.
- **Shared directory**: Store all images for a blog or project in a central folder (such as `../assets`) using relative paths.
- **HTTP upload**: Automatically upload pasted images to your image host or gateway and insert the returned URL.
- **Automatic size optimization**: Automatically numbers duplicate filenames and optionally compresses static PNG/JPEG images without resizing (keeping the result only when smaller, leaving animations untouched).

---

## Shareable Themes & Independent Typography

Jotiva separates **color themes** from **personal typography settings** so switching themes never ruins your layout:

- **Single-file CSS themes**: Switch between **Default**, **Ink and Steel**, **Material**, and **Blueprint** (light and dark modes), or import any `.css` theme file with live updates across open windows and terminals.
- **Persistent reading & writing habits**: Base font size, writing font, H1–H6 heading scales, ruled paper, accent color, and **Global CSS tweaks** stay intact across any theme change.

---

## Contributing & License

Start here to build from source or contribute.

- [Developer Guide](docs/en/developer-guide.md) · [Architecture](docs/en/architecture.md) · [Source architecture map](ARCHITECTURE.md) · [Verification & Releasing](docs/en/verification.md) · [Contributing](docs/en/contributing.md)
- If Jotiva helps your workflow, consider giving it a **Star** or sharing ideas in [GitHub Discussions](https://github.com/lin037/jotiva/discussions). Report problems under [Issues](https://github.com/lin037/jotiva/issues/new/choose).

Jotiva is open-source software licensed under the [MIT License](LICENSE).
