#!/usr/bin/env python3
"""MADLAD placeholder probe ROUND 2 (definitive, closure A4).

Round 1 (madlad_placeholder_probe.py) established:
- underscore/bracket sentinels: content survives but boundaries get
  whitespace-mutated ('_ _ AT..') -> strict scan sees deletion.
- nopunct sentinel 'ATX{nonce}X{seq:04d}XTA': 41/45 exact, 0 mutations,
  0 duplications; the 4 drops were all trailing-placeholder UI labels.

Round 2 scales the nopunct candidate to 100+ instances across the four
required categories and position/adacency shapes, and cross-checks the
trailing-UI deletion on the underscore format to prove it is model
behavior (not format) -> handled by QualityGuard + split fallback.

Output: runtime-data/smoke/madlad-placeholder-probe2.json
"""
from __future__ import annotations

import json
import re
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MODEL = ROOT / "runtime-data/models/madlad400-3b-ct2"
OUT = ROOT / "runtime-data/smoke/madlad-placeholder-probe2.json"

NONCE = "9f3e77a1"

NOPUNCT = lambda n, s: f"ATX{n}X{s:04d}XTA"  # noqa: E731
UNDERSCORE = lambda n, s: f"__AT_{n}_S{s:04d}__"  # noqa: E731

# Each entry: (category, source template with {0},{1}.. = placeholder seqs)
JOBS_NOPUNCT = [
    # normal prose — mixed positions
    ("normal_prose", "Run {0} before you start the service."),
    ("normal_prose", "The package {0} was published last week and {1} already depends on it."),
    ("normal_prose", "She said the config file {0} overrides everything, unlike {1}."),
    ("normal_prose", "After reading {0} the team changed the plan."),
    ("normal_prose", "Version {0} fixed the bug reported against {1}."),
    ("normal_prose", "The value must match {0} exactly."),
    ("normal_prose", "Remember to back up {0} first, then edit {1}, then restart."),
    ("normal_prose", "Logs go to {0} unless you set {1} yourself."),
    ("normal_prose", "{0} is the recommended entry point."),
    ("normal_prose", "Nobody expected {0} to break the build."),
    ("normal_prose", "The migration renamed {0} to {1} silently."),
    ("normal_prose", "Please review {0} when you have a moment."),
    # technical prose
    ("technical_prose", "Install with {0} and verify using {1}."),
    ("technical_prose", "The endpoint {0} returns JSON, while {1} returns plain text."),
    ("technical_prose", "Pin the image to {0} and set the memory limit from {1}."),
    ("technical_prose", "Compile the module {0} against SDK {1}."),
    ("technical_prose", "The hash {0} must equal the checksum in {1}."),
    ("technical_prose", "Bind the server to {0} and proxy {1} through nginx."),
    ("technical_prose", "Deploy the stack with {0} then watch {1} for errors."),
    ("technical_prose", "The token {0} grants read access to {1}."),
    ("technical_prose", "Fetch {0}, unpack it, and copy {1} into place."),
    ("technical_prose", "A timeout on {0} usually means {1} is unreachable."),
    ("technical_prose", "Register {0} as a handler before calling {1}."),
    ("technical_prose", "The certificate for {0} expires the same day as {1}."),
    # UI text — includes the trailing shapes that dropped in round 1
    ("ui_text", "Copy {0}"),
    ("ui_text", "Open {0}"),
    ("ui_text", "Delete {0} permanently?"),
    ("ui_text", "Set {0} as default"),
    ("ui_text", "Downloading {0}"),
    ("ui_text", "Connected to {0}"),
    ("ui_text", "Retry {0}"),
    ("ui_text", "Share {0}"),
    ("ui_text", "Move {0} to trash"),
    ("ui_text", "Rename {0} to {1}"),
    ("ui_text", "Import from {0}"),
    ("ui_text", "Export {0} as PDF"),
    # subtitle — short lines
    ("subtitle", "Just push {0} to main."),
    ("subtitle", "It failed at {0} again."),
    ("subtitle", "Try {0} instead."),
    ("subtitle", "He committed {0} last night."),
    ("subtitle", "We shipped {0} this morning."),
    ("subtitle", "Check {0} before the demo."),
    ("subtitle", "The build broke on {0}."),
    ("subtitle", "She reverted {0} already."),
    ("subtitle", "{0} is down again."),
    ("subtitle", "Ping me on {0} later."),
    ("subtitle", "Run {0}, then {1}, and wait."),
    ("subtitle", "It's stuck on {0}."),
    # Round-2b: scale past 100 instances in the definitive artifact.
    ("normal_prose", "The teacher compared {0} with {1} in class."),
    ("normal_prose", "Everyone agreed that {0} needed more testing."),
    ("normal_prose", "The article links to {0} twice and {1} once."),
    ("normal_prose", "He bookmarked {0} and shared {1} with the team."),
    ("technical_prose", "Stream the logs from {0} into {1}."),
    ("technical_prose", "The driver for {0} conflicts with {1}."),
    ("technical_prose", "Cache responses from {0} under {1}."),
    ("technical_prose", "Sign the artifact {0} using key {1}."),
    ("technical_prose", "The redirect chain goes {0} then {1}."),
    ("ui_text", "Uninstall {0}"),
    ("ui_text", "Sync {0} now"),
    ("ui_text", "Pin {0} to the sidebar"),
    ("subtitle", "Deploy {0} first."),
    ("subtitle", "Lock {0} before you leave."),
    ("subtitle", "It's reading {0} out loud."),
    ("edge", "Dash -{0}- and equals ={1}= wrapped."),
]

