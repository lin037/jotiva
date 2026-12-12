"""Exercise external folder drops, file imports and disk revisions in an isolated macOS app."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from .harness import HERE, TARGET, build_test_app, launch, stage


def exercise(work):
    data = work / "data"
    data.mkdir()
    workspace = work / "workspace"
    for name in ("archive", "nested"):
        (workspace / name).mkdir(parents=True)
    (data / "workspace.json").write_text(json.dumps([str(workspace)]))
    (data / "folders.json").write_text(json.dumps([{"id": 1, "name": "归档", "description": "", "path": str(workspace / "archive")}]))
    source = work / "外部文件.md"
    contents = b"copied contents\r\n"
    source.write_bytes(contents)
    folder = work / "外部文件夹"
    folder.mkdir()
    (folder / "nested.md").write_bytes(contents)
    board = f"io.github.lin037.jot.qa.import{time.time_ns():x}"
    app = build_test_app(work, board, 1, query="folder-import", data=data, pasteboard=board)
    for fixture in ("file-drag", "fixture"):
        subprocess.run(["xcrun", "clang", "-fobjc-arc", "-Wno-deprecated-declarations", HERE / (fixture + ".m"),
                        "-framework", "AppKit", "-framework", "ApplicationServices", "-framework", "Carbon",
                        "-o", work / fixture], check=True)
    clipboard = [work / "file-drag", "--pasteboard", board]
    subprocess.run([*clipboard, source], check=True)
    try:
        with launch(app) as process:
            for name in ("nested", "archive"):
                point = stage(data, process, "drop-" + name)
                subprocess.run([work / "file-drag", str(point["x"]), str(point["y"]), source], check=True, timeout=8)
                stage(data, process, "paste-" + name)
                subprocess.run([work / "fixture", "paste", str(process.pid)], check=True, timeout=5)
            point = stage(data, process, "drop-workspace-root")
            subprocess.run([work / "file-drag", str(point["x"]), str(point["y"]), folder], check=True, timeout=8)
            stage(data, process, "imports-complete")
            active = workspace / "archive" / "外部文件 (2).md"
            active.write_text("updated in place")
            stage(data, process, "disk-write-visible")
            for revision in (1, 2):
                replacement = active.with_suffix(".tmp")
                replacement.write_text(f"atomic version {revision}")
                os.replace(replacement, active)
                stage(data, process, f"disk-replace-{revision}-visible")
            assert active.read_text() == "atomic version 2"
        assert json.loads((data / "workspace.json").read_bytes()) == [str(workspace), str(folder)]
        assert (folder / "nested.md").read_bytes() == contents
        for name in ("nested", "archive"):
            directory = workspace / name
            assert sorted(p.name for p in directory.iterdir()) == ["外部文件 (2).md", source.name]
            assert (directory / source.name).read_bytes() == contents
            if name == "nested":
                assert (directory / "外部文件 (2).md").read_bytes() == contents
        assert all(json.loads(note.read_bytes()).get("file") != str(source) for note in (data / "notes").glob("[0-9]*.json"))
        assert source.read_bytes() == contents
        print("Native directory drop registered the original root. File drops and Cmd+V opened four distinct copies.")
        print("The open document followed an in-place edit and two atomic replacements without refocusing.")
    finally:
        subprocess.run(clipboard, check=True)


if __name__ == "__main__":
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET.parent, prefix="jot-folder-import-") as temporary:
        exercise(Path(temporary).resolve())
