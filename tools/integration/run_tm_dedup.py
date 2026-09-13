#!/usr/bin/env python3
"""P2 TM dedup gate: 1000 duplicate segments => exactly 1 provider call.

Runs the real broker+worker bridge with an input of 20 unique texts
repeated to 1000 lines (distinct ids) and asserts providerCalls == 1
plus all 1000 results populated. Also records a coarse latency number
for the batch (documented as a baseline, not a performance claim).
"""
from __future__ import annotations

import json
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORKER = ROOT / "engines/translation/ct2/build/Release"
BROKER = ROOT / "target/debug/ambient-broker.exe"
MODEL_CT2 = ROOT / "runtime-data/models/opus-mt-en-zh-ct2"
MODEL_HF = ROOT / "runtime-data/models/opus-mt-en-zh-hf"

TEXTS = [
    "Run npm install before starting the project.",
    "The museum opens after sunrise.",
    "The ferry departs every hour on weekdays.",
]


def pump(r, w):
    try:
        while True:
            d = r.read1(65536)
            if not d:
                break
            w.write(d)
            w.flush()
    except Exception:
        pass


def main() -> int:
    lines = []
    i = 0
    while len(lines) < 1000:
        lines.append(json.dumps({"id": f"r{i}", "text": TEXTS[i % len(TEXTS)]}, ensure_ascii=False))
        i += 1
    inp = ROOT / "runtime-data/smoke/tm-input.jsonl"
    inp.parent.mkdir(parents=True, exist_ok=True)
    inp.write_text("\n".join(lines) + "\n", encoding="utf-8")
    out = ROOT / "runtime-data/smoke/tm-out.json"

    worker = subprocess.Popen(
        [str(WORKER / "ct2-worker.exe"), str(MODEL_CT2)],
        cwd=str(WORKER),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    t0 = time.time()
    broker = subprocess.Popen(
        [
            str(BROKER),
            "--attach-stdio",
            "--hf-model-dir",
            str(MODEL_HF),
            "--input",
            str(inp),
            "--out",
            str(out),
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    threading.Thread(target=pump, args=(broker.stdout, worker.stdin), daemon=True).start()
    threading.Thread(target=pump, args=(worker.stdout, broker.stdin), daemon=True).start()
    try:
        rc = broker.wait(timeout=300)
    except subprocess.TimeoutExpired:
        broker.kill()
        print("broker TIMEOUT", file=sys.stderr)
        return 3
    elapsed = time.time() - t0
    worker.kill()
    worker.wait()
    if rc != 0:
        print(f"broker exit {rc}: {broker.stderr.read().decode()[:1000]}", file=sys.stderr)
        return 3

    data = json.loads(out.read_text(encoding="utf-8"))
    calls = data["providerCalls"]
    results = data["results"]
    empty = [r["id"] for r in results if not (r.get("plan") and r["plan"].get("runs"))]
    print(f"segments=1000 providerCalls={calls} elapsed={elapsed:.1f}s empty={len(empty)}")
    if calls != 1:
        print(f"FAIL: expected exactly 1 provider call, got {calls}", file=sys.stderr)
        return 1
    if empty:
        print(f"FAIL: {len(empty)} empty results", file=sys.stderr)
        return 1
    print("tm-dedup: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
