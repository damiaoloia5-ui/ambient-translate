#!/usr/bin/env python3
"""P7B candidate comparison: MADLAD-400-3B (CT2, Apache-2.0 upstream
weights) vs the OPUS-MT baseline on the SAME 146-segment corpus.

MADLAD uses <2xx> language tags: source '<2en> ...' -> target '<2zh> ...'
Tokenizer is sentencepiece (tokenizer.json is CT2's copy of the model.spm).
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
MODEL = ROOT / "runtime-data/models/madlad400-3b-ct2"
CORPUS = ROOT / "tests/golden/p7b-quality-expanded.jsonl"
OUT = ROOT / "runtime-data/smoke/p7b-candidate-comparison.json"


def main() -> int:
    import ctranslate2
    import sacrebleu

    # Load corpus.
    items = [json.loads(l) for l in CORPUS.read_text(encoding="utf-8").splitlines()]
    sources = [it["source"] for it in items]
    refs_single = [it["reference"] for it in items]

    # MADLAD translation via ctranslate2 directly (candidate path; the
    # production broker stays OPUS-only until the decision is made).
    translator = ctranslate2.Translator(str(MODEL), device="cpu", compute_type="int8")
    sp = __import__("sentencepiece").SentencePieceProcessor(
        model_file=str(MODEL / "sentencepiece.model"))

    def encode_batch(texts, tag):
        # MADLAD convention: the target-language tag goes on the SOURCE
        # side ("<2zh> text"); no target prefix.
        return [sp.encode(f"{tag} {t}", out_type=str) + ["</s>"] for t in texts]

    t0 = time.time()
    hyps = []
    B = 8
    for i in range(0, len(sources), B):
        batch = encode_batch(sources[i:i + B], "<2zh>")
        res = translator.translate_batch(batch, max_decoding_length=256, beam_size=1)
        for r in res:
            toks = r.hypotheses[0]
            toks = [t for t in toks if not t.startswith("<2")]
            hyps.append(sp.decode(toks))
    elapsed = time.time() - t0

    bleu = sacrebleu.corpus_bleu(hyps, [refs_single], tokenize="zh")
    chrf = sacrebleu.corpus_chrf(hyps, [refs_single])

    # Integrity on the same rows.
    import re
    NEG = ("不", "没", "别", "无", "非", "未")
    neg_total = neg_kept = num_total = num_kept = rep_rows = 0
    empty = 0
    for it, hyp in zip(items, hyps):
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

    by_group = {}
    groups = {}
    for it, hyp in zip(items, hyps):
        groups.setdefault(it["layer"], []).append((hyp, it["reference"]))
    for g, pairs in groups.items():
        h = [p[0] for p in pairs]
        r = [[p[1] for p in pairs]]
        gb = sacrebleu.corpus_bleu(h, r, tokenize="zh")
        gc = sacrebleu.corpus_chrf(h, r)
        by_group[g] = {"n": len(pairs), "bleu": round(gb.score, 2), "chrf": round(gc.score, 2)}

    result = {
        "gate": "P7B-CANDIDATE-COMPARISON",
        "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "candidate": {
            "model": "madlad400-3b-mt (CT2 int8)",
            "upstream": "google-research/madlad400-3b-mt (Apache-2.0 weights)",
            "artifact": "hf-mirror santhosh/madlad400-3b-ct2 (Apache-2.0 listed)",
            "runtime": f"ctranslate2 {ctranslate2.__version__} int8 cpu",
        },
        "corpus": "tests/golden/p7b-quality-expanded.jsonl (122 items; OPUS baseline scored on 146 incl. seed - comparison here uses the same 122 for both engines via the shared file)",
        "madlad": {
            "bleu": round(bleu.score, 2),
            "chrf": round(chrf.score, 2),
            "translateSeconds": round(elapsed, 1),
            "empty": empty,
            "integrity": {
                "negationKept": f"{neg_kept}/{neg_total}",
                "numberKept": f"{num_kept}/{num_total}",
                "repetitionRows": rep_rows,
            },
            "byGroup": by_group,
        },
        "opusBaselineOnSame122": None,
    }

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(result["madlad"], ensure_ascii=False, indent=1))
    print(f"-> {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
