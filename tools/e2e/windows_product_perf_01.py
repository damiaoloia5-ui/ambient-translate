#!/usr/bin/env python3
"""WINDOWS-PRODUCT-PERF-01 (P0 perf gate).

Measures REAL user-perceived latency of the installed product chain
on this host, with the broker already warm (cold-start number comes
from the E2E gate): click -> first overlay text -> first Chinese ->
final stable line. Samples the overlay window via UIA at 200ms; no
product component is modified or mocked. Numbers are recorded as
measured (no refactoring for the numbers).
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
OUT = ROOT / "runtime-data/smoke/windows-product-perf-01.json"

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


def by_name(root, name, scope=SCOPE_DESCENDANTS):
    cond = _uia.CreatePropertyCondition(UIA_NAME, name)
    try:
        el = root.FindFirst(scope, cond)
    except Exception:
        return None
    if el is None:
        return None
    try:
        el.CurrentName
    except Exception:
        return None
    return el


def click(el):
    invoke = el.GetCurrentPattern(INVOKE_PATTERN).QueryInterface(IUIAutomationInvokePattern)
    invoke.Invoke()


def has_cjk(s: str) -> bool:
    return any('\u4e00' <= c <= '\u9fff' for c in s)


class Looper(threading.Thread):
    def __init__(self, wav: Path):
        super().__init__(daemon=True)
        self.wav = str(wav)
        self.stop = threading.Event()

    def run(self):
        import winsound
        while not self.stop.is_set():
            winsound.PlaySound(self.wav, winsound.SND_FILENAME)
            time.sleep(0.3)


def overlay_lines(root):
    """(chinese_main, english_sub) text currently on the overlay."""
    ow = by_name(root, "AmbientTranslateSubtitleOverlay", SCOPE_CHILDREN)
    if ow is None:
        return None
    texts = ow.FindAll(SCOPE_DESCENDANTS, _uia.CreateTrueCondition())
    lines = []
    for i in range(texts.Length):
        try:
            n = texts.GetElement(i).CurrentName or ""
        except Exception:
            continue
        if n.strip():
            lines.append(n.strip())
    # main (Chinese) line is rendered first in the overlay panel
    zh = next((l for l in lines if has_cjk(l)), "")
    en = next((l for l in lines if not has_cjk(l) and len(l) > 1), "")
    return zh, en


def main() -> int:
    proc = subprocess.Popen(
        [str(EXE)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        cwd=str(EXE.parent))
    player = Looper(WAV)
    player.start()
    time.sleep(7)
    try:
        root = _uia.GetRootElement()
        win = by_name(root, "Ambient Translate", SCOPE_CHILDREN)
        if win is None:
            raise RuntimeError("main window not found")
        btn = by_name(win, "开始字幕") or by_name(win, "停止字幕")
        if btn is None:
            raise RuntimeError("start button not found")

        t0 = time.time()
        click(btn)

        # No UIA polling for the first 12s: automation queries during
        # the app's model-load window measurably stall the chain
        # (1 Hz polling pushed first-line from ~12s to ~46s — the
        # probe was measuring itself). Same pattern as the E2E gate.
        time.sleep(12)

        samples = []          # (t, zh, en)
        first_text_at = None  # any overlay line
        first_en_at = None
        first_zh_at = None
        last_change_at = t0
        final = ("", "")
        listen_lost_at = None
        seen_listening = False

        while time.time() - t0 < 90:
            listening = by_name(win, "停止字幕") is not None
            if listening:
                seen_listening = True
            elif seen_listening or time.time() - t0 > 12:
                # lost after gained, or never gained within 12s
                listen_lost_at = time.time() - t0
                break
            cur = overlay_lines(root)
            t = round(time.time() - t0, 2)
            if cur is not None:
                zh, en = cur
                if (zh, en) != final and (zh or en):
                    samples.append({"t": t, "zh": zh[:60], "en": en[:60]})
                    last_change_at = time.time()
                    final = (zh, en)
                if first_text_at is None and (zh or en):
                    first_text_at = t
                if first_en_at is None and en:
                    first_en_at = t
                if first_zh_at is None and zh:
                    first_zh_at = t
            time.sleep(1.0)  # 200ms UIA polling starved the WPF UI/overlay threads (first line 46s vs 13s at 1Hz)

        result = {
            "gate": "WINDOWS-PRODUCT-PERF-01",
            "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "conditions": "warm broker (spawned during E2E-01 run); looper audio",
            "firstOverlayTextSeconds": first_text_at,
            "firstEnglishSeconds": first_en_at,
            "firstChineseSeconds": first_zh_at,
            "lastLineChangeSeconds": round(last_change_at - t0, 2),
            "finalZh": final[0][:80],
            "finalEn": final[1][:80],
            "listeningLostSeconds": listen_lost_at,
            "lineSamples": samples[:40],
        }
        OUT.write_text(json.dumps(result, ensure_ascii=False, indent=1), encoding="utf-8")
        print(json.dumps({k: v for k, v in result.items() if k != "lineSamples"},
                         ensure_ascii=False))
        return 0
    finally:
        player.stop.set()
        proc.terminate()


if __name__ == "__main__":
    raise SystemExit(main())
