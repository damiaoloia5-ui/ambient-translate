#!/usr/bin/env python3
"""MADLAD protected-span placeholder probe (closure task A3/A4).

Stage 1 (fast, tokenizer only): candidate placeholder formats must
round-trip byte-exactly through the MADLAD sentencepiece tokenizer
(encode -> piece ids -> decode), the way the broker feeds them.

Stage 2 (model): formats surviving stage 1 are embedded 100+ times
across four text categories (normal prose, technical prose, UI text,
subtitle text) and pushed through the real MADLAD-400-3B CT2 engine.
Per instance we record survival / ordering / duplication / deletion /
mutation so the codec + QualityGuard policy can be chosen from data,
not assumption.

Output: runtime-data/smoke/madlad-placeholder-probe.json
"""
from __future__ import annotations

import json
import re
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MODEL = ROOT / "runtime-data/models/madlad400-3b-ct2"
OUT = ROOT / "runtime-data/smoke/madlad-placeholder-probe.json"

NONCE = "1a2b3c4d"

# Candidate ASCII / tokenizer-safe formats. Each is a callable
# (nonce, seq) -> placeholder string. Chosen to cover: underscore
# sentinels (task brief), bracket sentinels, and a no-punctuation
# sentinel as the most conservative fallback.
FORMATS = {
    "underscore": lambda n, s: f"__AT_{n}_S{s:04d}__",
    "bracket": lambda n, s: f"[[AT{n}S{s:04d}]]",
    "nopunct": lambda n, s: f"ATX{n}X{s:04d}XTA",
}

# Stage-2 sentence templates by category. Each {p} is one placeholder
# instance; per-sentence instance count varies 1-3 to exercise
# ordering and adjacency.
TEMPLATES = {
    "normal_prose": [
        "Run {p} before you start the service.",
        "The package {p} was published last week and {p} already depends on it.",
        "She said the config file {p} overrides everything, unlike {p}.",
        "After reading {p} the team changed the plan.",
        "Version {p} fixed the bug reported against {p}.",
        "The value must match {p} exactly.",
        "Remember to back up {p} first, then edit {p}, then restart.",
        "Logs go to {p} unless you set {p} yourself.",
    ],
    "technical_prose": [
        "Install with {p} and verify using {p}.",
        "The endpoint {p} returns JSON, while {p} returns plain text.",
        "Pin the image to {p} and set the memory limit from {p}.",
        "Compile the module {p} against SDK {p}.",
        "The hash {p} must equal the checksum in {p}.",
        "Bind the server to {p} and proxy {p} through nginx.",
        "Deploy the stack with {p} then watch {p} for errors.",
        "The token {p} grants read access to {p}.",
    ],
    "ui_text": [
        "Copy {p}",
        "Open {p}",
        "Delete {p} permanently?",
        "Set {p} as default",
        "Downloading {p}",
        "Connected to {p}",
        "Retry {p}",
        "Share {p}",
    ],
    "subtitle": [
        "Just push {p} to main.",
        "It failed at {p} again.",
        "Try {p} instead.",
        "He committed {p} last night.",
        "We shipped {p} this morning.",
        "Check {p} before the demo.",
        "The build broke on {p}.",
        "She reverted {p} already.",
    ],
}


def spm_roundtrip(sp, text: str):
    ids = sp.encode(f"<2zh> {text}", out_type=int)
    pieces = [sp.id_to_piece(i) for i in ids]
    decoded = sp.decode(pieces)
    return pieces, decoded


def stage1(sp) -> dict:
    """Every format must round-trip byte-exactly in every context
    shape (start / middle / end / adjacent pair)."""
    report = {}
    for name, fmt in FORMATS.items():
        p1 = fmt(NONCE, 0)
        p2 = fmt(NONCE, 1)
        cases = {
            "start": f"{p1} starts the line.",
            "middle": f"Run {p1} before you start.",
            "end": f"Ends with {p1}",
            "adjacent_pair": f"From {p1}{p2} both.",
            "pair_spaced": f"From {p1} and {p2} both.",
            "cjk_adjacent": f"运行{p1}以继续。",
        }
        ok = True
        detail = {}
        for cname, text in cases.items():
            pieces, decoded = spm_roundtrip(sp, text)
            exact = decoded == f"<2zh> {text}" or decoded == text
            # Record the exact shape for debugging.
            detail[cname] = {
                "exact": exact,
                "decoded": decoded if not exact else "",
            }
            if not exact:
                ok = False
        report[name] = {"roundtripExact": ok, "cases": detail}
    return report


