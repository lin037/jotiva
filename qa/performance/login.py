"""Compare ordinary and login launches of the same isolated macOS app."""
import json
from pathlib import Path
import select
import statistics
import subprocess
import tempfile
import time

from ..macos.harness import TARGET, build_test_app


def sample(binary, background, wake, hide_dock=False):
    started = time.monotonic()
    with subprocess.Popen([binary, *(["--autostart"] if background else [])],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as app:
        def state(command=None):
            if command:
                app.stdin.write((command + "\n").encode())
                app.stdin.flush()
            while select.select([app.stdout], [], [], 15)[0]:
                line = app.stdout.readline()
                if not line:
                    break
                if line.startswith(b"QA "):
                    result = json.loads(line[3:])
                    return result
            raise AssertionError(f"No response to {command}, exit={app.poll()}")

        def expect_state(command, check):
            current = state(command)
            for _ in range(100):
                if check(current):
                    return current
                time.sleep(.05)
                current = state("snapshot")
            raise AssertionError((command, current))

        try:
            initial = state()["windows"]
            elapsed = round(1000 * (time.monotonic() - started))
            assert initial == ([] if background else ["main", "quick"]), initial
            time.sleep(3)
            snapshot = state("snapshot")
            assert snapshot["tray"] in ("available", "crowded", "hidden"), snapshot
            accessible = snapshot["tray"] == "available"
            if accessible:
                assert snapshot["trayFrame"], snapshot
            assert snapshot["dock"] == (not (background and hide_dock and accessible)), snapshot
            windows = snapshot["windows"]
            assert ("main" in windows if not background else not windows), windows
            rss = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(app.pid)]))
            if background:
                for _ in range(3):
                    restored = state("restore")
                    assert restored["tray"] == snapshot["tray"] and not restored["windows"], restored
                if wake:
                    def workspace(s):
                        return "main" in s["windows"] and s["dock"] and not s["minimized"]

                    def after_close(s):
                        return s["dock"] == (not hide_dock or s["tray"] != "available")

                    if not accessible:
                        print(f"Tray {snapshot['tray']}: verifying Dock fallback, skipping icon click.", flush=True)
                    expect_state("click" if accessible else "tray-main", workspace)
                    expect_state("minimize", lambda s: s["dock"] and s["minimized"])
                    expect_state("tray-main", workspace)
                    assert "settings" in state("tray-startup")["windows"]
                    assert "settings" in state("tray-updates")["windows"]
                    expect_state("close-main", lambda s: s["windows"] == ["settings"] and s["dock"])
                    expect_state("close-settings", lambda s: not s["windows"] and after_close(s))
                    expect_state("jot-quick", lambda s: s["quickFocused"] and after_close(s))
                    expect_state("shortcut" if hide_dock else "tray-main", workspace)
                    expect_state("close-main", lambda s: "main" not in s["windows"] and after_close(s))
                    if hide_dock and accessible:
                        expect_state("click", workspace)
                        try:
                            assert state("hide-icon")["tray"] == "hidden"
                            expect_state("close-main", lambda s: "main" not in s["windows"] and s["dock"])
                        finally:
                            state("show-icon")
                        print("Hidden status item preserved the Dock.", flush=True)
                    print(f"Minimize, close, quick-only focus and reopen passed (hideDock={hide_dock}, click={accessible}).", flush=True)
                else:
                    app.stdin.write(b"jot-quit\n")
                    app.stdin.flush()
                    assert app.wait(timeout=10) == 0
            return dict(readyMs=elapsed, windows=windows, rssMiB=round(rss / 1024, 1))
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=10)


def main():
    TARGET.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET) as directory:
        work = Path(directory)
        data = work / "data"
        data.mkdir()
        preferences = dict(quick=None, standalone=None, search=None, dock=None, focusNote=None)
        settings = data / "settings.json"
        settings.write_text(json.dumps(preferences))
        probe = work / "empty.js"
        probe.touch()
        binary = build_test_app(work, "io.github.lin037.jot.qa.login", 1, data=data,
                                probe=probe, startup_probe=Path(__file__).with_suffix(".rs"), system_tray=True)
        for background in (False, True):
            rows = [sample(binary, background, i == 0) for i in range(3)]
            print(json.dumps(dict(background=background, samples=rows,
                                  medianMiB=statistics.median(r["rssMiB"] for r in rows))), flush=True)
        settings.write_text(json.dumps(dict(preferences, hideDockWhenClosed=True, openWorkspace="Control+Shift+F8")))
        sample(binary, True, True, hide_dock=True)


if __name__ == "__main__":
    main()
