"""Check actual WebKit edits, filesystem conflicts and recovery across two Jotiva processes."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import tempfile
from threading import Thread
import time

from .harness import TARGET, build_test_app, launch, stage


class ImageUpload(BaseHTTPRequestHandler):
    def do_POST(self):
        self.server.uploads.append(("POST", self.path, self.rfile.read(int(self.headers["Content-Length"]))))
        result = json.dumps({"url": f"http://127.0.0.1:{self.server.server_port}/fixture.png"}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(result)))
        self.end_headers()
        self.wfile.write(result)

    def do_PUT(self):
        self.server.uploads.append(("PUT", self.path, self.rfile.read(int(self.headers["Content-Length"]))))
        self.send_response(201)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_GET(self):
        body = next((body for method, path, body in reversed(self.server.uploads)
                     if (method == "POST" and self.path == "/fixture.png") or (method == "PUT" and self.path == path)), None)
        if body is None:
            self.send_error(404)
            return
        start = body.index(b"\x89PNG")
        end = body.index(b"IEND", start) + 8
        self.send_response(200)
        self.send_header("Content-Type", "image/png")
        self.end_headers()
        self.wfile.write(body[start:end])

    def log_message(self, *_):
        pass


def exercise(work, server):
    data = work / "data"
    data.mkdir()
    root = work / "workspace"
    root.mkdir()
    archive = root / "archive"
    archive.mkdir()
    blog = root / "blog"
    (blog / "posts").mkdir(parents=True)
    (blog / "posts/entry.md").write_text("Blog image rule fixture")
    (archive / "review.md").write_text("Archive image rule fixture")
    (root / "images.md").write_text("\n\nPhoto fixture")
    disk = root / "meeting.md"
    disk.write_text("original-file")
    removable = root / "removable.md"
    removable.write_text("offline snapshot")
    persisted = data / "notes/inbox/已保存测试.md"
    persisted.parent.mkdir(parents=True)
    persisted_markdown = "# 持久化测试笔记\n\n重启应用后继续读取。"
    persisted.write_text(persisted_markdown)
    persisted_record = persisted.parent.parent / "42.json"
    persisted_record.write_text(json.dumps({
        "id": 42, "name": persisted.name, "source": "Jot", "markdown": persisted_markdown,
        "version": 5, "updated": 1, "location": {"folder": None, "path": str(persisted)},
    }))
    (data / "workspace.json").write_text(json.dumps([str(root)]))
    (data / "settings.json").write_text(json.dumps({"quick":"Control+Shift+KeyU", "search":None, "dock":None}))
    filing_settings = data / "filing.json"
    existing_filing = b'{"enabled":false,"endpoint":"","addressKind":"base","model":"jev-latest"}'
    filing_settings.write_bytes(existing_filing)
    shared = work / "shared-images"
    shared.mkdir()
    (data / "images.json").write_text(json.dumps({
        "config": {"defaultMode": "fixed", "directory": str(shared.resolve()), "rules": [
            {"path": str(root.resolve()), "mode": "relative", "subfolder": "notes/media"},
            {"path": str(archive.resolve()), "mode": "http"},
        ], "endpoint": f"http://127.0.0.1:{server.server_port}/upload"}, "directories": [str(shared.resolve())],
    }))
    identifier = f"io.github.lin037.jot.qa.storage{time.time_ns():x}"
    binary = build_test_app(work, identifier, 1, query="storage=1", data=data)
    with launch(binary) as app:
        opened = stage(data, app, "storage-open")
        assert Path(opened["path"]).samefile(disk) and "edited-in-Jot" in disk.read_text()
        assert (shared / "inbox.png").is_file()
        assert (root / "notes/media/粘贴 1.png").read_bytes() == (root / "access/粘贴 1.png").read_bytes()
        image_settings = json.loads((data / "images.json").read_text())
        assert str(root.resolve() / "access") in image_settings["directories"]
        assert any(rule["path"] == str(blog.resolve()) and rule["directory"] == "${ruleDir}/../access"
                   for rule in image_settings["config"]["rules"])
        assert sorted(profile["method"] for profile in image_settings["config"]["uploads"]) == ["multipart", "put"]
        assert "endpoint" not in image_settings["config"]
        stage(data, app, "conflict-edit")
        disk.write_text("preserve-this-disk-version")
        uploaded = stage(data, app, "storage-archive")
        original = Path(uploaded["path"])
        assert original.parent.samefile(data / "notes/inbox")
        assert f"http://127.0.0.1:{server.server_port}/fixture.png" in (archive / "review.md").read_text()
        assert len(server.uploads) == 2
        method, route, body = server.uploads[0]
        assert method == "POST" and route == "/upload" and b'name="file"' in body and b'\x89PNG\r\n\x1a\n' in body
        method, route, body = server.uploads[1]
        assert method == "PUT" and route.startswith("/objects/") and body.startswith(b'\x89PNG\r\n\x1a\n')
        assert uploaded["putLink"] == f"http://127.0.0.1:{server.server_port}{route}"
        (archive / "review.md").unlink()
        archive.rmdir()
        stage(data, app, "storage-saved")
        removable.unlink()
        stage(data, app, "storage-missing")
    with launch(binary) as app:
        recovered = stage(data, app, "storage-reopened")
    assert set(recovered) == {"original", "copy", "external", "offline"}
    for item in recovered.values():
        assert Path(item["path"]).read_text() == item["markdown"]
    copy = Path(recovered["copy"]["path"])
    assert copy.parent.samefile(original.parent) and not copy.samefile(original)
    assert "keep-this-local-edit" in copy.read_text() and "edited-in-Jot" in copy.read_text()
    assert Path(recovered["original"]["path"]).samefile(original)
    assert original.read_text() == "归档失败后保留的正文"
    assert Path(recovered["external"]["path"]).samefile(disk)
    assert disk.read_text() == "preserve-this-disk-version"
    assert not removable.exists()
    assert Path(recovered["offline"]["path"]).parent.samefile(original.parent)
    assert recovered["offline"]["markdown"] == "offline snapshot"
    migrated = json.loads(persisted_record.read_bytes())
    assert persisted.read_text() == persisted_markdown
    assert migrated["id"] == 42 and migrated["version"] == 5 and migrated["markdown"] == "" and "diskHash" in migrated
    assert filing_settings.read_bytes() == existing_filing
    print("Passed settings centering, folder-specific image routing, native screenshot paste, file preview after restart, persisted storage and conflict recovery.")


if __name__ == "__main__":
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET.parent, prefix="jot-native-storage-") as temporary, HTTPServer(("127.0.0.1", 0), ImageUpload) as server:
        server.uploads = []
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            exercise(Path(temporary).resolve(), server)
        finally:
            server.shutdown()