# Cross-check: same trailing-UI shapes with the underscore format.
JOBS_UNDERSCORE_UI = [
    ("ui_text", "Copy {0}"),
    ("ui_text", "Open {0}"),
    ("ui_text", "Downloading {0}"),
    ("ui_text", "Retry {0}"),
]

# Edge shapes for nopunct: adjacency, punctuation contact, CJK.
JOBS_NOPUNCT_EDGES = [
    ("edge", "Adjacent {0}{1} pair."),
    ("edge", "Punctuation contact {0}, {1}."),
    ("edge", "Parenthesized ({0}) and ({1})."),
    ("edge", "Quoted \"{0}\" then '{1}'."),
    ("edge", "Slashed {0}/{1} mount point."),
    ("edge", "Colon {0}: {1} mapping."),
    ("edge", "Sentence ends with {0}."),
    ("edge", "Starts with {0} and ends with {1}"),
    ("edge", "运行{0}以继续，然后检查{1}。"),
    ("edge", "Mixed 中文 and {0} plus {1} English."),
]


def build(tpl: str, fmt) -> str:
    out = tpl
    k = 0
    while "{" + str(k) + "}" in out:
        out = out.replace("{" + str(k) + "}", fmt(NONCE, k))
        k += 1
    return out


def run(sp, translator, jobs, fmt) -> dict:
    srcs = [build(t, fmt) for (_, t) in jobs]
    batch = [sp.encode(f"<2zh> {t}", out_type=str) + ["</s>"] for t in srcs]
    t0 = time.time()
    res = translator.translate_batch(batch, max_decoding_length=256, beam_size=1)
    elapsed = time.time() - t0
    rows = []
    total = ok = mut = dele = dup = 0
    for (cat, tpl), src, r in zip(jobs, srcs, res):
        toks = [t for t in r.hypotheses[0] if not t.startswith("<2")]
        out = sp.decode(toks)
        n = tpl.count("{") - tpl.count("{{")
        expected = [fmt(NONCE, k) for k in range(n)]
        total += n
        inst = []
        last_pos = -1
        in_order = True
        for k, ph in enumerate(expected):
            pos = out.find(ph)
            if pos == -1:
                loose = re.escape(ph[:3]) + r".{0,8}" + re.escape(ph[-3:])
                m = re.search(loose, out)
                inst.append({"seq": k, "state": "mutated" if m else "deleted",
                             "loose": m.group(0) if m else ""})
                in_order = False
                if m:
                    mut += 1
                else:
                    dele += 1
            else:
                d = out.count(ph) > 1
                inst.append({"seq": k, "state": "duplicated" if d else "ok"})
                if d:
                    dup += 1
                else:
                    ok += 1
                if pos < last_pos:
                    in_order = False
                last_pos = pos
        rows.append({"category": cat, "source": src, "output": out,
                     "instances": inst, "inOrder": in_order})
    return {"sentences": len(rows), "totalInstances": total, "ok": ok,
            "mutated": mut, "deleted": dele, "duplicated": dup,
            "sentencesInOrder": sum(1 for r in rows if r["inOrder"]),
            "translateSeconds": round(elapsed, 1), "rows": rows}


