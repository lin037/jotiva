"""Benchmark real desktop operations in an isolated macOS app and verify their results."""
import argparse
import json
import math
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile
import time

from ..macos.harness import PROJECT, TARGET, build_test_app, launch

CASES = ("input", "switch", "source", "save")


def run(work, cases):
    data = work / "data"
    notes = data / "notes"
    notes.mkdir(parents=True)
    workspace = work / "workspace"
    workspace.mkdir()
    archive = work / "archive"
    archive.mkdir()
    (data / "workspace.json").write_text(json.dumps([str(workspace)]))
    (data / "settings.json").write_text(json.dumps({"quick": "Control+Shift+KeyU", "standalone": None}))
    long_text = "\n\n".join(f"第 {i} 段 " + "测试编辑路径。" * 16 for i in range(320))
    for i in range(1, 10002):
        path = (workspace if i <= 1600 else archive) / f"{i:05}.md"
        body = long_text if i in (1, 2, 10000) else f"fixture {i}"
        record = {"id": i, "version": 1, "updated": i // 3, "source": "Jotiva", "markdown": body, "file": str(path)}
        if 201 <= i <= 260:
            record.update(origin=201, source="Bench · 窗口")
        path.write_text(body)
        (notes / f"{i}.json").write_text(json.dumps(record, ensure_ascii=False))
    result = archive / "10001.md"
    binary = build_test_app(work, f"io.github.lin037.jot.qa.perf{time.time_ns():x}", 1,
                            probe=Path(__file__).with_suffix(".js"), query="cases=" + ",".join(cases), data=data)
    with launch(binary) as app:
        deadline = time.monotonic() + 180
        while time.monotonic() < deadline and app.poll() is None:
            content = result.read_text()
            if content.startswith("{"):
                report = json.loads(content)
                if "error" in report:
                    raise RuntimeError(report["error"])
                break
            time.sleep(.1)
        else:
            raise RuntimeError(f"Missing benchmark result, application status {app.poll()}")
    if "input" in cases:
        saved = (workspace / "00001.md").read_text()
        assert saved.count("Ω") == 24 and saved.replace("Ω", "") == long_text
    if "save" in cases:
        assert (archive / "10000.md").read_text() == long_text + "\n23"
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=CASES, action="append")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    cases = list(dict.fromkeys(args.case or CASES))
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET.parent, prefix="desktop-perf-") as folder:
        report = run(Path(folder).resolve(), cases)
    for case in cases:
        samples = [round(value, 3) for value in report[case]]
        report[case] = {"samples_ms": samples, "p50_ms": statistics.median(samples),
                        "p95_ms": sorted(samples)[math.ceil(.95 * len(samples)) - 1]}
    report.update(platform=platform.platform(), revision=subprocess.check_output(
        ["git", "describe", "--always", "--dirty"], cwd=PROJECT, text=True).strip())
    output = json.dumps(report, ensure_ascii=False, indent=2)
    print(output)
    if args.output:
        args.output.write_text(output + "\n")
