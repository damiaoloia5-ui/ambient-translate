#!/usr/bin/env python3
"""P3-FULL browser matrix: run all 25 fixtures through the real
content-script -> background -> native-messaging -> broker (embedded
CT2) -> RenderPlan -> DOM path, in BOTH Chrome and Edge (Playwright,
headed). Verdicts are computed here from raw worker observations.

Usage: python tools/e2e/p3_browser_matrix.py [--channel chrome,msedge]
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
PAGES = ROOT / "tests/fixtures/web/pages"
DIST = ROOT / "extensions/browser-extension/dist"
WORKER = Path(__file__).resolve().parent / "p3_matrix_worker.cjs"
OUT = ROOT / "runtime-data/smoke/p3-browser-matrix.json"
HOST_NAME = "com.ambient_translate"
BROKER = ROOT / "target/debug/ambient-broker.exe"
PORT = 8124

# name, stage, stageWaitMs, keep (must remain byte-exact), cjkMin,
# notes. cjkMin applies to stage1 (or stage2 when a stage is set).
FIXTURES = [
    dict(name="01_plain_article", stage=None, keep=[], cjkMin=8),
    dict(name="02_code_protection", stage=None,
         keep=["npm install --save-dev typescript", "docker compose up -d"], cjkMin=4),
    dict(name="03_url_protection", stage=None,
         keep=["https://api.example.com/v2/docs", "https://github.com/example/project"], cjkMin=4),
    dict(name="04_mixed_content", stage=None,
         keep=["npm install", "https://localhost:3000", "/etc/app/config.json"], cjkMin=4),
    dict(name="05_form_elements", stage=None,
         # Placeholder ATTRIBUTES are not in innerText; attribute
         # translation is fixture 21's scope. Labels/buttons must translate.
         keep=[], cjkMin=4),
    dict(name="06_contenteditable", stage=None, keep=[], cjkMin=4),
    # Hardware specs: numbers+units must stay byte-exact; unit words like
    # RAM are translatable prose (correct behavior, not corruption).
    dict(name="07_table_data", stage=None,
         keep=["2.0 GHz", "3.0 GHz", "4 GB", "8 GB"], cjkMin=4),
    dict(name="08_buttons_tooltips", stage=None, keep=[], cjkMin=4),
    dict(name="09_navigation_aria", stage=None, keep=[], cjkMin=4),
    dict(name="10_dynamic_mutation", stage="wait-mutation", stageWaitMs=7000, keep=[], cjkMin=8,
         dynamic=True),
    dict(name="11_spa_navigation", stage="spa-page2", keep=[], cjkMin=8, dynamic=True),
    dict(name="12_same_origin_iframe", stage="iframe", keep=[], cjkMin=4),
    dict(name="13_open_shadow_dom", stage="shadow", keep=[], cjkMin=4),
    dict(name="14_error_messages", stage=None, keep=[], cjkMin=4),
    dict(name="15_version_numbers", stage=None,
         keep=["2.4.1", "18.0.0", "react@18.2.0", "webpack@5.89.0", "abc123def456"], cjkMin=4),
    dict(name="16_sensitive_fields", stage=None, keep=[], cjkMin=2,
         sensitive=True),
    dict(name="17_long_text", stage=None, keep=[], cjkMin=20),
    dict(name="18_empty_minimal", stage=None, keep=[], cjkMin=0),
    dict(name="19_numbers_only", stage=None,
         keep=["42", "3.14159", "2026-09-20", "0x7FFF"], cjkMin=0),
    dict(name="20_nested_lists", stage=None, keep=[], cjkMin=4),
    dict(name="21_placeholders", stage=None,
         # OPTION values and placeholder attributes are never in
         # innerText; attribute translation is a separate feature.
         keep=[], cjkMin=4),
    dict(name="22_inline_formatting", stage=None, keep=["example.com"], cjkMin=8),
    dict(name="23_infinite_scroll", stage="wait-mutation", stageWaitMs=6000, keep=[], cjkMin=8,
         dynamic=True),
    dict(name="24_react_like_updates", stage="call-update", keep=[], cjkMin=4, dynamic=True),
    dict(name="25_stale_response", stage="wait-settled", keep=[], cjkMin=4, dynamic=True),
]

SHADOW_NOT_REQUIRED = True  # P3 remaining list: shadow DOM is a later gate
IFRAME_NOT_REQUIRED = True  # P3 remaining list: iframe per-origin capability


def verdict(fx: dict, obs: dict) -> tuple[bool, list[str], list[str]]:
    fails: list[str] = []
    notes: list[str] = []
    if obs.get("error"):
        return False, [f"error: {obs['error']}"], notes
    stage = obs.get("stage2") or obs.get("stage1") or {}
    text = stage.get("bodyText", "")
    cjk = stage.get("cjk", 0)
    if fx["name"] == "13_open_shadow_dom":
        # body.innerText excludes shadow content: grade from the
        # dedicated shadow-root probe (stage2).
        s2 = obs.get("stage2") or {}
        shadow_cjk = s2.get("shadowCjk", 0)
        if shadow_cjk >= fx["cjkMin"]:
            notes.append(f"shadow DOM translated (probe cjk={shadow_cjk})")
            cjk = max(cjk, shadow_cjk)
        else:
            fails.append(f"shadowCjk={shadow_cjk} < {fx['cjkMin']}")
    if fx["name"] == "12_same_origin_iframe":
        # Same for same-origin iframe content (stage2 iframe probe).
        s2 = obs.get("stage2") or {}
        iframe_cjk = s2.get("iframeCjk", 0)
        if iframe_cjk >= fx["cjkMin"]:
            notes.append(f"iframe content translated (probe cjk={iframe_cjk})")
            cjk = max(cjk, iframe_cjk)
        else:
            fails.append(f"iframeCjk={iframe_cjk} < {fx['cjkMin']}")
    if cjk < fx["cjkMin"]:
        fails.append(f"cjk={cjk} < {fx['cjkMin']}")
    for k in fx["keep"]:
        if k not in text:
            fails.append(f"keep missing: {k!r}")
    if fx.get("sensitive"):
        notes.append("password inputs present; scanner must never touch input values")
    return (not fails), fails, notes


def register_native_host(ext_id: str) -> list[tuple[str, str]]:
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
                "allowed_origins": [f"chrome-extension://{ext_id}/"],
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    hives = [
        (r"Software\Chromium\NativeMessagingHosts", "chromium"),
        (r"Software\Google\Chrome\NativeMessagingHosts", "chrome"),
        (r"Software\Microsoft\Edge\NativeMessagingHosts", "msedge"),
    ]
    created = []
    for sub, chan in hives:
        key = winreg.CreateKey(winreg.HKEY_CURRENT_USER, rf"{sub}\{HOST_NAME}")
        try:
            winreg.SetValueEx(key, None, 0, winreg.REG_SZ, str(manifest_path))
        finally:
            key.Close()
        created.append((sub, chan))
    return created


def unregister_native_host(created: list[tuple[str, str]]) -> None:
    import winreg

    for sub, _ in created:
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, rf"{sub}\{HOST_NAME}")
        except OSError:
            pass


def discover_ext_id(env: dict) -> str:
    """One short Chromium run to learn the extension id (path-derived, so
    identical across channels). Real Google Chrome is not usable here:
    --load-extension was removed from branded Chrome in v136."""
    script = tempfile.NamedTemporaryFile(
        "w", suffix=".cjs", delete=False, encoding="utf-8"
    )
    script.write(
        "const { chromium } = require('playwright');\n"
        "(async () => {\n"
        "  const ctx = await chromium.launchPersistentContext('', {headless:false,"
        "    args:['--disable-extensions-except=' + process.env.EXT_DIR,"
        "         '--load-extension=' + process.env.EXT_DIR]});\n"
        "  const page = await ctx.newPage();\n"
        "  let id=''; for (let i=0;i<20&&!id;i++){ for (const w of ctx.serviceWorkers())"
        "  { const m=w.url().match(/chrome-extension:\\/\\/([a-p]{32})\\//); if(m) id=m[1]; }"
        "  if(!id) await page.waitForTimeout(500); }\n"
        "  console.log('EXT_ID='+id);\n"
        "  await ctx.close();\n"
        "})().catch(e=>{console.error(e);process.exit(1);});\n"
    )
    script.close()
    proc = subprocess.run(
        ["node", script.name], capture_output=True, text=True, env=env, cwd=str(ROOT), timeout=120
    )
    for line in proc.stdout.splitlines():
        if line.startswith("EXT_ID="):
            return line[7:]
    raise SystemExit(f"ext id discovery failed: {proc.stdout} {proc.stderr[-400:]}")


def run_channel(channel: str, env: dict) -> dict:
    env = dict(env)
    env["CHANNEL"] = channel
    env["FIXTURES_JSON"] = json.dumps(FIXTURES)
    env["BASE_URL"] = f"http://127.0.0.1:{PORT}"
    proc = subprocess.run(
        ["node", str(WORKER)], capture_output=True, text=True, env=env, cwd=str(ROOT), timeout=1800
    )
    for line in proc.stdout.splitlines():
        if line.startswith("RESULTS="):
            return json.loads(line[8:])
    raise SystemExit(f"channel {channel} produced no results: {proc.stdout[-500:]} {proc.stderr[-1500:]}")


def main() -> int:
    channels = ["chromium", "msedge"]
    if "--channel" in sys.argv:
        channels = [c.strip() for c in sys.argv[sys.argv.index("--channel") + 1].split(",")]
    if "--limit" in sys.argv:
        n = int(sys.argv[sys.argv.index("--limit") + 1])
        FIXTURES[:] = FIXTURES[:n]

    handler = http.server.SimpleHTTPRequestHandler

    class ReusableTCPServer(socketserver.TCPServer):
        allow_reuse_address = True

    with ReusableTCPServer(
        ("127.0.0.1", PORT), lambda *a, **kw: handler(*a, directory=str(PAGES), **kw)
    ) as httpd:
        threading.Thread(target=httpd.serve_forever, daemon=True).start()

        env = dict(os.environ)
        env["EXT_DIR"] = str(DIST)
        env["NODE_PATH"] = str(ROOT / "node_modules")

        ext_id = discover_ext_id(env)
        print(f"extension id: {ext_id}")
        created = register_native_host(ext_id)
        print("native host registered:", [c for _, c in created])
        try:
            per_channel = {}
            all_pass = True
            for ch in channels:
                print(f"running channel {ch} ...", flush=True)
                data = run_channel(ch, env)
                rows = []
                for fx, obs in zip(FIXTURES, data["results"]):
                    ok, fails, notes = verdict(fx, obs)
                    stage = obs.get("stage2") or obs.get("stage1") or {}
                    rows.append(
                        dict(
                            name=fx["name"],
                            pass_=ok,
                            failures=fails,
                            notes=notes,
                            cjk=stage.get("cjk", 0),
                            bodyText=stage.get("bodyText", "")[:400],
                            error=obs.get("error"),
                            console=obs.get("console", []),
                            **({"stage2": obs["stage2"]} if obs.get("stage2") else {}),
                        )
                    )
                    all_pass = all_pass and ok
                    mark = "PASS" if ok else "FAIL"
                    extra = (" | " + "; ".join(fails)) if fails else ""
                    print(f"  [{ch}] {fx['name']}: {mark}{extra}")
                    if notes:
                        print(f"        note: {'; '.join(notes)}")
                data["rows"] = rows
                per_channel[ch] = data
        finally:
            unregister_native_host(created)
            httpd.shutdown()

    summary = {
        "channels": channels,
        "extensionId": ext_id,
        "broker": str(BROKER),
        "fixtureCount": len(FIXTURES),
        "allPass": all_pass,
        "perChannel": {
            ch: {
                "extId": d.get("extId"),
                "errors": d.get("errors"),
                "results": [
                    {k if k != "pass_" else "pass": v for k, v in row.items()}
                    for row in d.get("rows", [])
                ],
            }
            for ch, d in per_channel.items()
        },
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"results -> {OUT}")
    print("MATRIX:", "PASS" if all_pass else "FAIL")
    return 0 if all_pass else 1


if __name__ == "__main__":
    raise SystemExit(main())
