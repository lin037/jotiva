"""Build and drive isolated macOS QA applications."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import shutil
import subprocess
import time

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[1]
TARGET = PROJECT / "qa/.cache/target"
FRAME_OBSERVER = HERE / "frame-observer.rs"


def build_test_app(work, identifier, samples, probe=HERE / "probe.js", query=None, observer=None, data=None, native_probe=None, pasteboard=None, release=False, startup_probe=None, system_tray=False):
    dist = work / "dist"
    subprocess.run(["pnpm", "build", "--outDir", str(dist)], cwd=PROJECT, check=True)
    shutil.copyfile(probe, dist / "probe.js")
    index = dist / "index.html"
    query = query if query is not None else f"samples={samples}"
    index.write_text(index.read_text().replace(
        "</body>", f'<script type="module" src="/probe.js?{query}"></script></body>',
    ))

    native = work / "src-tauri"
    shutil.copytree(PROJECT / "src-tauri", native, ignore=shutil.ignore_patterns("target", "gen"))
    if pasteboard:
        # Use a separate system pasteboard so the test never takes ownership of the user's clipboard.
        ui = native / "src/platform/macos/objc/native_ui.m"
        original = ui.read_text()
        selector = ": NSPasteboard.generalPasteboard;"
        assert original.count(selector) == 1
        ui.write_text(original.replace(selector, f': [NSPasteboard pasteboardWithName:@"{pasteboard}"];'))
    catalog = work / "src/desktop"
    catalog.mkdir(parents=True)
    for source in (PROJECT / "src/desktop").glob("shortcut-*.json"):
        shutil.copyfile(source, catalog / source.name)
    translations = work / "src/i18n"
    translations.mkdir()
    shutil.copyfile(PROJECT / "src/i18n/en.json", translations / "en.json")
    startup = native / "src/startup.rs"
    if not system_tray:
        # macOS may retain an entry for each transient executable. Do not register
        # a status item for unrelated probes, even with an isolated data directory.
        source = startup.read_text()
        hook = "desktop::tray::restore(app.handle())"
        assert source.count(hook) == 1
        startup.write_text(source.replace(hook, "Ok::<(), tauri::Error>(())"))
    if startup_probe:
        shutil.copyfile(startup_probe, native / "src/qa_startup.rs")
        hook = "            RunEvent::ExitRequested {"
        source = startup.read_text()
        assert source.count(hook) == 1
        startup.write_text('#[path = "qa_startup.rs"] mod qa_startup;\n' +
                           source.replace(hook, '            RunEvent::Ready => qa_startup::ready(app),\n' + hook))
    if native_probe:
        shutil.copyfile(native_probe, native / "src/qa_probe.m")
        build = native / "build.rs"
        build.write_text(build.read_text().replace(
            'cc::Build::new()', 'cc::Build::new().file("src/qa_probe.m")',
        ))
    if observer:
        shutil.copyfile(observer, native / "src/qa_observer.rs")
        main = native / "src/main.rs"
        program = main.read_text().replace("mod desktop;", "mod qa_observer;\nmod desktop;")
        main.write_text(program)
        registry = native / "src/commands/mod.rs"
        handlers = registry.read_text()
        assert handlers.count("tauri::generate_handler![") == 1
        registry.write_text(handlers.replace("tauri::generate_handler![", "tauri::generate_handler![crate::qa_observer::qa_frame,"))
    # These files differ between probes. copytree preserves their source mtimes,
    # so a shared Cargo target could otherwise reuse the previous probe's build script.
    (native / "build.rs").touch()
    (native / "src/main.rs").touch()
    config_path = native / "tauri.conf.json"
    config = json.loads(config_path.read_text())
    config["identifier"] = identifier
    if data is not None:
        config["app"]["appDirectoriesOverride"] = str(data.resolve())
    config["app"]["security"]["capabilities"] = [
        "default", "document", "picker",
        {
            "identifier": "qa-window-size",
            "windows": ["main"],
            "permissions": ["core:window:allow-set-size", "core:window:allow-set-position"],
        },
        {
            "identifier": "qa-close-settings",
            "windows": ["settings"],
            "permissions": ["core:window:allow-close"],
        },
    ]
    config_path.write_text(json.dumps(config, indent=2))
    subprocess.run([
        "cargo", "build", "--locked", "--target-dir", str(TARGET),
        "--features", "tauri/custom-protocol", *(["--release"] if release else []),
    ], cwd=native, check=True, env={
        # Keep compiled dependencies across QA runs without retaining debug objects per probe.
        "CARGO_PROFILE_DEV_DEBUG": "0",
        "CARGO_PROFILE_DEV_INCREMENTAL": "false",
        **os.environ,
    })
    return TARGET / ("release" if release else "debug") / "Jotiva"


@contextmanager
def launch(binary):
    app = subprocess.Popen([binary])
    try:
        yield app
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(timeout=10)


def external_paths(notes):
    """Numbered records supersede entries in the compact recent-file index."""
    index = notes / "recent-files-v1.json"
    paths = {row["id"]: row["path"] for row in json.loads(index.read_bytes())} if index.exists() else {}
    for entry in notes.glob("*.json"):
        if entry.stem.isdecimal():
            paths[int(entry.stem)] = json.loads(entry.read_bytes()).get("file")
    return {Path(path).resolve() for path in paths.values() if path}


def record_markdown(path):
    try:
        record = json.loads(path.read_bytes())
        original = record.get("file") or (record.get("location") or {}).get("path")
        if original:
            try:
                return Path(original).read_bytes().decode()
            except FileNotFoundError:
                pass
        return record.get("markdown", "")
    except FileNotFoundError:
        return ""


def stage(data, app, name):
    deadline = time.monotonic() + 40
    while app.poll() is None and time.monotonic() < deadline:
        for path in (data / "notes").glob("[0-9]*.json"):
            markdown = record_markdown(path)
            tag, _, payload = markdown.partition("\n")
            if tag == "#probe:error":
                raise AssertionError(payload)
            if tag == "#probe:" + name:
                return json.loads(payload)
        time.sleep(.04)
    raise RuntimeError(f"Waiting for {name}, application exit code {app.poll()}")