def stage2(sp, translator, formats: dict) -> dict:
    """Translate every template for each surviving format; verify per
    placeholder instance."""
    report = {}
    for name, fmt in formats.items():
        rows = []
        # Build jobs: one template instance per job.
        jobs = []
        for cat, templates in TEMPLATES.items():
            for ti, tpl in enumerate(templates):
                # 1-3 instances depending on the {p} count present.
                # sequential replace: {p} #k gets placeholder seq k
                parts = tpl.split("{p}")
                text = parts[0]
                for k in range(1, len(parts)):
                    text += fmt(NONCE, k - 1) + parts[k]
                jobs.append((cat, ti, tpl.count("{p}"), text))

        batch = [sp.encode(f"<2zh> {t}", out_type=str) + ["</s>"] for (_, _, _, t) in jobs]
        t0 = time.time()
        res = translator.translate_batch(batch, max_decoding_length=256, beam_size=1)
        elapsed = time.time() - t0

        total_instances = 0
        for (cat, ti, n_inst, src), r in zip(jobs, res):
            toks = [t for t in r.hypotheses[0] if not t.startswith("<2")]
            out = sp.decode(toks)
            expected = [fmt(NONCE, k) for k in range(n_inst)]
            total_instances += n_inst
            per_inst = []
            all_in_order = True
            last_pos = -1
            for k, ph in enumerate(expected):
                pos = out.find(ph)
                if pos == -1:
                    # Mutation scan: same skeleton, altered digits/chars?
                    loose = re.escape(ph[:6]) + r".{0,4}" + re.escape(ph[-6:])
                    m = re.search(loose, out)
                    per_inst.append({
                        "seq": k, "state": "mutated" if m else "deleted",
                        "loose": m.group(0) if m else "",
                    })
                    all_in_order = False
                else:
                    if pos < last_pos:
                        all_in_order = False
                    last_pos = pos
                    dup = out.count(ph) > 1
                    per_inst.append({"seq": k, "state": "duplicated" if dup else "ok"})
            rows.append({
                "category": cat, "source": src, "output": out,
                "instances": per_inst, "inOrder": all_in_order,
            })
        states = [i["state"] for r in rows for i in r["instances"]]
        report[name] = {
            "sentences": len(rows),
            "totalInstances": total_instances,
            "ok": states.count("ok"),
            "mutated": states.count("mutated"),
            "deleted": states.count("deleted"),
            "duplicated": states.count("duplicated"),
            "sentenceInOrder": sum(1 for r in rows if r["inOrder"]),
            "translateSeconds": round(elapsed, 1),
            "rows": rows,
        }
    return report


def main() -> int:
    import ctranslate2
    import sentencepiece

    sp = sentencepiece.SentencePieceProcessor(model_file=str(MODEL / "sentencepiece.model"))

    s1 = stage1(sp)
    surviving = {n: f for n, f in FORMATS.items() if s1[n]["roundtripExact"]}
    print("stage1:", {n: v["roundtripExact"] for n, v in s1.items()})
    if not surviving:
        OUT.parent.mkdir(parents=True, exist_ok=True)
        OUT.write_text(json.dumps({"stage1": s1, "stage2": None,
                                   "verdict": "NO_FORMAT_ROUNTRIPS"},
                                  ensure_ascii=False, indent=2), encoding="utf-8")
        print("no format round-trips; aborting stage2")
        return 1

    print(f"stage2 formats: {list(surviving)} (loading model...)")
    translator = ctranslate2.Translator(str(MODEL), device="cpu", compute_type="int8")
    s2 = stage2(sp, translator, surviving)

    # Verdict per format: usable when every instance is ok (survival
    # AND order AND no dup). Anything else must be guard-rejectable,
    # which the scan design already ensures.
    verdict = {}
    for name, r in s2.items():
        usable = (r["ok"] == r["totalInstances"]
                  and r["sentenceInOrder"] == r["sentences"])
        verdict[name] = "USABLE" if usable else "DEGRADED"
    print(json.dumps({k: {kk: v for kk, v in r.items() if kk != "rows"}
                      for k, r in s2.items()}, ensure_ascii=False, indent=1))
    print("verdict:", verdict)

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps({
        "gate": "MADLAD-PLACEHOLDER-PROBE",
        "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "nonce": NONCE,
        "stage1": s1,
        "stage2": s2,
        "verdict": verdict,
    }, ensure_ascii=False, indent=2), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
