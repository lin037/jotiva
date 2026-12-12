# Jotiva User Guide

[Website](https://lin037.github.io/jotiva/en/) · [Product film](https://lin037.github.io/jotiva/en/watch/) · [GitHub](../../README.en.md) · [Shortcuts](shortcuts.md) · [Themes](themes.md) · [简体中文](../user-guide.md)

Jotiva edits local Markdown (`.md`, `.markdown`) and UTF-8 plain text (`.txt`) files directly on your disk. It is built around five core capabilities for everyday technical and note-taking workflows:
- **Window-Attached Quick Notes**: Pin notes right beside the app window you are working in—they hide when you switch away and reappear when you return;
- **AI Filing**: Capture thoughts immediately without picking a folder, then get content-based folder suggestions when you are ready to organize;
- **Mouse-Free Workflow**: Summon notes, return focus to the host app, search, switch UI regions, and edit tables entirely from the keyboard;
- **Instant Live Rendering**: Syntax markers reveal only at the cursor while tables, LaTeX math, and Mermaid diagrams render and edit in place;
- **Per-Folder Image Management**: Configure image storage rules per directory (subfolder beside the doc, shared folder, or HTTP upload) with automatic subfolder inheritance.

Every note is a plain file on your disk, ready for Git or any other editor.

---

## Installation

Download the installer for your platform from [GitHub Releases](https://github.com/lin037/jotiva/releases):

| Platform | How to install |
| --- | --- |
| **macOS 14+** | The `universal` build runs on Apple silicon and Intel. Open the `.dmg` and drag Jotiva into Applications, run the `.pkg` installer, or unzip and move the app into Applications. |
| **Windows x64** | Run the `-setup.exe` installer and follow the prompts (requires Microsoft Edge WebView2). |
| **Linux x86_64** | On Debian / Ubuntu, run `sudo apt install ./filename.deb`. For AppImage, run `chmod +x ./filename.AppImage` and launch it. |

> [!NOTE]
> If a release package is unsigned or unnotarized, your operating system may show a security prompt the first time you open it. This guide follows the current source. Features depend on the installer version.

---

## 1. Quick Notes Beside Other Windows

Attach a note to the window you are using. The note keeps its position on the screen when you move that window.

1. **Attach to the active window**: Select the window you want to associate with the note, then press `Option+Shift+Space` on macOS or `Alt+Shift+Space` on Windows / Linux to attach a quick note. Different windows of the same app can keep separate notes, and one window can hold multiple notes.
2. **Return focus without the mouse**: When you finish jotting something down in an attached note, press **`Cmd+Shift+R`** (macOS) or **`Ctrl+Shift+R`** (Windows / Linux) to hand keyboard focus straight back to the host window.
3. **Auto-hide, collapse, or pin**: Press **`Esc`** to collapse a note into a compact summary bar, or click the pin icon to **Keep above other windows**. When you switch to another app, unpinned attached notes hide automatically and reappear when you return.

In the main editor, open **Reference notes** with `Cmd+Shift+Y` on macOS or `Ctrl+Shift+Y` on Windows / Linux. Search or filter by source, select a note using the arrow keys, and press Enter to insert it.

Double-click the title to rename a note, or focus it and press F2. This works both expanded and folded. Press Enter on a folded title to expand. While folded, you can pin the note, open More, or choose an attachment target in a separate window. On the docked list, click a filename or press Enter to open just that note. Activate the same row again to tuck the note away and keep the list visible. **Restore note layout** returns the group to its previous positions and folded states. Closing the host or quitting Jotiva saves each note’s position and folded state for recovery. On macOS, Jotiva restores the group when it recognizes the same host. On Windows and X11, choose a host for an offline note to restore its saved layout.

Press `Ctrl+Shift+Space`, or choose **New global note** in the Window or tray menu to create a standalone note. Use the pin button to keep it above other windows. In Settings → Shortcuts you can assign separate global keys to independent capture, focusing a host’s note, and docking or restoring notes.

### Default applications and TXT

Go to **Settings → Editor → Default applications**. To use Jotiva for Markdown only, change the `.md / .markdown` group and leave `.txt` alone.

- On macOS and Linux, choose **Set as default** and confirm. Jotiva reads the system default again. macOS may prompt for consent. Linux requires a registered desktop entry.
- On Windows, choose **Open Default Apps…**, then search for each extension and select Jotiva.
- To switch back, choose another application in your operating system. On macOS, select a file in Finder, press `⌘I`, choose an application under **Open with**, then click **Change All**.

UTF-8 `.txt` files open in Source mode. You can switch to Live Preview to see Markdown formatting. Changing views preserves the text and file extension. Explicit formatting commands still insert markup.

### Startup and tray

Use **Settings → Startup and tray** to manage login, the tray icon and the optional **Open workspace** global shortcut. **Start at login** is off by default. With it enabled, Jotiva waits in the background and creates windows on demand. Choose **Quit Jotiva** to stop the app.

**macOS** keeps the Dock icon by default. Click the lightning bolt in the menu bar to open the workspace or right-click it for the menu. Once you can reopen the workspace, you can enable **Hide the Dock icon after closing the last window**. Minimizing keeps the icon. Opening the workspace, a standalone document or Settings brings it back.

- If the icon is missing, use **Jotiva → Startup and tray…** at the top left.
- For **Not enough space**, hide other icons in [System Settings → Menu Bar](https://support.apple.com/guide/mac-help/mchlad96d366/mac), then choose **Check again**. Once the icon appears, hold ⌘ and drag it farther right. Jotiva keeps its Dock entry if it detects insufficient space when closing.
- For **Unavailable**, check whether macOS allows Jotiva in the menu bar. For **Not registered**, try **Recreate icon**.

**Windows and Linux** keep ordinary windows on the taskbar. Notes and helper windows request no taskbar entry. Check hidden icons or Linux desktop tray support if the icon is missing.

### Attach an existing file or expand in the main window
- **Attach an existing document**: Right-click any file in the sidebar and choose **Attach to window…**, then switch to the target window or click **Choose from list…**. On Windows, you can also drag a document onto a window.
- **Continue in the main workspace**: Click **Edit in main window** inside a quick note to open the exact same local file in the main workspace with the outline, sidebar, and terminal.

### Jump back to the original window from your notes
In the main window, click the title-bar search field or press **`Cmd+K`** (macOS) or **`Ctrl+K`** to open the dropdown. Use **Find notes and documents** in the tray menu or your configured global search shortcut to open the floating search window.

- **All** searches notes and documents, including filed documents. **Notes** shows unfiled items, with desktop and attached notes in use listed first. Right-click a note in use to pin or file it. **Workspace** searches workspace files.
- Selecting an attached result returns you to its associated window. Type `>` in the main window to enter command mode, and press `Esc` to leave search.
- On macOS, a window shown on all Spaces may cover a document you switch to from note search. When Jotiva detects this overlap, the note title bar offers **Hide** with the previous app’s name. This hides **all windows of that app**. Use **Show** or switch back from the Dock to reveal them. Ignore the button to leave both apps unchanged.
- Registered notes match by body content; unregistered files in the workspace or archive folders match by filename.
- If the original window has been closed, the note remains safe under **Awaiting reattachment** or via search, ready to be attached to a new window anytime.

<details>
<summary>Platform attachment details & macOS Accessibility troubleshooting</summary>

- **macOS**: Grant **Accessibility** permission under **Settings → Note Windows** so Jotiva can identify other apps' windows. If macOS asks for permission again after an update, request it there. If Accessibility is enabled in System Settings but Jotiva still asks for permission, quit Jotiva and reopen it from Applications. If the prompt persists, re-add the current app under **System Settings → Privacy & Security → Accessibility**.
- **Windows**: Choose a window from the list or drag a document onto the target window.
- **Linux**: Window attachment works in EWMH-compatible X11 sessions. Native Wayland supports standalone notes. Global shortcut availability depends on your desktop session.

</details>

---

## 2. Instant Live Rendering & Long-Form Writing

Press **`Cmd+O`** / **`Ctrl+O`** to open a local Markdown or UTF-8 `.txt` file, or start with [HelloJotiva.md](HelloJotiva.md).

### In-place Live Preview & full source toggle
- **Edit what you see**: In Live Preview, Markdown syntax markers appear only around your cursor in regular blocks and hide when you move away. Click directly into table cells to edit them, or tick checkboxes to update the file on disk.
- **Built for technical writing**: Combine inline and block LaTeX math, code blocks (with line wrapping or horizontal scrolling), theme-matched Mermaid diagrams (flowcharts, sequence diagrams, Gantt charts), tables, task lists, and images in a single `.md` file.
- **Typewriter mode**: Enable it under **Settings → Editor → Editor preferences**. The caret follows your typing near the center, with extra scroll room below the last line. It works in both Live Preview and Source mode.
- **Instant source toggle**: Press **`Cmd+/`** / **`Ctrl+/`** anytime to switch to full Markdown source, and press again to return to Live Preview.

### Saving preferences

The page heading indicates how changes are saved. Appearance, Editor, Note Windows and Shortcuts save automatically. Use **Save settings** for global image preferences and the AI filing form. Switching sections with unsaved changes lets you stay or discard them. Folder rules and API keys have their own confirmation steps.

### Choose and import writing fonts

In the editor settings, choose the writing font. Maple Mono, JetBrains Mono, Kai and Georgia use locally installed fonts with system fallbacks. **Import font…** adds a TTF or OTF to Jotiva only. Imported files persist across restarts and identical files share a single copy. Select an imported font and choose **Remove font** to delete the local copy without affecting the original file. Check that your license permits the intended use and export.

### Export PDF and images

Choose **File → Export…** or use the context menu on a workspace file, archive item, or document tab. For PDF and paginated PNGs, choose A3, A4, A5, B4, B5, Letter or Legal, orientation, margins, and one to four columns. Use **Preview pages** to page through the full document. Saving a PDF or generating paginated PNGs reuses that pagination when the settings match. For a long PNG, adjust the layout width and output scale independently. PDF and PNG can match the editor theme or use light or dark colors. The **Academic paper** preset uses a serif typeface, wider margins, and print-friendly tables.

Choose a destination after clicking **Export…**. The dialog starts in Downloads and remembers your last successful destination. PDF and long-image exports save one file. Page images are numbered inside a subfolder named after the document.

Hover over or click **Exports** at the bottom of the window to check progress, cancel or retry a job, or open a completed export.

### Export Word and LaTeX

Jotiva runs Pandoc in a [sandbox](https://pandoc.org/MANUAL.html#option--sandbox). Some Linux distributions store templates separately. If Word export reports missing templates, use an [official Pandoc package](https://github.com/jgm/pandoc/releases/latest).

Install the [official Pandoc build](https://pandoc.org/installing.html) to export Word or LaTeX from the same dialog. Headings, tables, and supported equations stay editable. Local images are embedded or included in the project. Mermaid is exported as code, and online images as links.

- **Word (.docx)** uses default styles. Choose an existing `.docx` to use its paragraph, heading, and page styles.
- **LaTeX project (ZIP)** includes `main.tex`, `body.tex`, and local images. Extract the archive and compile `main.tex` with XeLaTeX and CTeX, or include `body.tex` and the images in your own template. Use the preamble in `main.tex` to identify the required packages. The Academic paper preset adds numbered sections and adjusts margins and line spacing.

### Mouse-free navigation, tabs, and multiple windows
- **Keyboard region switching** uses **`F6`** / **`Shift+F6`** to cycle through regions. Use `1`, `2`, or `3` with `Option` on macOS or `Alt` on Windows / Linux to focus the editor, Workspace, or Archive. Navigate and edit tables directly with `Tab`, `Enter`, and table shortcuts (see [Shortcut Reference](shortcuts.md)).
- **Workspace sidebar**. Click **Add workspace folder…** or drop a folder onto **Workspace** or its file tree to add the original directory. Creating a new document writes an empty file immediately and lets you type its name inline (adding a numeric suffix if the name is taken).
- **Outline & section folding**: Jump through long documents using the right-hand **Document outline**, or fold/unfold sections with `Control+Shift+O` / `Ctrl+Shift+O`.
- **Mermaid flowcharts** can wrap to the document width and offer an overview for tall diagrams.
- **Preview tabs & side-by-side windows**: Single-clicking a file in the sidebar opens it in an italic **preview tab** that gets reused as you browse. Start editing, double-click the file/tab, or choose **Keep tab** to keep it open (or disable **Preview files on single click** in **Settings → Editor**). Right-click a file or tab and select **Open in new window** to compare two documents side by side.

### Table widths

Drag a header divider or focus it and use the arrow keys to resize adjacent columns. Double-click a divider or press Enter to reset the table. Adjustments stay on this device and leave the Markdown untouched. Tables with duplicate headers in the same section keep adjustments only in the current view.

### Auto-save & conflict-safe merging
Jotiva auto-saves shortly after you pause typing, or immediately when you press **`Cmd+S`** / **`Ctrl+S`**. The editor updates when another app saves or replaces an open file. Jotiva can merge edits to different parts of the document. If edits overlap, choose **Keep a copy and reload** to save your unsaved edits into **Archive → Unfiled** before reloading the file from disk.

---

## 3. AI Filing and Archive Organization

Jotiva separates active project directories from incoming quick thoughts so you can write first and organize later:
- **Workspace**: Folders you actively maintain (codebases, blogs, vaults). Removing a folder from the workspace **only removes its sidebar entry—it never deletes files on disk**. Dragging a file to another folder moves it on disk.
- **Archive**: New quick notes start in **Archive → Unfiled**. When you are ready to organize them, move them manually from the status bar path menu or context menu (**Move to archive folder…**), or ask **AI Filing** for a folder suggestion.

Right-click the file tree background to add a folder. Use the context menu or F2 to rename a workspace folder inline. Drop Markdown or text files from your file manager onto a workspace or archive folder, or copy the files, select the folder, and paste. Jotiva opens the copies and adds a number to duplicate filenames. Drag the divider above Window Notes to resize the file tree and notes panel. Drag the divider between **Active** and **Closed apps** to resize them. When **Closed apps** is collapsed, drag its divider up to expand it.

### AI folder suggestions (optional)

AI Filing is off by default. Open **Settings → AI Filing**, choose a mode, enable AI Filing, and save.

- **Local model**. Download Jotiva Cascade to use it offline. Document contents and reference excerpts from candidate folders are processed on your device.
- **Online service**. Choose Jev SystemOne or OpenAI Chat, enter the base URL and model, and use **Set up API key…** and **Test connection**. Remote services require HTTPS. For local development, use `127.0.0.1` or `[::1]`. The credential store keeps a separate key for each protocol. Online mode requires at least 20 letters or digits and sends the selected service an excerpt of up to 6,000 characters, candidate folder names and descriptions, and any filing preferences you enter.

For either mode, right-click an imported archive folder, open **Archive folder settings…**, enter a display name and describe what belongs in it, and enable **Allow AI to file notes here**. Then click **AI Filing** in an unfiled or archived document to request a suggestion. Jotiva leaves the file in place if the current folder fits or no suitable destination is found. A move to a different folder needs your confirmation.

<details>
<summary>Default Unfiled folder paths on disk</summary>

Use the status bar or context menu to reveal an unfiled note in your file manager, or browse directly:
- **macOS**: `~/Library/Application Support/io.github.lin037.jot.desktop/notes/inbox/`
- **Windows**: `%APPDATA%\io.github.lin037.jot.desktop\notes\inbox\`
- **Linux**: `~/.local/share/io.github.lin037.jot.desktop/notes/inbox/` (or replace `~/.local/share` with `$XDG_DATA_HOME`)

</details>

---

## 4. Per-Folder Image Management

In Live Preview, hover over an image and click the preview icon in its upper-right corner. Zoom in for detail or use the left and right arrow keys to browse the other images in the document.

When you paste a screenshot or insert an image from the toolbar, Jotiva stores it according to **Settings → Images** or the folder's **Image settings…** context menu:

| Storage method | Best for | Example setup |
| --- | --- | --- |
| **Save to a folder** (default) | Enter a path or use **Choose folder…**. | With the global default `_assets`, images go next to each document. Setting `../assets` for `blog/posts` puts images in `blog/assets/`. Choosing a local folder fills in its absolute path and Markdown uses `file:///…` links. |
| **Upload to an image host** | Insert an online link in Markdown. | Select a saved profile or use **New upload profile…** to add one in Settings. |

The rule dialog shows the absolute image directory and link type. Relative Markdown links start in each document’s own folder. **Save** applies the rule immediately. **Save settings** in Settings applies the global settings.

A global relative path starts in the folder containing each document. To start from a specific folder for a project, add a rule under **Folder rules**. You can edit both the image directory and the default upload profile at any time, then choose which to use under **Default storage method**.

- **Automatic folder inheritance**: Subfolders use the nearest parent rule. A relative image folder is calculated from the folder that defines the rule. **Remove rule** restores the nearest parent rule or the global default.
- **Deduplication & size compression**: Local modes can group images into subfolders by document name and append a suffix to duplicate filenames. Optional **Automatically compress still images** optimizes static PNG/JPEG files without resizing when smaller, while preserving animated images (32 MiB limit per file).

<details>
<summary>Upload protocols and endpoint examples</summary>

Save multiple profiles under **Settings → Images → Upload profile**. The global default and each folder can choose their own profile. The request example updates as you edit.

- **POST · multipart/form-data** sends one file field. The default field is `file`, and you can change it. The endpoint must return 2xx and a JSON response containing an HTTP(S) image URL. For `{"data":{"url":"https://cdn.example.com/photo.png"}}`, use `/data/url` as the JSON Pointer.
- **PUT · raw image bytes** uses an upload URL such as `https://upload.example.com/images/{filename}` and a public URL such as `https://cdn.example.com/images/{filename}`. Both placeholders receive the same filename. The request uses the image's MIME type for `Content-Type` and sends the file as the body. On a 2xx response, Markdown uses the configured public URL.
- Both protocols can send `Authorization: Bearer <token>`. The system credential store holds the token. For providers that require OSS/S3 request signing, temporary credentials, presigned upload URLs with query parameters, or extra form fields, handle those requirements in your own upload endpoint.

</details>

---

## 5. Integrated Terminal

Run blog previews, link checks, or Git commands right from the active document's folder without leaving the keyboard:
- **Open at the active file's path**: Press **`` Ctrl+Shift+` ``** in the main window to return to a terminal session for the current location or start a new one. You can also right-click a folder or tab and choose **New terminal here**.
- **Persistent sessions**: Switching or closing documents keeps running shells alive. Click **`+`** to start additional sessions, switch sessions from the right-hand list (a tab strip above the output in narrow panes), or rename them via context menu / `F2`.
- **Drag paths & `JOTIVA_INBOX_DIR`**: Drag a file or document tab into the terminal to insert its escaped path. Scripts can write generated `.md` files into `JOTIVA_INBOX_DIR` (`"$JOTIVA_INBOX_DIR"` in Bash/Zsh, `$env:JOTIVA_INBOX_DIR` in PowerShell) to place them straight in **Archive → Unfiled**.

---

## 6. Appearance, Language, Shortcuts & Updates

- **Interface language**: Press **`Cmd+,`** / **`Ctrl+,`** to open Settings, then switch between **English** and **简体中文** under **Settings → Appearance → Interface language**. Open windows update immediately.
- **Themes & personal typography**: Color themes are separated from your personal font size, writing font, heading scales, ruled paper, and global CSS tweaks. See the [Themes Guide](themes.md).
- **Shortcuts**: Customize supported shortcuts under **Settings → Shortcuts**, or browse defaults in the [Shortcut Reference](shortcuts.md).
- **Software updates**: Update-enabled builds check automatically at startup and every six hours, or manually under **Settings → Software updates** (for Debian `.deb` packages, download and install the new version). Jotiva saves open editors before restarting and prompts if terminal sessions are active.
