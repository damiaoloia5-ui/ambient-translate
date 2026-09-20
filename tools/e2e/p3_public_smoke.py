#!/usr/bin/env python3
"""P3-FULL public-site smoke driver: registers the native host, runs the
smoke worker on real public sites, records evidence, cleans up."""
from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DIST = ROOT / "extensions/browser-extension/dist"
WORKER = Path(__file__).resolve().parent / "p3_public_smoke.cjs"
OUT = ROOT / "runtime-data/smoke/p3-public-smoke.json"
HOST_NAME = "com.ambient_translate"
BROKER = ROOT / "target/debug/ambient-broker.exe"
EXT_ID = "ofdmhancpeihccecdghdfmaepkkhgcoh"  # path-derived, stable for this dist dir

SITES = [
    {"url": "https://example.com/", "keep": ["Example Domain"] if False else []},
    {"url": "https://www.python.org/", "keep": []},
    {"url": "https://docs.python.org/3/tutorial/index.html", "keep": []},
]


def main() -> int:
    import winreg

    manifest_path = ROOT / "extensions/browser-extension/native-host" / f"{HOST_NAME}.dev.json"
    manifest_path.parent.mkdir(parents=True, exist_ok=True)
    manifest_path.write_text(
        json.dumps(
            {
                "name": HOST_NAME,
                "description": "Ambient Translate dev host",
                "path": str(BROKER),
                "type": "stdio",
                "allowed_origins": [f"chrome-extension://{EXT_ID}/"],
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    hives = [
        r"Software\Chromium\NativeMessagingHosts",
        r"Software\Google\Chrome\NativeMessagingHosts",
        r"Software\Microsoft\Edge\NativeMessagingHosts",
    ]
    for sub in hives:
        key = winreg.CreateKey(winreg.HKEY_CURRENT_USER, rf"{sub}\{HOST_NAME}")
        winreg.SetValueEx(key, None, 0, winreg.REG_SZ, str(manifest_path))
        key.Close()
    try:
        env = dict(os.environ)
        env["EXT_DIR"] = str(DIST)
        env["NODE_PATH"] = str(ROOT / "node_modules")
        env["CHANNEL"] = sys.argv[1] if len(sys.argv) > 1 else "msedge"
        env["SMOKE_URLS"] = json.dumps(SITES)
        proc = subprocess.run(
            ["node", str(WORKER)], capture_output=True, text=True, env=env, cwd=str(ROOT), timeout=600
        )
        for line in proc.stdout.splitlines():
            if line.startswith("SMOKE="):
                data = json.loads(line[6:])
                OUT.parent.mkdir(parents=True, exist_ok=True)
                OUT.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
                ok = all(r["ok"] for r in data["results"])
                for r in data["results"]:
                    mark = "PASS" if r["ok"] else "FAIL"
                    print(f"[{data['channel']}] {mark} {r['url']} cjk={r['cjk']} err={r['error']}")
                    if r["sample"]:
                        print("   sample:", r["sample"][:150].replace("\n", " / "))
                print("PUBLIC-SMOKE:", "PASS" if ok else "FAIL")
                return 0 if ok else 1
        print("no SMOKE= line; stderr tail:", proc.stderr[-600:])
        return 2
    finally:
        for sub in hives:
            try:
                winreg.DeleteKey(winreg.HKEY_CURRENT_USER, rf"{sub}\{HOST_NAME}")
            except OSError:
                pass


if __name__ == "__main__":
    raise SystemExit(main())
