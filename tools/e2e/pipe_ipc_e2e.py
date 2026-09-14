#!/usr/bin/env python3
"""P4.2 IPC E2E: spawn broker --serve-pipe, connect as a pipe client,
hello -> translate -> health -> cancel lifecycle over the real named
pipe with the real embedded model. Verifies the WPF-facing contract."""
from __future__ import annotations

import json
import struct
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BROKER = ROOT / "target/debug/ambient-broker.exe"
OUT = ROOT / "runtime-data/smoke/pipe-e2e.json"

PIPE_NAME = "ambient-translate-broker-e2e"


def open_pipe(name: str, timeout_s: float = 10.0):
    import ctypes
    import ctypes.wintypes as wt
    import win32file  # type: ignore[import-untyped]
    import win32pipe  # type: ignore[import-untyped]

    deadline = time.time() + timeout_s
    full = f"\\\\.\\pipe\\{name}"
    while time.time() < deadline:
        try:
            handle = win32file.CreateFileW(
                full,
                win32file.GENERIC_READ | win32file.GENERIC_WRITE,
                0,
                None,
                win32file.OPEN_EXISTING,
                0,
                None,
            )
            return handle
        except Exception:
            time.sleep(0.1)
    raise TimeoutError(f"pipe {name} not available")


def send(handle, msg):
    data = json.dumps(msg).encode("utf-8")
    import win32file
    win32file.WriteFile(handle, struct.pack("<I", len(data)) + data)


def recv(handle):
    import win32file
    (hr, header) = win32file.ReadFile(handle, 4)
    (ln,) = struct.unpack("<I", header)
    (hr, body) = win32file.ReadFile(handle, ln)
    return json.loads(body)


def main() -> int:
    if not BROKER.exists():
        print("broker not built", file=sys.stderr)
        return 2

    proc = subprocess.Popen(
        [str(BROKER), "--serve-pipe", PIPE_NAME],
        cwd=str(ROOT / "target/debug"),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    try:
        handle = open_pipe(PIPE_NAME)
        send(handle, {"type": "hello", "schemaMajor": 1, "requestId": "h1"})
        caps = recv(handle)
        assert caps["type"] == "capabilities", caps
        assert caps["providerId"] == "ct2-opus-en-zh"
        print("hello ok:", caps["providerId"], caps["modelRevision"])

        send(handle, {
            "type": "translate", "schemaMajor": 1, "requestId": "t1",
            "sessionId": "wpf", "documentEpoch": 1, "deadlineMonoMs": 60000,
            "segments": [
                {"id": "w1", "text": "Run npm install before starting the project."},
                {"id": "w2", "text": "The committee will publish its findings in the spring."},
            ],
        })
        reply = recv(handle)
        assert reply["type"] == "result", reply
        results = reply["results"]
        assert len(results) == 2, results
        joined = json.dumps(results, ensure_ascii=False)
        assert "npm install" in joined, "protected span missing"
        print("translate ok, protected span intact")

        send(handle, {"type": "health", "requestId": "hp1"})
        health = recv(handle)
        assert health["ok"], health
        print("health ok, workerState:", health.get("workerState"))

        send(handle, {"type": "cancel", "schemaMajor": 1, "requestId": "c1", "sessionId": "wpf"})
        cancelled = recv(handle)
        assert cancelled["type"] == "cancelled", cancelled
        print("cancel ok")

        OUT.parent.mkdir(parents=True, exist_ok=True)
        OUT.write_text(json.dumps({
            "capabilities": caps,
            "results": results,
            "health": health,
        }, ensure_ascii=False, indent=2))
        print("pipe-e2e: PASS")
        return 0
    finally:
        proc.kill()
        proc.wait()


if __name__ == "__main__":
    sys.exit(main())
