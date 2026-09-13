#!/usr/bin/env python3
"""P3 real-browser E2E: load the MV3 extension in Edge (Playwright,
headed), register the native host (HKCU via winreg, user-level, removed
on exit), then drive the FULL translate path through the extension's
service worker: connectNative -> hello -> translate(3 segments with
protected spans) and verify replies contain real Chinese with protected
spans byte-exact. This exercises real Edge + real extension + real
native messaging + real broker + real embedded model.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import threading
import http.server
import socketserver
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DIST = ROOT / "extensions/browser-extension/dist"
HOST_NAME = "com.ambient_translate"
TEST_PAGE = ROOT / "tests/fixtures/web/mixed-page.html"
OUT = ROOT / "runtime-data/smoke/browser-e2e.json"

NODE_SCRIPT = r"""
const { chromium } = require('playwright');
(async () => {
  const ctx = await chromium.launchPersistentContext('', {
    channel: 'msedge',
    headless: false,
    args: [
      '--disable-extensions-except=' + process.env.EXT_DIR,
      '--load-extension=' + process.env.EXT_DIR,
    ],
  });
  const page = await ctx.newPage();
  const pageLogs = [];
  page.on('console', (m) => pageLogs.push('PG:' + m.type() + ':' + m.text()));
  page.on('pageerror', (e) => pageLogs.push('PGERR:' + e.message));
  ctx.serviceWorkers().forEach((w) => {
    w.on('console', (m) => pageLogs.push('BG:' + m.text()));
    w.on('pageerror', (e) => pageLogs.push('BGERR:' + e.message));
  });
  ctx.on('serviceworker', (w) => {
    w.on('console', (m) => pageLogs.push('BG:' + m.text()));
    w.on('pageerror', (e) => pageLogs.push('BGERR:' + e.message));
  });

  await page.goto(process.env.TEST_URL);
  await page.waitForTimeout(2500);

  let extId = '';
  let worker = null;
  for (const w of ctx.serviceWorkers()) {
    const m = w.url().match(/chrome-extension:\/\/([a-p]{32})\//);
    if (m) { extId = m[1]; worker = w; }
  }
  console.log('EXT_ID=' + extId);

  const translated = await worker.evaluate(async () => {
    return await new Promise((resolve) => {
      const p = chrome.runtime.connectNative('com.ambient_translate');
      const replies = [];
      p.onMessage.addListener((m) => replies.push(m));
      p.onDisconnect.addListener(() =>
        resolve({ disconnected: true, replies, err: chrome.runtime.lastError?.message }));
      p.postMessage({ type: 'hello' });
      p.postMessage({
        type: 'translate',
        requestId: 'e2e',
        segments: [
          { id: 'a', text: 'Run npm install before starting the project.' },
          { id: 'b', text: 'The museum opens after sunrise and closes before sunset.' },
          { id: 'c', text: 'Full documentation is available at https://example.com/docs.' },
        ],
      });
      setTimeout(() => resolve({ disconnected: false, replies }), 20000);
    });
  });
  console.log('NATIVE_REPLIES=' + JSON.stringify(translated));
  console.log('LOGS=' + pageLogs.slice(0, 20).join(' || '));
  await ctx.close();
})().catch((e) => { console.error('E2E_ERR=' + e); process.exit(1); });
"""


def setup_test_page() -> None:
    TEST_PAGE.parent.mkdir(parents=True, exist_ok=True)
    TEST_PAGE.write_text(
        """<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>Ambient test</title></head>
<body>
<article>
  <h1>Getting started with the build tool</h1>
  <p>Run <code>npm install</code> before starting the project.</p>
  <p>The museum opens after sunrise and closes before sunset.</p>
  <p>Full documentation is available at <a href="https://example.com/docs">https://example.com/docs</a>.</p>
</article>
</body></html>
""",
        encoding="utf-8",
    )


def extract(out: str, key: str) -> str:
    value = ""
    for line in out.splitlines():
        if line.startswith(key + "="):
            value = line[len(key) + 1 :]
    return value


def run_browser(script_path: str, env: dict) -> str:
    proc = subprocess.run(
        ["node", script_path],
        capture_output=True,
        text=True,
        env=env,
        cwd=str(ROOT),
        timeout=180,
    )
    if proc.returncode != 0:
        print("STDERR:", proc.stderr[-800:], file=sys.stderr)
        raise SystemExit(3)
    return proc.stdout


def main() -> int:
    setup_test_page()
    script = tempfile.NamedTemporaryFile("w", suffix=".cjs", delete=False, encoding="utf-8")
    script.write(NODE_SCRIPT)
    script.close()

    fixture_dir = str(TEST_PAGE.parent)
    handler = http.server.SimpleHTTPRequestHandler

    with socketserver.TCPServer(
        ("127.0.0.1", 8123), lambda *a, **kw: handler(*a, directory=fixture_dir, **kw)
    ) as httpd:
        threading.Thread(target=httpd.serve_forever, daemon=True).start()
        env = dict(os.environ)
        env["EXT_DIR"] = str(DIST)
        env["TEST_URL"] = "http://127.0.0.1:8123/mixed-page.html"
        env["NODE_PATH"] = str(ROOT / "node_modules")

        out = run_browser(script.name, env)
        ext_id = extract(out, "EXT_ID")
        replies_raw = extract(out, "NATIVE_REPLIES")

        # Pass 2 with the native host registered for this id.
        if ext_id:
            manifest_path = (
                ROOT / "extensions/browser-extension/native-host" / f"{HOST_NAME}.dev.json"
            )
            manifest_path.write_text(
                json.dumps(
                    {
                        "name": HOST_NAME,
                        "description": "Ambient Translate dev host",
                        "path": str(ROOT / "target/debug/ambient-broker.exe"),
                        "type": "stdio",
                        "allowed_origins": [f"chrome-extension://{ext_id}/"],
                    },
                    indent=2,
                ),
                encoding="utf-8",
            )
            import winreg

            key = winreg.CreateKey(
                winreg.HKEY_CURRENT_USER,
                rf"Software\Microsoft\Edge\NativeMessagingHosts\{HOST_NAME}",
            )
            try:
                winreg.SetValueEx(key, None, 0, winreg.REG_SZ, str(manifest_path))
            finally:
                key.Close()
            try:
                out = run_browser(script.name, env)
                replies_raw = extract(out, "NATIVE_REPLIES")
            finally:
                try:
                    winreg.DeleteKey(
                        winreg.HKEY_CURRENT_USER,
                        rf"Software\Microsoft\Edge\NativeMessagingHosts\{HOST_NAME}",
                    )
                except OSError:
                    pass

    failures = []
    data: dict = {}
    if replies_raw:
        try:
            data = json.loads(replies_raw)
        except json.JSONDecodeError:
            failures.append(f"unparseable replies: {replies_raw[:200]!r}")
    segs = []
    for rep in data.get("replies", []):
        for r in rep.get("results", []):
            plan = r.get("plan") or {}
            text = "".join(x["text"] for x in plan.get("runs", []))
            segs.append({"id": r.get("id"), "text": text, "fb": r.get("usedFallback")})
    joined = " ".join(x["text"] for x in segs)
    has_cjk = any("\u4e00" <= c <= "\u9fff" for c in joined)
    if not segs or not has_cjk:
        failures.append(f"no translated Chinese segments: {segs!r}")
    if "npm install" not in joined:
        failures.append("protected span 'npm install' missing")
    if "https://example.com/docs" not in joined:
        failures.append("protected URL missing")
    if data.get("disconnected") and not data.get("replies"):
        failures.append(f"native host disconnected: {data.get('err')}")

    result = {
        "extensionId": ext_id,
        "segments": segs,
        "disconnected": data.get("disconnected"),
        "failures": failures,
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(result, ensure_ascii=False, indent=2)[:1000])
    if failures:
        print("browser-e2e: FAIL", file=sys.stderr)
        return 1
    print("browser-e2e: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
