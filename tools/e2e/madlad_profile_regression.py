#!/usr/bin/env python3
"""MADLAD QUALITY-profile regression scorer (closure A9).

The translation pass now runs in-process in Rust (see
runtime/broker/tests/madlad_profile_regression.rs -- the environment
lost cross-process named-pipe client access on 2026-09-26; in-process
pipes verified working). This script scores the emitted
runtime-data/smoke/madlad-profile-rows.json:

  BLEU / chrF (zh tokenizer), negation, numbers, protection
  integrity, fallback-ladder engagement, zh-Hans consistency.

Gate (A10):
  Protection Integrity = 100%          (both corpora)
  no empty outputs, all negation kept
  BLEU on the 122-corpus back near the direct baseline (58.22);
  no structural 58 -> 1 collapse.
"""
from __future__ import annotations

import json
import re
import sys
import time
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ROWS = ROOT / "runtime-data/smoke/madlad-profile-rows.json"
OUT = ROOT / "runtime-data/smoke/madlad-profile-regression.json"


def score(label: str, pack: dict) -> tuple[dict, bool]:
    import sacrebleu
    rows = pack["rows"]
    hyps = [r["output"] for r in rows]
    refs = [r["reference"] for r in rows]
    bleu = sacrebleu.corpus_bleu(hyps, [refs], tokenize="zh")
    chrf = sacrebleu.corpus_chrf(hyps, [refs])

    NEG = ("不", "没", "别", "无", "非", "未")
    neg_total = neg_kept = num_total = num_kept = empty = 0
    integrity_total = integrity_ok = 0
    fb_reasons = Counter()
    for r, it_flags, src in zip(rows, [r["flags"] for r in rows], [r["source"] for r in rows]):
        if not r["output"].strip():
            empty += 1
        if it_flags.get("negation"):
            neg_total += 1
            if any(c in r["output"] for c in NEG):
                neg_kept += 1
        nums = re.findall(r"\d+", src)
        if nums:
            num_total += 1
            if all(n in r["output"] for n in nums):
                num_kept += 1
        for sp in r["spans"]:
            integrity_total += 1
            if sp in r["output"]:
                integrity_ok += 1
        if r["usedFallback"]:
            fb_reasons[(r["fallbackReason"] or "?").split(" ")[0]] += 1

    rep_rows = sum(1 for h in hyps if re.search(r"(.{2,6}?)\1", h))
    trad = set("們說對時來過還現發間業務與電腦網絡視訊")
    trad_rows = sum(1 for h in hyps if any(c in h for c in trad))

    ok = (integrity_ok == integrity_total and empty == 0
          and neg_kept == neg_total and trad_rows == 0)
    rep = {
        "n": len(rows),
        "bleu": round(bleu.score, 2),
        "chrf": round(chrf.score, 2),
        "translateSeconds": pack.get("translateSeconds"),
        "providerCalls": pack.get("providerCalls"),
        "empty": empty,
        "negation": f"{neg_kept}/{neg_total}",
        "numbers": f"{num_kept}/{num_total}",
        "protectionIntegrity": f"{integrity_ok}/{integrity_total}",
        "fallbackSegments": sum(fb_reasons.values()),
        "fallbackReasons": dict(fb_reasons),
        "repetitionRows": rep_rows,
        "traditionalCharRows": trad_rows,
        "rows": rows,
    }
    return rep, ok


def main() -> int:
    data = json.loads(ROWS.read_text(encoding="utf-8"))
    report = {}
    gate_ok = True
    for label, pack in data["corpora"].items():
        rep, ok = score(label, pack)
        report[label] = rep
        gate_ok = gate_ok and ok
        print(label, {k: v for k, v in rep.items() if k != "rows"})

    bleu122 = report["p7b122"]["bleu"]
    verdict = {
        "gate": "MADLAD-PROFILE-REGRESSION",
        "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "transport": "in-process Rust driver (cross-process named pipe unavailable in env since 2026-09-26)",
        "provider": data["provider"], "modelRevision": data["modelRevision"],
        "codec": data["codec"], "batchSize": data["batchSize"],
        **{k: {kk: vv for kk, vv in v.items() if kk != "rows"} for k, v in report.items()},
        "vsRound7Direct": {"bleu": 58.22, "note": "same 122 corpus, direct ctranslate2 engine, round 7"},
    }
    passed = gate_ok and bleu122 > 45
    verdict["verdict"] = "PASS" if passed else "FAIL"
    OUT.write_text(json.dumps(verdict, ensure_ascii=False, indent=2), encoding="utf-8")
    print("REGRESSION:", verdict["verdict"])
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
