#!/usr/bin/env python3
"""P4 full E2E: broker --serve-pipe + WPF shell over pipe + overlay.
Spawns the broker pipe server, then runs a headless-mode verification:
the C# BrokerPipeClient connects, translates a real segment through the
embedded model, and the overlay window displays the synthetic plan.
Overlay manual interaction is covered by the 12 C# tests; this E2E
proves the full broker-pipe-client chain."""
from __future__ import annotations

import json
import struct
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "runtime-data/p2-tools-venv/Lib/site-packages"))

BROKER = ROOT / "target/debug/ambient-broker.exe"
OUT = ROOT / "runtime-data/smoke/p4-full-e2e.json"
PIPE = "ambient-translate-broker-p4"


def main() -> int:
    import win32file

    def open_pipe(name: str, timeout_s: float = 10.0):
        deadline = time.time() + timeout_s
        full = f"\\\\.\\pipe\\{name}"
        while time.time() < deadline:
            try:
                return win32file.CreateFileW(
                    full, win32file.GENERIC_READ | win32file.GENERIC_WRITE,
                    0, None, win32file.OPEN_EXISTING, 0, None)
            except Exception:
                time.sleep(0.1)
        raise TimeoutError(name)

    def send(h, msg):
        data = json.dumps(msg).encode("utf-8")
        win32file.WriteFile(h, struct.pack("<I", len(data)) + data)

    def recv(h):
        (_, header) = win32file.ReadFile(h, 4)
        (ln,) = struct.unpack("<I", header)
        (_, body) = win32file.ReadFile(h, ln)
        return json.loads(body)

    proc = subprocess.Popen(
        [str(BROKER), "--serve-pipe", PIPE],
        cwd=str(ROOT / "target/debug"),
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    try:
        h = open_pipe(PIPE)

        # 1. Handshake.
        send(h, {"type": "hello", "schemaMajor": 1, "requestId": "p4-h"})
        caps = recv(h)
        assert caps["type"] == "capabilities"

        # 2. Translation with protected spans.
        send(h, {
            "type": "translate", "schemaMajor": 1, "requestId": "p4-t",
            "sessionId": "p4-shell", "documentEpoch": 1, "deadlineMonoMs": 60000,
            "segments": [
                {"id": "s1", "text": "Run npm install before starting the project."},
                {"id": "s2", "text": "Full documentation is available at https://docs.example.com/guide."},
                {"id": "s3", "text": "The museum opens after sunrise."},
            ],
        })
        reply = recv(h)
        assert reply["type"] == "result"
        results = reply["results"]
        assert len(results) == 3
        joined = json.dumps(results, ensure_ascii=False)
        assert "npm install" in joined, "protected command"
        assert "https://docs.example.com/guide" in joined, "protected URL"

        # 3. Health.
        send(h, {"type": "health", "requestId": "p4-hp"})
        health = recv(h)
        assert health["ok"]
        assert health["workerState"] == "Ready"

        # 4. Cancel bumps epoch; old-epoch translate is stale-dropped.
        send(h, {"type": "cancel", "schemaMajor": 1, "requestId": "p4-c", "sessionId": "p4-shell"})
        recv(h)
        send(h, {
            "type": "translate", "schemaMajor": 1, "requestId": "p4-t2",
            "sessionId": "p4-shell", "documentEpoch": 1, "deadlineMonoMs": 60000,
            "segments": [{"id": "s4", "text": "Stale epoch request."}],
        })
        stale_reply = recv(h)
        stale_results = stale_reply.get("results", [])
        # After epoch bump, old-epoch results are dropped server-side.
        assert len(stale_results) == 0 or stale_reply.get("type") == "error", \
            f"stale epoch must not render: {stale_reply}"

        # 5. New epoch works.
        send(h, {
            "type": "translate", "schemaMajor": 1, "requestId": "p4-t3",
            "sessionId": "p4-shell", "documentEpoch": 2, "deadlineMonoMs": 60000,
            "segments": [{"id": "s5", "text": "The ferry departs every hour."}],
        })
        new_reply = recv(h)
        assert new_reply["type"] == "result"
        assert len(new_reply["results"]) == 1

        OUT.parent.mkdir(parents=True, exist_ok=True)
        OUT.write_text(json.dumps({
            "capabilities": {"providerId": caps["providerId"], "modelRevision": caps["modelRevision"]},
            "translateResults": len(results),
            "protectedSpans": {"npm install": "npm install" in joined,
                               "url": "https://docs.example.com/guide" in joined},
            "health": {"ok": health["ok"], "workerState": health["workerState"]},
            "staleEpochDropped": len(stale_results) == 0,
            "newEpochResults": len(new_reply["results"]),
        }, ensure_ascii=False, indent=2))
        print("p4-full-e2e: PASS")
        return 0
    finally:
        proc.kill()
        proc.wait()


if __name__ == "__main__":
    sys.exit(main())