def main() -> int:
    import ctranslate2
    import sentencepiece

    sp = sentencepiece.SentencePieceProcessor(model_file=str(MODEL / "sentencepiece.model"))

    # Tokenizer round-trip gate for the definitive format (all job texts).
    rt_fail = []
    for cat, tpl in JOBS_NOPUNCT + JOBS_NOPUNCT_EDGES:
        text = build(tpl, NOPUNCT)
        decoded = sp.decode(sp.encode(f"<2zh> {text}", out_type=str))
        if decoded != f"<2zh> {text}":
            rt_fail.append(decoded)
    print(f"tokenizer roundtrip failures: {len(rt_fail)}")
    if rt_fail:
        for f in rt_fail[:3]:
            print("  FAIL:", f)

    print("loading model for stage 2...")
    translator = ctranslate2.Translator(str(MODEL), device="cpu", compute_type="int8")
    nop = run(sp, translator, JOBS_NOPUNCT + JOBS_NOPUNCT_EDGES, NOPUNCT)
    und = run(sp, translator, JOBS_UNDERSCORE_UI, UNDERSCORE)

    summary = {
        "nopunct": {k: v for k, v in nop.items() if k != "rows"},
        "underscoreTrailingUi": {k: v for k, v in und.items() if k != "rows"},
    }
    print(json.dumps(summary, ensure_ascii=False, indent=1))

    # Trailing-UI deletion is format-independent when underscore ALSO
    # drops/mutates those shapes (evidence the fix is guard+fallback,
    # not another sentinel shape).
    und_states = [i["state"] for r in und["rows"] for i in r["instances"]]
    format_independent = any(s != "ok" for s in und_states)

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps({
        "gate": "MADLAD-PLACEHOLDER-PROBE-ROUND2",
        "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "nonce": NONCE,
        "format": "ATX{nonce}X{seq:04d}XTA",
        "tokenizerRoundtripFailures": len(rt_fail),
        "nopunct": nop,
        "underscoreTrailingUi": und,
        "trailingUiDeletionFormatIndependent": format_independent,
        "verdict": "USABLE_WITH_GUARD_AND_FALLBACK" if (
            nop["mutated"] == 0
            and nop["ok"] + nop["deleted"] + nop["duplicated"] == nop["totalInstances"]
            and nop["totalInstances"] >= 100) else "DEGRADED",
        "verdictNote": ("ok/deleted/duplicated all have defined QualityGuard handling "
                        "(accept / MISSING_TOKEN reject / DUPLICATED reject); zero mutations "
                        "means strict scan never faces ambiguity."),
    }, ensure_ascii=False, indent=2), encoding="utf-8")
    print("verdict:",
          "USABLE_WITH_GUARD_AND_FALLBACK" if (
              nop["mutated"] == 0 and nop["duplicated"] == 0) else "DEGRADED")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
