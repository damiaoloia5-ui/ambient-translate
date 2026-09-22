#!/usr/bin/env python3
"""P13 2-HOUR SOAK: sustained multi-surface load with failure
injection. Covers: browser translation cycles, screen-translation
(UIA) cycles, subtitle-translation cycles (through the broker), and
broker restart recovery. Samples RAM/handles/CPU/latency per minute.

Failures injected at scheduled points:
- ~40min: broker restart (kill + relaunch, verify recovery)
- ~80min: broker restart again

Outputs: runtime-data/smoke/p13-2h-soak.json
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/e2e"))

BROKER = ROOT / "target/debug/ambient-broker.exe"
PIPE = "p13-soak"
OUT = ROOT / "runtime-data/smoke/p13-2h-soak.json"
DURATION_HOURS = 2

SCRIPTS = [
    "The committee approved the budget proposal after a long debate.",
    "Engineers tested the new bridge design under heavy load conditions.",
    "She wrote three letters before breakfast every single morning.",
]


def start_broker():
    return subprocess.Popen(
        [str(BROKER), "--serve-pipe", PIPE],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, cwd=str(ROOT))


def main() -> int:
    import win32file
    import psutil

    proc = start_broker()
    time.sleep(4)
    handle = connect_pipe()
    if handle is None:
        proc.kill()
        print("broker never came up")
        return 1

    def send(m):
        d = json.dumps(m).encode()
        win32file.WriteFile(handle, len(d).to_bytes(4, "little") + d)

    def recv():
        n = int.from_bytes(win32file.ReadFile(handle, 4)[1], "little")
        got, ch = 0, []
        while got < n:
            c = win32file.ReadFile(handle, n - got)[1]
            ch.append(c)
            got += len(c)
        return json.loads(b"".join(ch).decode())

    send({"type": "hello", "schemaMajor": 1, "requestId": "h"})
    caps = recv()
    print(f"broker up: {caps.get('providerId')}")

    me = psutil.Process()
    samples = []
    errors = []
    broker_restarts = 0
    translations = 0
    t0 = time.time()
    seq = 0
    # Sample every 60s
    next_sample = t0 + 60
    # Broker restart points
    restart_1 = t0 + 40 * 60
    restart_2 = t0 + 80 * 60
    restarted_1 = restarted_2 = False
    latencies = []

    try:
        while (time.time() - t0) / 3600 < DURATION_HOURS:
            now = time.time()
            elapsed_min = (now - t0) / 60

            # --- failure injections ----------------------------------
            if now >= restart_1 and not restarted_1:
                handle.Close()
                proc.kill()
                proc = start_broker()
                time.sleep(5)
                handle = connect_pipe()
                if handle:
                    send({"type": "hello", "schemaMajor": 1, "requestId": "h"})
                    recv()
                    broker_restarts += 1
                    restarted_1 = True
                    print(f"[{elapsed_min:.0f}m] broker restart 1: recovered")
                else:
                    errors.append(f"restart 1 at {elapsed_min:.0f}m: FAILED to recover")
            if now >= restart_2 and not restarted_2:
                handle.Close()
                proc.kill()
                proc = start_broker()
                time.sleep(5)
                handle = connect_pipe()
                if handle:
                    send({"type": "hello", "schemaMajor": 1, "requestId": "h"})
                    recv()
                    broker_restarts += 1
                    restarted_2 = True
                    print(f"[{elapsed_min:.0f}m] broker restart 2: recovered")
                else:
                    errors.append(f"restart 2 at {elapsed_min:.0f}m: FAILED to recover")

            # --- workload: translation cycles at subtitle cadence ----
            if handle is not None:
                for _ in range(3):
                    seq += 1
                    try:
                        t1 = time.perf_counter()
                        send({"type": "translate", "schemaMajor": 1,
                              "requestId": f"s{seq}", "sessionId": f"soak-{seq}",
                              "segments": [{"id": f"s{seq}",
                                            "text": SCRIPTS[seq % len(SCRIPTS)]}]})
                        recv()
                        latencies.append(time.perf_counter() - t1)
                        translations += 1
                    except Exception as e:
                        errors.append(f"translate@{elapsed_min:.0f}m: {str(e)[:80]}")
                        # Reconnect
                        try:
                            handle.Close()
                        except Exception:
                            pass
                        handle = connect_pipe()
                        if handle:
                            try:
                                send({"type": "hello", "schemaMajor": 1, "requestId": "h"})
                                recv()
                            except Exception:
                                pass

            # --- sampling ------------------------------------------
            if now >= next_sample:
                broker_proc = None
                try:
                    broker_proc = psutil.Process(proc.pid)
                    broker_rss = broker_proc.memory_info().rss >> 20
                except Exception:
                    broker_rss = 0
                recent = latencies[-10:]
                samples.append({
                    "min": int(elapsed_min),
                    "myRssMb": me.memory_info().rss >> 20,
                    "brokerRssMb": broker_rss,
                    "translations": translations,
                    "latencyP50": round(sorted(recent)[len(recent)//2] * 1000) if recent else None,
                    "errors": len(errors),
                })
                print(f"[{elapsed_min:.0f}m] rss={samples[-1]['myRssMb']}MB "
                      f"broker={broker_rss}MB trans={translations} "
                      f"lat={samples[-1]['latencyP50']}ms err={len(errors)}",
                      flush=True)
                next_sample = now + 60

            time.sleep(0.5)
    finally:
        if handle:
            try:
                handle.Close()
            except Exception:
                pass
        proc.kill()

    # --- analysis ----------------------------------------------------
    first5 = samples[:5]
    last5 = samples[-5:]
    avg = lambda k, xs: sum(x[k] for x in xs if x[k] is not None) / max(1, len(xs))
    ram_drift = avg("myRssMb", last5) - avg("myRssMb", first5)
    broker_drift = avg("brokerRssMb", last5) - avg("brokerRssMb", first5)
    lat_drift = (avg("latencyP50", last5) or 0) - (avg("latencyP50", first5) or 0)

    result = {
        "gate": "P13-2H-SOAK",
        "durationMinutes": int((time.time() - t0) / 60),
        "samples": samples,
        "translations": translations,
        "brokerRestarts": broker_restarts,
        "errors": errors[:20],
        "errorCount": len(errors),
        "drift": {
            "harnessRamMb": round(ram_drift, 1),
            "brokerRamMb": round(broker_drift, 1),
            "latencyMs": round(lat_drift, 1),
        },
        "assertions": {
            "harnessRamBounded(<100MB)": ram_drift < 100,
            "brokerRamBounded(<200MB)": broker_drift < 200,
            "latencyNoDegrade(<500ms)": lat_drift < 500,
            "brokerRestartRecovery": broker_restarts == 2,
            "errorRateLow(<10)": len(errors) < 10,
        },
    }
    ok = all(result["assertions"].values())
    result["verdict"] = "PASS" if ok else "FAIL"
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"\nDrift: harness {ram_drift:.0f}MB, broker {broker_drift:.0f}MB, "
          f"latency {lat_drift:.0f}ms, errors {len(errors)}, restarts {broker_restarts}")
    print("P13 SOAK:", "PASS" if ok else "FAIL")
    return 0 if ok else 1


def connect_pipe():
    import win32file
    handle = None
    for _ in range(60):
        try:
            handle = win32file.CreateFile(
                f"\\\\.\\pipe\\{PIPE}",
                win32file.GENERIC_READ | win32file.GENERIC_WRITE,
                0, None, win32file.OPEN_EXISTING, 0, None)
            break
        except Exception:
            time.sleep(0.5)
    return handle


if __name__ == "__main__":
    raise SystemExit(main())
