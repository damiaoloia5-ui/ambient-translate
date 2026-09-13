#!/usr/bin/env python3
"""P2 closed-loop smoke: real source -> Core -> CT2 NMT -> guard.

Spawns the ct2-worker and ambient-broker (attach mode), bridges their
stdio, feeds a 20-segment smoke set drawn from the golden corpus, and
verifies:
  1. every segment yields non-empty output,
  2. every protected span original appears byte-exact in the final
     rendered text (Protection Accuracy on this set must be 100%),
  3. outputs contain CJK (actual translation, not echo).

Exit code 0 only when all checks pass. Results are written to
runtime-data/smoke/smoke-results.json (runtime-data, never committed).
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

# 20-segment smoke set: mixed technical + prose + subtitle roles.
SMOKE = [
    "Run npm install before starting the project.",
    "Open Settings and run docker compose up -d.",
    "Full documentation is available at https://docs.example.com/guide.",
    "The configuration lives in /etc/ambient/ambient.conf on the server.",
    "Call getUserById(42) to fetch the record.",
    "The behavior changed in Rust 1.96.0 and later releases.",
    "Verify the checksum 9f2b5c1d0e8a7f6e5d4c3b2a19080716 before extracting.",
    "The service binds to 127.0.0.1 and refuses remote clients.",
    "Send the report to ops@example.com by end of day.",
    "The response took 1,024 ms and returned 42 items.",
    "The classifier scores each span with sigmoid(z) = 1 / (1 + e^{-z}).",
    "Next, run the installer and choose the default options.",
    "I told them we would finish the job before dawn.",
    "The committee will publish its findings in the spring report.",
    "The feature is not available on devices without a hardware encoder.",
    "Never store the recovery phrase in a plain text file.",
    "The archive holds more than three thousand photographs.",
    "The ferry departs every hour on weekdays.",
    "Debug with journalctl -u broker.service and look for ERROR lines.",
    "Pin the image to nginx:1.27-alpine to avoid regressions.",
]


def bridge(reader, writer, name: str) -> threading.Thread:
    def pump():
        total = 0
        try:
            while True:
                data = reader.read1(65536)
                if not data:
                    print(f"[{time.strftime('%H:%M:%S')}] {name}: EOF total={total}b", flush=True)
                    break
                total += len(data)
                writer.write(data)
                writer.flush()
        except Exception as e:
            print(f"{name}: error {e}", flush=True)
        finally:
            try:
                writer.close()
            except Exception:
                pass

    t = threading.Thread(target=pump, daemon=True, name=name)
    t.start()
    return t


def main() -> int:
    if not BROKER.exists():
        print("ambient-broker.exe missing; build it first", file=sys.stderr)
        return 2
    if not (MODEL_CT2 / "model.bin").exists():
        print("ct2 model missing; run tools/model-convert first", file=sys.stderr)
        return 2

    out_path = ROOT / "runtime-data/smoke/smoke-results.json"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    # Write input file.
    inp = ROOT / "runtime-data/smoke/smoke-input.jsonl"
    inp.parent.mkdir(parents=True, exist_ok=True)
    inp.write_text(
        "\n".join(json.dumps({"id": f"s{i}", "text": t}, ensure_ascii=False) for i, t in enumerate(SMOKE)) + "\n",
        encoding="utf-8",
    )


    worker = subprocess.Popen(
        [str(WORKER / "ct2-worker.exe"), str(MODEL_CT2)],
        cwd=str(WORKER),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    broker = subprocess.Popen(
        [
            str(BROKER),
            "--attach-stdio",
            "--hf-model-dir",
            str(MODEL_HF),
            "--input",
            str(ROOT / "runtime-data/smoke/smoke-input.jsonl"),
            "--out",
            str(out_path),
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )

    # Bridge broker<->worker stdio (full duplex).
    bridge(broker.stdout, worker.stdin, "broker->worker")
    bridge(worker.stdout, broker.stdin, "worker->broker")

    try:
        rc = broker.wait(timeout=600)
    except subprocess.TimeoutExpired:
        broker.kill()
        print("broker timed out", file=sys.stderr)
        return 3
    worker.kill()
    worker.wait()

    stderr = broker.stderr.read().decode("utf-8", "replace") if broker.stderr else ""
    if stderr.strip():
        print("broker stderr:", stderr[:2000], file=sys.stderr)
    if rc != 0:
        print(f"broker exit {rc}", file=sys.stderr)
        return 3

    results = json.loads(out_path.read_text(encoding="utf-8"))
    entries = results["results"]

    failures = []
    protected_total = 0
    protected_restored = 0
    for entry in entries:
        text = entry.get("text")
        plan = entry.get("plan")
        rendered = ""
        if plan and plan.get("runs"):
            rendered = "".join(r["text"] for r in plan["runs"])
        has_cjk = any("\u4e00" <= c <= "\u9fff" or "\u3400" <= c <= "\u4dbf" for c in rendered)
        if not rendered.strip():
            failures.append(f"{entry['id']}: empty output")
        elif not has_cjk:
            failures.append(f"{entry['id']}: no CJK in output: {rendered!r}")
        # Protection check: spans detected by the engine must appear
        # byte-exact in the rendered text.
        protected_total += entry.get("detectedSpans", 0)
        for original in entry.get("spanOriginals", []):
            if original in rendered:
                protected_restored += 1
            else:
                failures.append(f"{entry['id']}: protected original {original!r} missing from output: {rendered!r}")

    print(f"segments={len(entries)} protectedSpans={protected_total} fallbacks={sum(1 for e in entries if e.get('usedFallback'))}")
    for entry in entries[:6]:
        plan = entry.get("plan")
        rendered = "".join(r["text"] for r in plan["runs"]) if plan and plan.get("runs") else "<none>"
        print(f"  [{entry['id']}] fb={entry.get('usedFallback')}: {rendered[:80]}")

    if failures:
        print("FAILURES:", *failures, sep="\n  ", file=sys.stderr)
        return 1
    print("smoke: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
