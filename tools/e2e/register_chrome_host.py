#!/usr/bin/env python3
"""Register/unregister the native messaging host for MANUAL browser
testing (Chrome automated loading is BLOCKED_EXTERNAL since v136;
developer-mode manual install is the documented path). Writes HKCU
only; --cleanup removes it.

Usage:
  # after loading the unpacked extension, copy its ID from the
  # browser's extensions page:
  python tools/e2e/register_chrome_host.py --browser edge --ext-id <ID>
  python tools/e2e/register_chrome_host.py --browser chrome --ext-id <ID>
  # remove again:
  python tools/e2e/register_chrome_host.py --cleanup --browser edge

Defaults: browser=chrome. The host manifest points the browser at the
DEBUG broker build (target/debug/ambient-broker.exe); pass --release
to use target/release instead.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

BROWSER_REG = {
    "chrome": r"Software\Google\Chrome\NativeMessagingHosts\com.ambient_translate",
    "edge": r"Software\Microsoft\Edge\NativeMessagingHosts\com.ambient_translate",
    "chromium": r"Software\Chromium\NativeMessagingHosts\com.ambient_translate",
}


def main() -> int:
    import winreg

    args = sys.argv[1:]
    cleanup = "--cleanup" in args
    browser = "chrome"
    if "--browser" in args:
        browser = args[args.index("--browser") + 1].lower()
    ext_id = None
    if "--ext-id" in args:
        ext_id = args[args.index("--ext-id") + 1]
    use_release = "--release" in args

    reg_path = BROWSER_REG.get(browser)
    if reg_path is None:
        print(f"unknown browser {browser!r}; use one of {list(BROWSER_REG)}")
        return 2

    manifest = ROOT / "extensions/browser-extension/native-host/com.ambient_translate.dev.json"

    if cleanup:
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, reg_path)
            print(f"{browser} native host unregistered")
        except OSError:
            print("not registered")
        return 0

    if not ext_id:
        print("need --ext-id <ID> (copy it from the browser extensions page)")
        return 2

    broker = ROOT / ("target/release/ambient-broker.exe" if use_release else "target/debug/ambient-broker.exe")
    if not broker.exists():
        print(f"broker missing: {broker} (build it first)")
        return 1

    manifest.parent.mkdir(parents=True, exist_ok=True)
    manifest.write_text(json.dumps({
        "name": "com.ambient_translate",
        "description": "Ambient Translate dev host",
        "path": str(broker),
        "type": "stdio",
        "allowed_origins": [f"{browser}-extension://{ext_id}/"],
    }, indent=2), encoding="utf-8")
    key = winreg.CreateKey(winreg.HKEY_CURRENT_USER, reg_path)
    winreg.SetValueEx(key, None, 0, winreg.REG_SZ, str(manifest))
    key.Close()
    print(f"registered for {browser}; ext id {ext_id}; host -> {broker}")
    print(f"cleanup later with: python {Path(__file__).name} --cleanup --browser {browser}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
