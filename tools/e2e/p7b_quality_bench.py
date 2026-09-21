#!/usr/bin/env python3
"""P7B automated translation-quality benchmark.

Runs every translatable golden segment (seed corpus SHOULD_TRANSLATE
entries with reference translations + subtitle FINAL texts with
expected finalMeaning) through the REAL desktop pipeline — broker pipe
(named pipe, embedded CT2 opus-mt-en-zh int8) — and scores the
assembled output with sacrebleu (corpus BLEU + chrF, zh tokenizer).

This is the ENGINEERING part of P7B: automated metrics with versioned
signatures. The >=100-segment human bilingual blind review is P7D and
stays not-run until real reviewers exist (docs/15).

Usage: runtime-data/p2-tools-venv/Scripts/python.exe tools/e2e/p7b_quality_bench.py
"""
from __future__ import annotations

import json
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/e2e"))

BROKER = ROOT / "target/debug/ambient-broker.exe"
PIPE = "ambient-translate-p7b-quality"
SEED = ROOT / "tests/golden/segments.seed.jsonl"
SUBTITLE = ROOT / "tests/golden/subtitle-sequences.json"
OUT = ROOT / "runtime-data/smoke/p7b-quality-bench.json"


def load_segments() -> list[dict]:
    """Golden segments with references: seed SHOULD_TRANSLATE + subtitle finals."""
    out: list[dict] = []
    buf = ""
    for line in SEED.read_text(encoding="utf-8").splitlines():
        buf += line + "\n"
        try:
            d = json.loads(buf)
        except json.JSONDecodeError:
            continue
        buf = ""
        if d.get("expectedAction") == "SHOULD_TRANSLATE" and d.get("referenceTranslations"):
            out.append(
                {
                    "id": d["id"],
                    "source": d["rawText"],
                    "refs": d["referenceTranslations"],
                    "group": f"seed:{d.get('category', '?')}",
                }
            )
    sub = json.loads(SUBTITLE.read_text(encoding="utf-8"))
    for case in sub.get("cases", []):
        finals = [e for e in case.get("events", []) if e.get("kind") == "FINAL"]
        ref = case.get("expected", {}).get("finalMeaning")
        if finals and ref:
            out.append(
                {
                    "id": case["id"],
                    "source": finals[-1]["text"],
                    "refs": [ref],
                    "group": "subtitle:final",
                }
            )
    # Expanded P7B corpus (>=100 segments + >=50 subtitle lines).
    expanded = ROOT / "tests/golden/p7b-quality-expanded.jsonl"
    if expanded.exists():
        for line in expanded.read_text(encoding="utf-8").splitlines():
            d = json.loads(line)
            out.append({"id": d["id"], "source": d["source"], "refs": [d["reference"]], "group": d["layer"]})
    return out


