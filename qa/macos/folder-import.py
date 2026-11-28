"""Drop and paste a real file into workspace and archive folders in an isolated macOS app."""
import json
from pathlib import Path
import subprocess
import tempfile
import time

from run import HERE, TARGET, build_test_app
from storage import launch, stage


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
            stage(data, process, "imports-complete")
        for name in ("nested", "archive"):
            directory = workspace / name
            assert sorted(p.name for p in directory.iterdir()) == ["外部文件 (2).md", source.name]
            assert all(p.read_bytes() == contents for p in directory.iterdir())
        assert all(json.loads(note.read_bytes()).get("file") != str(source) for note in (data / "notes").glob("[0-9]*.json"))
        assert source.read_bytes() == contents
        print("Workspace and archive folder drops and Cmd+V opened four distinct copies and preserved the source.")
    finally:
        subprocess.run(clipboard, check=True)


if __name__ == "__main__":
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET.parent, prefix="jot-folder-import-") as temporary:
        exercise(Path(temporary).resolve())
