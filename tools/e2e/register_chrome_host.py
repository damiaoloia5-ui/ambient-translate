#!/usr/bin/env python3
"""Register/unregister the native messaging host for manual Chrome
testing (Chrome automated loading is BLOCKED_EXTERNAL since v136;
developer-mode manual install is the documented path). Writes HKCU
only; --cleanup removes it."""
from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXT_ID = "ofdmhancpeihccecdghdfmaepkkhgcoh"
MANIFEST = ROOT / "extensions/browser-extension/native-host/com.ambient_translate.dev.json"
REG_PATH = "Software\\Google\\Chrome\\NativeMessagingHosts\\com.ambient_translate"


def main() -> int:
    import winreg

    if "--cleanup" in sys.argv:
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, REG_PATH)
            print("chrome native host unregistered")
        except OSError:
            print("not registered")
        return 0

    MANIFEST.parent.mkdir(parents=True, exist_ok=True)
    MANIFEST.write_text(json.dumps({
        "name": "com.ambient_translate",
        "description": "Ambient Translate dev host",
        "path": str(ROOT / "target/debug/ambient-broker.exe"),
        "type": "stdio",
        "allowed_origins": ["chrome-extension://" + EXT_ID + "/"],
    }, indent=2), encoding="utf-8")
    key = winreg.CreateKey(winreg.HKEY_CURRENT_USER, REG_PATH)
    winreg.SetValueEx(key, None, 0, winreg.REG_SZ, str(MANIFEST))
    key.Close()
    print("registered for chrome; manifest:", MANIFEST)
    print("cleanup later with: python tools/e2e/register_chrome_host.py --cleanup")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
