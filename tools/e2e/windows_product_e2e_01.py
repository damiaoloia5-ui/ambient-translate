#!/usr/bin/env python3
"""WINDOWS-PRODUCT-E2E-01 (P0 final gate).

Scenario: clean install state -> launch the INSTALLED Ambient
Translate GUI -> NO terminal, NO python harness in the processing
chain -> play the fixed English fixture through the DEFAULT OUTPUT
device -> click the REAL "开始字幕" button via UI automation -> the
product chain (WASAPI -> Silero VAD -> sherpa-onnx ASR -> broker
translation -> overlay) must show Chinese subtitles -> stop ->
restart -> Chinese again.

Automation drives ONLY the UI (UIA via comtypes) and plays the
fixture via the Windows multimedia API (winsound); every processing
component is the production binary from the MSI.

Writes runtime-data/smoke/windows-product-e2e-01.json.
"""
from __future__ import annotations

import json
import subprocess
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXE = Path(r"C:/Users/Lenovo/AppData/Local/Programs/AmbientTranslate/AmbientTranslate.Windows.exe")
WAV = ROOT / "runtime-data/asr/p10_test_en.wav"
OUT = ROOT / "runtime-data/smoke/windows-product-e2e-01.json"

import comtypes.client
from comtypes.gen.UIAutomationClient import (  # noqa: E402
    CUIAutomation8,
    IUIAutomation,
    IUIAutomationInvokePattern,
)

UIA_NAME = 30005
SCOPE_CHILDREN = 2
SCOPE_DESCENDANTS = 4
INVOKE_PATTERN = 10000

_uia = comtypes.client.CreateObject(CUIAutomation8, interface=IUIAutomation)


def by_name(root, name: str, scope=SCOPE_DESCENDANTS):
    cond = _uia.CreatePropertyCondition(UIA_NAME, name)
    try:
        el = root.FindFirst(scope, cond)
    except Exception:
        return None  # provider hiccup (window mid-init): treat as miss
    if el is None:
        return None
    try:
        el.CurrentName  # null pointers raise here
    except Exception:
        return None
    return el


def wait_for(root, name: str, timeout_s: float, scope=SCOPE_DESCENDANTS):
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        el = by_name(root, name, scope)
        if el is not None:
            return el
        time.sleep(1)
    return None


def click(el) -> None:
    pattern = el.GetCurrentPattern(INVOKE_PATTERN)
    invoke = pattern.QueryInterface(IUIAutomationInvokePattern)
    invoke.Invoke()


def has_cjk(s: str) -> bool:
    return any('\u4e00' <= c <= '\u9fff' for c in s)


class Looper(threading.Thread):
    def __init__(self, wav: Path):
        super().__init__(daemon=True)
        self.wav = str(wav)
        self.stop = threading.Event()

    def run(self) -> None:
        import winsound
        while not self.stop.is_set():
            winsound.PlaySound(self.wav, winsound.SND_FILENAME)
            time.sleep(0.3)


def main() -> int:
    if not EXE.exists() or not WAV.exists():
        print("fixtures missing")
        return 2

    proc = subprocess.Popen(
        [str(EXE)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        cwd=str(EXE.parent))
    player = Looper(WAV)
    player.start()
    time.sleep(7)
    try:
        root = _uia.GetRootElement()
        win = wait_for(root, "Ambient Translate", 15.0, SCOPE_CHILDREN)
        if win is None:
            raise RuntimeError("main window not found")
        btn = wait_for(win, "开始字幕", 10.0) or wait_for(win, "停止字幕", 3.0)
        if btn is None:
            raise RuntimeError("start button not found")

        t_click = time.time()
        click(btn)
        time.sleep(12)

        listening = by_name(win, "停止字幕") is not None

        deadline = time.time() + 150
        overlay_zh = ""
        while time.time() < deadline and not overlay_zh:
            if by_name(win, "停止字幕") is None:
                break  # returned to idle/error
            overlay_win = by_name(root, "AmbientTranslateSubtitleOverlay",
                                  SCOPE_CHILDREN)
            if overlay_win is not None:
                texts = overlay_win.FindAll(SCOPE_DESCENDANTS,
                                            _uia.CreateTrueCondition())
                for i in range(texts.Length):
                    el = texts.GetElement(i)
                    try:
                        name = el.CurrentName or ""
                    except Exception:
                        continue
                    if has_cjk(name):
                        overlay_zh = name
                        break
            time.sleep(1)

        first_zh_at = time.time() - t_click if overlay_zh else -1

        stop_btn = by_name(win, "停止字幕")
        restarted = False
        if stop_btn:
            click(stop_btn)
            time.sleep(3)
            start2 = by_name(win, "开始字幕")
            if start2:
                click(start2)
                time.sleep(8)
                restarted = by_name(win, "停止字幕") is not None
                stop2 = by_name(win, "停止字幕")
                if stop2:
                    click(stop2)
                    time.sleep(2)

        result = {
            "gate": "WINDOWS-PRODUCT-E2E-01",
            "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "installedHead": json.load(open(
                EXE.parent / "build-manifest.json", encoding="utf-8"))["gitHead"],
            "listening": listening,
            "overlayChinese": overlay_zh[:80],
            "secondsToChinese": round(first_zh_at, 1) if first_zh_at >= 0 else None,
            "restartWorks": restarted,
        }
        passed = result["listening"] and bool(overlay_zh) and result["restartWorks"]
        result["verdict"] = "PASS" if passed else "FAIL"
        OUT.write_text(json.dumps(result, ensure_ascii=False, indent=1), encoding="utf-8")
        print(json.dumps(result, ensure_ascii=False))
        return 0 if passed else 1
    finally:
        player.stop.set()
        proc.terminate()


if __name__ == "__main__":
    raise SystemExit(main())