def main() -> int:
    import win32file
    import sacrebleu

    segments = load_segments()
    print(f"segments with references: {len(segments)}")

    proc = subprocess.Popen(
        [str(BROKER), "--serve-pipe", PIPE],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    pipe_full = f"\\\\.\\pipe\\{PIPE}"
    handle = None
    for _ in range(100):
        try:
            handle = win32file.CreateFile(
                pipe_full,
                win32file.GENERIC_READ | win32file.GENERIC_WRITE,
                0,
                None,
                win32file.OPEN_EXISTING,
                0,
                None,
            )
            break
        except Exception:
            time.sleep(0.1)
    if handle is None:
        proc.kill()
        raise SystemExit("could not connect to broker pipe")

    def send(msg: dict) -> None:
        data = json.dumps(msg).encode("utf-8")
        win32file.WriteFile(handle, len(data).to_bytes(4, "little") + data)

    def recv() -> dict:
        hdr = win32file.ReadFile(handle, 4)[1]
        n = int.from_bytes(hdr, "little")
        chunks = []
        got = 0
        while got < n:
            chunk = win32file.ReadFile(handle, n - got)[1]
            chunks.append(chunk)
            got += len(chunk)
        return json.loads(b"".join(chunks).decode("utf-8"))

    def seg_wire(sid: str, text: str) -> list:
        # Pipe protocol: simplified {id, text} segments — same shape the
        # extension background and the P6 harness send.
        return [{"id": sid, "text": text}]

    send({"type": "hello", "schemaMajor": 1, "requestId": "h"})
    caps = recv()
    print("provider:", caps.get("providerId"), caps.get("modelRevision"), "offline:", caps.get("offline"))

    # Warm-up (excluded) — cold start otherwise dominates (see P6 evidence).
    for w in ("Warm up the engine.", "Second warm up sentence for the model."):
        send({"type": "translate", "schemaMajor": 1, "requestId": "warm", "sessionId": "p7b-warmup", "segments": seg_wire("w", w)})
        recv()

    rows = []
    for i, s in enumerate(segments):
        rid = f"q{i}"
        sess = f"p7b-q{i}"
        send({"type": "translate", "schemaMajor": 1, "requestId": rid, "sessionId": sess, "segments": seg_wire(s["id"], s["source"])})
        reply = recv()
        hyp = ""
        action = ""
        for r in reply.get("results", []):
            action = r.get("action", "")
            plan = r.get("plan")
            if plan:
                hyp = "".join(run["text"] for run in plan.get("runs", []))
        rows.append({"id": s["id"], "group": s["group"], "source": s["source"], "hypothesis": hyp, "action": action, "refs": s["refs"]})

    send({"type": "shutdown", "schemaMajor": 1, "requestId": "bye"})
    try:
        recv()
    except Exception:
        pass
    handle.Close()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.terminate()

    translated = [r for r in rows if r["hypothesis"].strip()]
    hyps = [r["hypothesis"] for r in translated]
    refs = [[r["refs"][j] for r in translated] for j in range(1)]  # first ref per segment
    multi_refs = []
    max_refs = max(len(r["refs"]) for r in translated) if translated else 0
    for j in range(max_refs):
        col = [r["refs"][j] if j < len(r["refs"]) else "" for r in translated]
        if any(col):
            multi_refs.append(col)

    bleu = sacrebleu.corpus_bleu(hyps, multi_refs, tokenize="zh")
    chrf = sacrebleu.corpus_chrf(hyps, multi_refs, char_order=6, word_order=0, beta=2)

    result = {
        "gate": "P7B-QUALITY-BENCH",
        "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "provider": caps.get("providerId"),
        "modelRevision": caps.get("modelRevision"),
        "offline": caps.get("offline"),
        "metrics": {
            "bleu": {"score": round(bleu.score, 2), "signature": bleu.format()},
            "chrf": {"score": round(chrf.score, 2), "signature": f"chrF2 (char_order=6, word_order=0, beta=2)"},
        },
        "sacrebleuVersion": sacrebleu.__version__,
        "tokenizer": "zh",
        "segmentCount": {"total": len(rows), "translated": len(translated), "keptOrBlocked": len(rows) - len(translated)},
        "byGroup": {},
        "samples": rows[:5] + rows[-5:],
        "allRows": rows,
    }
    groups: dict[str, list] = {}
    for r in translated:
        groups.setdefault(r["group"].split(":")[0], []).append(r)
    for g, items in groups.items():
        gh = [r["hypothesis"] for r in items]
        gr = [[r["refs"][0] for r in items]]
        gb = sacrebleu.corpus_bleu(gh, gr, tokenize="zh")
        gc = sacrebleu.corpus_chrf(gh, gr)
        result["byGroup"][g] = {"n": len(items), "bleu": round(gb.score, 2), "chrf": round(gc.score, 2)}

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps({k: result[k] for k in ("metrics", "segmentCount", "byGroup")}, ensure_ascii=False, indent=1))
    print(f"-> {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
