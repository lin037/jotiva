"""Exercise AppKit key equivalents, recording and Carbon registration in an isolated Jotiva."""
import argparse
import json
from pathlib import Path
import tempfile
import time

from .harness import HERE, TARGET, build_test_app, launch, stage


def exercise(work, standalone=False):
    data = work / "data"
    data.mkdir()
    keys = {"quick": "Control+Shift+F18", "search": None, "dock": None}
    if standalone:
        keys = {"quick": "Control+Shift+Space", "standalone": "Alt+Shift+Space", "notes": {}}
    if not standalone:
        keys["standalone"] = None
    (data / "settings.json").write_text(json.dumps(keys))
    identifier = f"io.github.lin037.jot.qa.shortcuts{time.time_ns():x}"
    binary = build_test_app(work, identifier, 1, probe=HERE / "shortcut-menu.js", data=data, query="standalone" if standalone else None,
                            observer=HERE / "shortcut-menu.rs", native_probe=HERE / "shortcut-menu.m")
    with launch(binary) as app:
        if standalone:
            stage(data, app, "independent")
            print("Control+Shift+Space opened a visible, unpinned global note.")
            return
        stage(data, app, "remapped")
    assert json.loads((data / "settings.json").read_text())["local"] == {"settings": "Super+KeyJ"}
    with launch(binary) as app:
        stage(data, app, "restored")
    assert json.loads((data / "settings.json").read_text())["local"] == {"settings": None}
    print("AppKit recording, menu rebind, Carbon conflict rollback, restart and unbinding passed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--standalone", action="store_true")
    options = parser.parse_args()
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET.parent, prefix="jot-native-keys-") as temporary:
        exercise(Path(temporary).resolve(), options.standalone)
