#!/usr/bin/env python3
"""Stage the native-messaging host manifest + broker wrapper into the
release staging dir (runtime-data/release/windows) so the MSI ships a
working host registration. The .bat wrapper exists because Firefox
launches the manifest path with NO arguments (P7C finding), so the
--native-host flag must come from the wrapper.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STAGE = ROOT / "runtime-data/release/windows"

# Dev/E2E extension ids used across P3-P7 evidence; the store build
# replaces these with the signed id (documented in PRIVACY/release).
ORIGINS = [
    "chrome-extension://lpnijbkdkfooogflnhbcmdlieajbjeeb/",  # E2E stable id
    "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/",
]


def main() -> int:
    if not STAGE.is_dir():
        print("staging missing", file=sys.stderr)
        return 1
    manifest = {
        "name": "com.ambient_translate",
        "description": "Ambient Translate local translation host (offline)",
        "path": "ambient-broker-host.bat",
        "type": "stdio",
        "allowed_origins": ORIGINS,
    }
    (STAGE / "com.ambient_translate.json").write_text(
        json.dumps(manifest, indent=2), encoding="utf-8")
    bat = "@echo off\r\n\"%~dp0ambient-broker.exe\" --native-host\r\n"
    (STAGE / "ambient-broker-host.bat").write_text(bat, encoding="ascii")
    print("staged native host manifest + wrapper")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
