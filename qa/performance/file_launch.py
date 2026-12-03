"""Measure launching Jotiva with no document or opening a 20,000-line Markdown file via macOS."""
import argparse
import json
import math
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile
import time
import uuid

from ..macos.harness import FRAME_OBSERVER, HERE, TARGET, build_test_app
from .interaction import check_limits, seed


def build(work, data):
    identifier = f"io.github.lin037.jot.qa.launch{uuid.uuid4().hex}"
    binary = build_test_app(work, identifier, 1, probe=Path(__file__).with_name("file-launch.js"),
                            observer=FRAME_OBSERVER, data=data, release=True)
    subprocess.run(["xcrun", "clang", "-fobjc-arc", "-Wno-deprecated-declarations", str(HERE / "fixture.m"),
                    "-framework", "AppKit", "-framework", "ApplicationServices", "-framework", "Carbon",
                    "-o", str(work / "fixture")], check=True)
    local = work / "Jotiva"
    shutil.copy2(binary, local)
    return local


def measure(work, binary, document):
    result = work / "main.json"
    result.unlink(missing_ok=True)
    start = time.time_ns() / 1e6
    with subprocess.Popen([binary], env={**os.environ, "JOT_QA_STATE": str(work)}) as app:
        try:
            if document:
                # The process exists before its Apple event endpoint is registered.
                deadline = time.monotonic() + 10
                while True:
                    sent = subprocess.run([work / "fixture", "open-markdown", str(app.pid), document],
                                          capture_output=True, text=True, timeout=5)
                    if sent.returncode == 0:
                        break
                    if app.poll() is not None or time.monotonic() >= deadline:
                        raise RuntimeError(sent.stderr)
                    time.sleep(.01)
            deadline = time.monotonic() + 35
            while time.monotonic() < deadline and app.poll() is None:
                if result.exists():
                    row = json.loads(result.read_text())
                    if "error" in row:
                        raise AssertionError(row)
                    if ("editable" if document else "workspace") in row:
                        return {k: round(v - start, 1) for k, v in row.items()}
                time.sleep(.015)
            raise TimeoutError(f"No verified frame from test process (exit {app.poll()})")
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=10)


def write_document(work):
    document = work / "launch.md"
    lines = ["# Launch benchmark heading", ""]
    for i in range(4999):
        lines.extend([f"## Section {i}", "", f"- [ ] **任务 {i}** with inline `code` and text.", ""])
    lines.extend(["End of launch benchmark", ""])
    assert len(lines) == 20000
    document.write_text("\n".join(lines) + "\n")
    return document


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--warmups", type=int, default=4)
    parser.add_argument("--max-workspace-ms", type=float, help="Maximum median to the visible workspace")
    parser.add_argument("--max-document-heading-ms", type=float, help="Maximum median to the visible heading with 20 records")
    parser.add_argument("--max-library-heading-ms", type=float, help="Maximum median from process to visible heading with 10,000 records")
    scenarios = ["workspace", "document", "library10000"]
    parser.add_argument("--case", choices=scenarios, action="append")
    args = parser.parse_args()
    cases = [case for case in scenarios if not args.case or case in args.case]
    limits = {
        "workspace": ("workspace", args.max_workspace_ms),
        "document": ("heading", args.max_document_heading_ms),
        "library10000": ("heading", args.max_library_heading_ms),
    }
    for case, (_, limit) in limits.items():
        if limit is not None and (case not in cases or not math.isfinite(limit) or limit <= 0):
            parser.error(f"A latency limit for {case} requires that case and a positive finite value")
    if args.runs < 1 or args.warmups < 0:
        parser.error("Invalid sample count")
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET.parent, prefix="file-launch-") as folder:
        work = Path(folder).resolve()
        data, workspace = work / "data", work / "workspace"
        binary = build(work, data)
        document = write_document(work)
        seed(data, workspace, 1, 20)
        result = {"platform": platform.platform(), "bytes": document.stat().st_size, "lines": 20000,
                  "warmups": args.warmups, "cases": {}}
        for case in cases:
            if case == "library10000":
                seed(data, workspace, 22, 10001)
            samples, warmups = [], []
            for i in range(args.warmups + args.runs):
                row = measure(work, binary, None if case == "workspace" else document)
                print(case, i, row, flush=True)
                (warmups if i < args.warmups else samples).append(row)
            result.setdefault("warmupSamples", {})[case] = warmups
            result["cases"][case] = samples
            phases = sorted(set.intersection(*(set(row) for row in samples)))
            print(case, {k: statistics.median(row[k] for row in samples) for k in phases}, flush=True)
            args.output.write_text(json.dumps(result, indent=2) + "\n")
        for case in cases:
            phase, limit = limits[case]
            check_limits(result["cases"][case], {phase: limit})


if __name__ == "__main__":
    main()
