# Verification & Releasing Guide

[Developer Guide](developer-guide.md) · [Architecture](architecture.md) · [简体中文](../verification.md)

This guide covers baseline checks, the Playwright WebKit test suite, native desktop smoke runs on macOS/Windows/Linux, and signed release configuration for maintainers. Run `pnpm install --frozen-lockfile` before running these commands.

---

## 1. Baseline Checks (Every Change)

| Check | Command | What it verifies |
| --- | --- | --- |
| Typecheck & bundle | `pnpm build` | TypeScript compilation and Vite production build. |
| Frontend unit tests | `pnpm test:unit` | Accent contrast, button text legibility, and search highlights. |
| Rust lints | `cargo fmt --check --manifest-path src-tauri/Cargo.toml` and `cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Formatting and zero-warning Clippy checks. |
| Rust test suite | `pnpm test:rust` | Atomic writes, conflicts/rollbacks, migrations, window state, and shortcuts. |

The additional Word and LaTeX tests require an [official Pandoc build](https://github.com/jgm/pandoc/releases/tag/3.9.0.2). CI pins 3.9.0.2 and verifies its SHA-256. Some Linux distributions store data files separately, which makes the Word templates unavailable in the sandbox.

GitHub Actions runs frontend builds, Rust checks across all three platforms, macOS WebKit integration tests, and Ubuntu X11 / Wayland smoke runs on pull requests and pushes to `verify/**`. [CI Workflow](https://github.com/lin037/jotiva/actions/workflows/ci.yml)

---

## 2. WebKit Integration Suite

Set up the Python environment and Playwright WebKit once:

```sh
python3 -m venv .venv
source .venv/bin/activate
python3 -m pip install -r qa/web/requirements.txt
python3 -m playwright install webkit
pnpm test:web
```

`pnpm test:web` runs `pnpm build` followed by `test:web:editor` and `test:web:ui`. Build `dist/` with `pnpm build` before running individual suites below (set `WEBKIT_EXECUTABLE` if pointing to a custom WebKit binary):

Both `document-windows.py` and `ui.py` use the desktop `dist/` by default. To verify a local editor package, build a disposable desktop copy with the package and pass `--dist /path/to/copy/dist` to both scripts. Run `--plain-text-source --export` and `--table-widths` there while keeping the current dependencies and build intact.

| Command | Coverage |
| --- | --- |
| `pnpm test:web:editor` | Cross-window merge & conflict recovery, tab undo history, quick-note resume, and worker reclamation (`python3 qa/web/document-windows.py --sync` / `--history` / `--resume`). |
| `python3 qa/web/document-windows.py --first-input` | Included in the editor suite. Verify keys before and after Worker readiness against the complete saved 20,000-line document. Its table-free source skips layout storage. |
| `python3 qa/web/document-windows.py --tab-soak` | Run 500 keyboard switches separately. Report median and P95 by direction, visible section, Worker count and mounted lines, then check a fresh scroll and return. |
| `pnpm test:web:ui` | File tree, window picker, focus navigation, and Accessibility grant/revoke/retry flows. |
| `python3 qa/web/document-windows.py --plain-text-source` | Verify that Enter after a list item in TXT inserts only a newline and that preview and reload preserve the text. |
| `python3 qa/web/ui.py --table-widths` | Check 5,000-row virtualization, paired dragging, reload, resize, A4/A3 preview proportions, reset and duplicate headers. |
| `pnpm test:web:visual` | Screenshot checks for heading carets and scrollbars (best run on a fixed display scale). |
| `pnpm test:theme` | Theme import, update, rename, and global CSS formatting/sync across windows. |
| `pnpm test:shortcuts` | Window dispatch, focus navigation, shortcut search/recording/save, and reset to defaults. |
| `pnpm test:capacity` | Large-folder scans, tree pagination, multiple tabs, and long-document scrolling. |
| `pnpm test:filing` | Loopback HTTP test for Jev filing, timeouts, errors, API key management, and confirmation moves (no live API key required). |
| `pnpm test:filing:live` | Optional live check: set `JEV_API_KEY` or `JEV_API_TOKEN` in `.env`, or export `JOT_JEV_ENDPOINT` and `JOT_JEV_API_KEY` for a custom endpoint. |
| `python3 qa/web/document-windows.py --history-compat` | Upgrade diagnostic checking tab switches when history snapshots are unavailable. |

---

## 3. Native Desktop Smoke Tests

### Desktop performance baseline

Run `pnpm test:performance` on macOS to measure typing, document switching, source pagination, and saves. Each workload checks the result of the operation. Use `pnpm test:performance --case switch` for document switching alone, or select `input`, `source`, or `save`. [Workloads and baseline](../../qa/performance/README.md)

Use `pnpm test:performance:interaction --release --case launch` to time a new process until the workspace appears and the first document becomes editable. Select `--case burst` for queued tab selections or `--case render` to check visible text, editing readiness, and jumps between the ends of a long document.

### Windows
On an unlocked Windows desktop with Microsoft Edge and WebView2 Runtime, run `pnpm build` followed by `node qa/windows/smoke.mjs`. The script uses isolated profiles and a 350-line UTF-8 CRLF fixture to test drag-to-attach, long-document shortcuts, cross-window sync, host close detachment, and Explorer file reveal.

### Linux
On Ubuntu 24.04 or WSL Ubuntu, install `xvfb xauth dbus-x11 openbox xdotool zenity weston thunar fonts-noto-cjk` in addition to build prerequisites, run `pnpm build`, then run:

```sh
GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 LIBGL_ALWAYS_SOFTWARE=1 \
  xvfb-run -a dbus-run-session -- python3 qa/linux/smoke.py
WEBKIT_DISABLE_DMABUF_RENDERER=1 LIBGL_ALWAYS_SOFTWARE=1 \
  xvfb-run -a dbus-run-session -- python3 qa/linux/smoke.py --wayland
```

To verify `.deb` file associations, run `xvfb-run -a dbus-run-session -- python3 qa/linux/package.py <path-to.deb>`.

### macOS
Run on an unlocked, logged-in macOS desktop and avoid touching the keyboard/mouse during automated input runs (the shared test binary builds into `qa/.cache/target`):

| Scenario | Command |
| --- | --- |
| Cross-app search from all-Spaces windows, checking the exact document beneath the note | `python3 -m qa.macos.run --smoke --quick-key u --sticky-host` |
| Standard native smoke run | `pnpm test:macos:smoke` (or `python3 -m qa.macos.run --smoke --quick-key u` if the default shortcut is taken) |
| Login startup, tray recovery, on-demand windows and main process RSS | `pnpm test:performance:login` |
| Disk persistence, conflicts & restart recovery | `pnpm test:macos:storage` |
| Shortcut recording, menus & global conflicts | `pnpm test:macos:shortcuts` |
| Drop or paste files into workspace and archive folders | `python3 -m qa.macos.folder_import` |
| Build isolated test bundle only | `python3 -m qa.macos.run --build-only` |
| Multi-window z-order & document flows | `python3 -m qa.macos.sibling_windows` (`--main-open`), `python3 -m qa.macos.window_flows.replay capture documents` |
| Multi-display, fullscreen host & Spaces | `python3 -m qa.macos.window_flows.replay displays fullscreen`, `python3 -m qa.macos.window_flows.replay spaces --space-display 1` |
| Cold/warm quick-note launch & WebView rebuild | `python3 -m qa.macos.run --quick-key u` |

---

## 4. Signed Releases & Auto-Updater (Maintainers)

1. Match the version in `package.json`, `src-tauri/Cargo.toml`, the `jot` entry in `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. Add the release notes at `.github/release-notes/vX.Y.Z.md`. Include code, tests, version changes and bilingual notes in one PR from this repository. Once CI passes, merge it and tag the merge on `main` as `vX.Y.Z`. The release verifies the PR result and the tested Git tree. Missing or mismatched evidence stops publication. Merging and releasing do not repeat the full CI suite.
2. To validate signed candidates first, set `JOTIVA_SIGNED_RELEASE=true` and run [Release packages](../../.github/workflows/release.yml) on the tag with `publish` off. Verify the source revision, `SHA256SUMS`, the platform URLs and signatures in `latest.json`, and the contents of `HelloJotiva.zip`.
3. Test a clean install and an upgrade from the previous release with isolated data. Verify the version, saved notes and preferences after restart. Publish those exact files with the release notes, then check the public update feed. Enabling `publish` on another run builds new packages.

### GitHub Actions Variables & Secrets

Tauri update signing protects in-app updates. Set `JOTIVA_MACOS_SIGNED_RELEASE` or `JOTIVA_WINDOWS_SIGNED_RELEASE` to `true` to also enable the corresponding platform's publisher signing. With updater signing alone, macOS builds use ad-hoc signing and Windows installers have no publisher signature.

| Purpose | Configuration |
| --- | --- |
| **Updater signing** | Variable `JOTIVA_UPDATER_PUBLIC_KEY`; Secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (back up the private key offline and keep it consistent across releases). |
| **macOS signing & notarization** | Secrets `JOTIVA_MAC_CERTIFICATES` (Base64 `.p12` containing Developer ID Application & Installer identities) and `JOTIVA_MAC_CERTIFICATE_PASSWORD`; Variables `APPLE_SIGNING_IDENTITY`, `JOT_INSTALLER_IDENTITY`, `APPLE_TEAM_ID`; Secrets `APPLE_ID` and `APPLE_PASSWORD` (app-specific password). |
| **Windows Authenticode** | Secrets `JOTIVA_WINDOWS_CERTIFICATE` (Base64 `.pfx`) and `JOTIVA_WINDOWS_CERTIFICATE_PASSWORD` (replace the import step if using hardware or cloud signing). |

> Test upgrades in place on the same Mac with the same bundle identifier and install path. macOS may ask for Accessibility permission again with ad-hoc signing. For Developer ID builds, test permission continuity across versions signed by the same team.
