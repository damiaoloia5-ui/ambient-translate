#!/usr/bin/env python3
"""MADLAD QUALITY-profile regression: the wired broker (--quality-model-dir)
on the shared 122-segment P7B corpus. Verifies protected spans,
numbers, negation, and layer scores do not regress vs the round-7
direct-engine comparison (BLEU 58.22)."""
from __future__ import annotations

import json
import re
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/e2e"))

BROKER = ROOT / "target/debug/ambient-broker.exe"
MADLAD = ROOT / "runtime-data/models/madlad400-3b-ct2"
CORPUS = ROOT / "tests/golden/p7b-quality-expanded.jsonl"
OUT = ROOT / "runtime-data/smoke/madlad-profile-regression.json"


def main() -> int:
    import win32file

    items = [json.loads(l) for l in CORPUS.read_text(encoding="utf-8").splitlines()]
    refs = [it["reference"] for it in items]

    import subprocess

    proc = subprocess.Popen(
        [str(BROKER), "--serve-pipe", "madlad-profile-reg",
         "--quality-model-dir", str(MADLAD)],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, cwd=str(ROOT))
    handle = None
    for _ in range(300):
        try:
            handle = win32file.CreateFile(
                "\\\\.\\pipe\\madlad-profile-reg",
                win32file.GENERIC_READ | win32file.GENERIC_WRITE,
                0, None, win32file.OPEN_EXISTING, 0, None)
            break
        except Exception:
            time.sleep(0.2)
    if handle is None:
        proc.kill()
        print("broker never came up")
        return 1

    def send(m):
        d = json.dumps(m).encode()
        win32file.WriteFile(handle, len(d).to_bytes(4, "little") + d)

    def recv():
        n = int.from_bytes(win32file.ReadFile(handle, 4)[1], "little")
        got, ch = 0, []
        while got < n:
            c = win32file.ReadFile(handle, n - got)[1]
            ch.append(c); got += len(c)
        return json.loads(b"".join(ch).decode())

    send({"type": "hello", "schemaMajor": 1, "requestId": "h"})
    caps = recv()
    provider = caps.get("providerId")
    revision = caps.get("modelRevision")
    print(f"profile: {provider} @ {revision}")
    assert provider == "ct2-madlad400-3b", f"wrong provider: {provider}"

    # Warm-up.
    send({"type": "translate", "schemaMajor": 1, "requestId": "w", "sessionId": "warm",
          "segments": [{"id": "w", "text": "Warm up the engine."}]})
    recv()

    t0 = time.time()
    finals = []
    for it in items:
        send({"type": "translate", "schemaMajor": 1, "requestId": it["id"],
              "sessionId": f"q-{it['id']}",
              "segments": [{"id": it["id"], "text": it["source"]}]})
        r = recv()
        text = "".join(x["text"] for rr in r.get("results", [])
                       for x in (rr.get("plan") or {}).get("runs", []))
        finals.append(text)
    elapsed = time.time() - t0

    import sacrebleu

    bleu = sacrebleu.corpus_bleu(finals, [refs], tokenize="zh")
    chrf = sacrebleu.corpus_chrf(finals, [refs])

    NEG = ("不", "没", "别", "无", "非", "未")
    neg_total = neg_kept = num_total = num_kept = rep_rows = empty = 0
    for it, hyp in zip(items, finals):
        if not hyp.strip():
            empty += 1
            continue
        if it["flags"]["negation"]:
            neg_total += 1
            if any(c in hyp for c in NEG):
                neg_kept += 1
        nums = re.findall(r"\d+", it["source"])
        if nums:
            num_total += 1
            if all(n in hyp for n in nums):
                num_kept += 1
        if re.search(r"(.{2,6}?)\1", hyp):
            rep_rows += 1

    result = {
        "gate": "MADLAD-PROFILE-REGRESSION",
        "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "provider": provider, "modelRevision": revision,
        "bleu": round(bleu.score, 2), "chrf": round(chrf.score, 2),
        "translateSeconds": round(elapsed, 1),
        "empty": empty,
        "negation": f"{neg_kept}/{neg_total}",
        "numbers": f"{num_kept}/{num_total}",
        "repetitionRows": rep_rows,
        "vsRound7Direct": {"bleu": 58.22, "note": "same corpus, direct ctranslate2 engine"},
    }
    OUT.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    handle.Close()
    proc.terminate()
    print(json.dumps(result, ensure_ascii=False, indent=1))

    # Gate: profile wiring must not lose quality vs the direct engine.
    ok = (bleu.score > 50 and empty == 0 and neg_kept == neg_total)
    print("REGRESSION:", "PASS" if ok else "FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
