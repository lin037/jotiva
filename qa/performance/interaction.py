"""Measure a fresh process, the first visible workspace/document and queued tab navigation."""
import argparse
import json
import math
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile
import time

from ..macos.harness import FRAME_OBSERVER, TARGET, build_test_app


def seed(data, workspace, first, last):
    notes = data / "notes"
    notes.mkdir(parents=True, exist_ok=True)
    workspace.mkdir(exist_ok=True)
    files = data / "files"
    files.mkdir(exist_ok=True)
    (data / "workspace.json").write_text(json.dumps([str(workspace)]))
    (data / "settings.json").write_text(json.dumps({"quick": "Control+Shift+KeyU", "standalone": None}))
    for i in range(first, last + 1):
        folder = workspace if i <= 20 else files
        path = folder / f"{i:05}.md"
        body = f"# Document {i}\n\n" + (("第一段内容。 " * 12 + "\n\n") * (320 if i <= 20 else 6))
        path.write_text(body)
        record = {"id": i, "version": 1, "updated": i, "source": "Jotiva", "markdown": body, "file": str(path)}
        (notes / f"{i}.json").write_text(json.dumps(record, ensure_ascii=False))


def window_sample(work):
    paths = [work / "main.json", work / "settings.json", *work.glob("quick-*.json")]
    result = {}
    for path in paths:
        if path.exists():
            result.update(json.loads(path.read_text()))
            if "error" in result:
                raise RuntimeError(result["error"])
    if not {"workspace", "settingsReady", "noteReady"} <= result.keys():
        return None
    for name in ("settings", "note"):
        request = result.pop(name + "Request")
        navigation = result.pop(name + "Navigation")
        ready = result.pop(name + "Ready")
        result[name + "ToNavigation"] = navigation - request
        result[name + "ToInteractive"] = ready - request
        if not request <= navigation <= ready:
            raise RuntimeError(f"Invalid {name} clock order: {request}, {navigation}, {ready}")
    return result


def measure(binary, work, windows=False):
    frame = work / "main.json"
    frame.unlink(missing_ok=True)
    if windows:
        for path in [work / "settings.json", *work.glob("quick-*.json")]:
            path.unlink(missing_ok=True)
    start = time.time_ns() / 1e6
    with subprocess.Popen([binary], env={**os.environ, "JOT_QA_STATE": str(work)}) as app:
        try:
            deadline = time.monotonic() + 60
            result = None
            while app.poll() is None and time.monotonic() < deadline:
                if windows:
                    result = window_sample(work)
                elif frame.exists():
                    result = json.loads(frame.read_text())
                if result is not None:
                    break
                time.sleep(.025)
            if result is None:
                raise RuntimeError(f"No result from desktop, exit code {app.poll()}, frames {list(work.glob('*.json'))}")
            if "error" in result:
                raise RuntimeError(result["error"])
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=10)
    for phase in ("navigation", "workspace", "firstDocument"):
        if phase in result:
            result[phase] -= start
    result = {name: round(value, 1) for name, value in result.items()}
    return result


def check_limits(rows, limits):
    for name, limit in limits.items():
        if limit is None:
            continue
        elapsed = statistics.median(row[name] for row in rows)
        if elapsed > limit:
            raise AssertionError(f"{name} median {elapsed:.1f} ms exceeds {limit:g} ms")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=["launch", "burst", "render", "windows"], action="append")
    parser.add_argument("--runs", type=int, default=6)
    parser.add_argument("--release", action="store_true", help="Use the desktop release compiler profile")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--max-workspace-ms", type=float, help="Upper bound for median process-to-workspace time on the largest fixture")
    parser.add_argument("--max-last-tab-ms", type=float, help="Upper bound for median last-click latency in the burst workload")
    options = parser.parse_args()
    if options.runs < 1:
        parser.error("--runs must be positive")
    if any(not math.isfinite(limit) or limit <= 0 for limit in (options.max_workspace_ms, options.max_last_tab_ms) if limit is not None):
        parser.error("median time limits must be finite and positive")
    cases = list(dict.fromkeys(options.case or ["launch", "burst", "render"]))
    windows = "windows" in cases
    if windows and len(cases) > 1:
        parser.error("Run the windows case separately because it moves focus between WebViews")
    if options.max_last_tab_ms is not None and "burst" not in cases:
        parser.error("--max-last-tab-ms requires the burst workload")
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET.parent, prefix="interaction-") as directory:
        work = Path(directory).resolve()
        data, workspace = work / "data", work / "workspace"
        binary = build_test_app(work, f"io.github.lin037.jot.qa.interaction{time.time_ns():x}", 1,
                                probe=Path(__file__).with_name("windows.js" if windows else "interaction.js"), query="cases=" + ",".join(cases),
                                observer=FRAME_OBSERVER, data=data, release=options.release)
        samples = {}
        workspace.mkdir()
        if "render" in cases:
            paragraph = "中文排版与 emoji 👩‍💻，保留 **重点** 和 `代码`。" * 5
            path = workspace / "stress.md"
            body = "# 绘制起点\n\n" + "\n\n".join(
                f"## 段落 {i}\n\n- [ ] {paragraph}" for i in range(2000)) + "\n\n绘制终点"
            path.write_text(body)
            (data / "notes").mkdir(parents=True)
            (data / "notes/10001.json").write_text(json.dumps({
                "id": 10001, "version": 1, "updated": 1, "source": "Jotiva", "markdown": body, "file": str(path)
            }, ensure_ascii=False))
        previous = 0
        for size in ([20, 10000] if "launch" in cases else [20]):
            seed(data, workspace, previous + 1, size)
            samples[str(size)] = []
            for _ in range(options.runs):
                sample = measure(binary, work, windows)
                samples[str(size)].append(sample)
                print(size, sample, flush=True)
            previous = size
    report = {"platform": platform.platform(), "profile": "release" if options.release else "debug",
              "cases": cases, "samples": samples}
    for size, rows in samples.items():
        print(size, {key: statistics.median(row[key] for row in rows) for key in rows[0]}, flush=True)
    if options.output:
        options.output.write_text(json.dumps(report, indent=2) + "\n")
    check_limits(samples[str(max(map(int, samples)))], {"workspace": options.max_workspace_ms, "afterLast": options.max_last_tab_ms})
