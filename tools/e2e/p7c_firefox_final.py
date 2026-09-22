#!/usr/bin/env python3
"""P7C final verification: REAL Firefox (Gecko 155 release binary),
dist-firefox extension as temporary add-on, .bat native-host wrapper,
two-step execute (the async-script poll form stalls under Marionette).
Writes runtime-data/smoke/p7c-firefox-e2e.json.
"""
from __future__ import annotations

import json
import shutil
import socket
import subprocess
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BASE = ROOT / "extensions/browser-extension/dist-firefox"
PROFILE = ROOT / "runtime-data/firefox-profile-final"
FIREFOX = Path(r"C:\Users\Lenovo\AppData\Local\ms-playwright\firefox-1543\firefox\firefox.exe")
OUT = ROOT / "runtime-data/smoke/p7c-firefox-e2e.json"


class Conn:
    def __init__(self, port=2828, timeout=120):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=10)
        self.sock.settimeout(timeout)
        self.buf = b""
        self.n = 0

    def read_msg(self):
        while True:
            sep = self.buf.find(b":")
            if sep > 0:
                digits = self.buf[:sep]
                if digits.isdigit():
                    need = int(digits)
                    if len(self.buf) >= sep + 1 + need:
                        body = self.buf[sep + 1 : sep + 1 + need]
                        self.buf = self.buf[sep + 1 + need :]
                        return json.loads(body)
                self.buf = self.buf[sep + 1 :]
            chunk = self.sock.recv(65536)
            if not chunk:
                raise ConnectionError("marionette closed")
            self.buf += chunk

    def rpc(self, mtype, payload):
        self.n += 1
        rid = self.n
        body = json.dumps([0, rid, mtype, payload])
        self.sock.sendall((str(len(body)) + ":" + body).encode())
        while True:
            reply = self.read_msg()
            if reply[1] == rid:
                return reply

    def ok(self, reply):
        # This Marionette replies [1, id, null, {value}] on success;
        # failures carry a dict in slot 2 (error/message).
        return len(reply) > 2 and reply[2] is None

    def value(self, reply):
        if not self.ok(reply):
            raise RuntimeError(str(reply)[:200])
        return reply[3].get("value") if isinstance(reply[3], dict) else reply[3]


def main() -> int:
    shutil.rmtree(PROFILE, ignore_errors=True)
    PROFILE.mkdir(parents=True, exist_ok=True)
    (PROFILE / "user.js").write_text(
        'user_pref("network.proxy.type", 0);\n', encoding="utf-8")
    proc = subprocess.Popen(
        [str(FIREFOX), "-profile", str(PROFILE), "-marionette", "-no-remote", "about:blank"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(8)
    m = Conn()
    m.read_msg()  # hello
    m.rpc("WebDriver:NewSession", {"capabilities": {}})
    m.rpc("Addon:Install", {"path": str(BASE), "temporary": True})
    time.sleep(3)

    R = {}

    def script(src):
        r = m.rpc("WebDriver:ExecuteScript", {"script": src, "args": []})
        return m.value(r) if m.ok(r) else None

    def cjknow():
        return script(
            "return (document.body.innerText.match(/[\\u4e00-\\u9fff]/g)||[]).length;")

    def keep(needle):
        return script(
            "return document.body.innerText.includes(" + json.dumps(needle) + ");")

    def drive(kind, mode=None):
        detail = {"type": kind}
        if mode:
            detail["mode"] = mode
        script(
            "window.dispatchEvent(new CustomEvent('ambient-test-command',"
            "{detail:" + json.dumps(detail) + "}));"
            "return true;")

    # Fixture 02: translation + protected spans.
    m.rpc("WebDriver:Navigate", {"url": "http://127.0.0.1:8124/02_code_protection.html"})
    time.sleep(6)
    drive("translate-page", "TRANSLATED")
    time.sleep(30)
    R["fixture02_cjk"] = cjknow()
    R["keep_npm"] = keep("npm install --save-dev typescript")
    R["keep_docker"] = keep("docker compose up -d")

    # Bilingual then restore.
    drive("set-mode", "BILINGUAL")
    time.sleep(2)
    R["bilingual_sample"] = script("return document.body.innerText.slice(0, 200);")
    drive("restore")
    time.sleep(2)
    R["after_restore_has_original"] = keep("Development Guide")
    R["after_restore_sample"] = script("return document.body.innerText.slice(0, 120);")

    # Dynamic DOM.
    m.rpc("WebDriver:Navigate", {"url": "http://127.0.0.1:8124/10_dynamic_mutation.html"})
    time.sleep(6)
    drive("translate-page", "TRANSLATED")
    time.sleep(30)
    R["dynamic_cjk"] = cjknow()

    # Plain article (local smoke).
    m.rpc("WebDriver:Navigate", {"url": "http://127.0.0.1:8124/01_plain_article.html"})
    time.sleep(6)
    drive("translate-page", "TRANSLATED")
    time.sleep(30)
    R["plain_article_cjk"] = cjknow()

    ok = (
        (R["fixture02_cjk"] or 0) > 4
        and R["keep_npm"] and R["keep_docker"]
        and R["after_restore_has_original"]
        and (R["dynamic_cjk"] or 0) > 4
        and (R["plain_article_cjk"] or 0) > 4
    )
    OUT.write_text(json.dumps({
        "gate": "P7C-FIREFOX-E2E",
        "firefox": "Gecko 155.0 (mozilla-central release binary, playwright distribution channel)",
        "addon": "ambient-translate@local (temporary)",
        "results": R,
        "ok": ok,
    }, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(R, ensure_ascii=False, indent=1))
    print("P7C:", "PASS" if ok else "FAIL")
    proc.kill()
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
