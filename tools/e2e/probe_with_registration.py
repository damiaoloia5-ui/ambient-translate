#!/usr/bin/env python3
"""Register the dev native host, run the connect probe, clean up."""
import json
import os
import subprocess
import sys
import winreg
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "extensions/browser-extension/native-host/com.ambient_translate.dev.json"
EXT_ID = os.environ.get("AMBIENT_EXT_ID", "ofdmhancpeihccecdghdfmaepkkhgcoh")

manifest = {
    "name": "com.ambient_translate",
    "description": "Ambient Translate dev host",
    "path": str(ROOT / "target/debug/ambient-broker.exe"),
    "type": "stdio",
    "allowed_origins": [f"chrome-extension://{EXT_ID}/"],
}
MANIFEST.write_text(json.dumps(manifest, indent=2), encoding="utf-8")

key = winreg.CreateKey(
    winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Edge\NativeMessagingHosts\com.ambient_translate"
)
try:
    winreg.SetValueEx(key, None, 0, winreg.REG_SZ, str(MANIFEST))
finally:
    key.Close()

env = dict(os.environ)
env["EXT_DIR"] = str(ROOT / "extensions/browser-extension/dist")
env["NODE_PATH"] = str(ROOT / "node_modules")
try:
    r = subprocess.run(
        ["node", str(ROOT / "tools/e2e/native_connect_probe.cjs")],
        capture_output=True,
        text=True,
        env=env,
        cwd=str(ROOT),
        timeout=120,
    )
    print(r.stdout[:1200])
    if r.returncode:
        print("ERR:", r.stderr[-400:], file=sys.stderr)
        sys.exit(3)
finally:
    try:
        winreg.DeleteKey(
            winreg.HKEY_CURRENT_USER,
            r"Software\Microsoft\Edge\NativeMessagingHosts\com.ambient_translate",
        )
    except OSError:
        pass
