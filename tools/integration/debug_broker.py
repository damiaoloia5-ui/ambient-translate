"""Diagnose the broker<->worker bridge (fake or real worker).

Usage: python tools/integration/debug_broker.py [--real]
"""
import json
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def pump(r, w, name):
    total = 0
    try:
        while True:
            d = r.read1(65536)
            if not d:
                print(f"[{time.strftime('%H:%M:%S')}] {name}: EOF (total {total}b)")
                break
            total += len(d)
            w.write(d)
            w.flush()
    except Exception as e:
        print(f"{name}: {e}")


def main() -> int:
    real = "--real" in sys.argv
    if real:
        worker = subprocess.Popen(
            [
                str(ROOT / "engines/translation/ct2/build/Release/ct2-worker.exe"),
                str(ROOT / "runtime-data/models/opus-mt-en-zh-ct2"),
            ],
            cwd=str(ROOT / "engines/translation/ct2/build/Release"),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
    else:
        worker = subprocess.Popen(
            [sys.executable, str(ROOT / "tools/integration/fake_worker.py")],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
        )
    inp = ROOT / "runtime-data/smoke/debug-input.jsonl"
    inp.parent.mkdir(parents=True, exist_ok=True)
    count = 1
    for a in sys.argv:
        if a.startswith("--count="):
            count = int(a.split("=")[1])
    smoke_file = ROOT / "runtime-data/smoke/smoke-input.jsonl"
    if smoke_file.exists():
        texts = [json.loads(l)["text"] for l in smoke_file.read_text(encoding="utf-8").splitlines()]
    else:
        texts = [
            "Run npm install before starting the project.",
            "Open Settings and run docker compose up -d.",
            "The response took 1,024 ms and returned 42 items.",
            "The classifier scores each span with sigmoid(z) = 1 / (1 + e^{-z}).",
        ]
    texts = texts[:count]
    inp.write_text(
        "\n".join(
            json.dumps({"id": f"s{i}", "text": t}, ensure_ascii=False) for i, t in enumerate(texts)
        )
        + "\n",
        encoding="utf-8",
    )
    print(f"input segments: {len(texts)}")
    out = ROOT / "runtime-data/smoke/debug-out.json"
    t0 = time.time()
    broker = subprocess.Popen(
        [
            str(ROOT / "target/debug/ambient-broker.exe"),
            "--attach-stdio",
            "--hf-model-dir",
            str(ROOT / "runtime-data/models/opus-mt-en-zh-hf"),
            "--input",
            str(inp),
            "--out",
            str(out),
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    print(f"[{time.strftime('%H:%M:%S')}] spawned; real={real}")
    threading.Thread(target=pump, args=(broker.stdout, worker.stdin, "b->w"), daemon=True).start()
    threading.Thread(target=pump, args=(worker.stdout, broker.stdin, "w->b"), daemon=True).start()
    try:
        rc = broker.wait(timeout=180)
        print(f"[{time.strftime('%H:%M:%S')}] broker rc={rc} in {time.time()-t0:.1f}s")
    except subprocess.TimeoutExpired:
        broker.kill()
        print(f"[{time.strftime('%H:%M:%S')}] broker TIMEOUT after {time.time()-t0:.1f}s; worker alive={worker.poll() is None}")
    err = broker.stderr.read().decode("utf-8", "replace")
    print("stderr:", err[:2000])
    try:
        print(out.read_text(encoding="utf-8")[:1200])
    except Exception as e:
        print("no out file:", e)
    worker.kill()
    worker.wait()
    return 0


if __name__ == "__main__":
    sys.exit(main())
