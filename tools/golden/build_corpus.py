#!/usr/bin/env python3
"""Golden corpus builder.

Reads hand-authored marker files (tests/golden/authored/*.jsonl) and
emits contract-shaped JSONL with **computed UTF-8 byte offsets** for
protected spans. The byte offsets come from a plain deterministic
encoder at authoring time — never from the engine under test; the Rust
gate re-validates every span (boundary, slice equality, overlap), so
authoring mistakes fail the build instead of silently passing.

Marker entry format (one JSON object per line):
{
  "id": "A101", "category": "keep_command", "sourceType": "DOM",
  "raw": "Run npm install before starting.",
  "spans": ["npm install|COMMAND"],          # substring|SPAN_TYPE, in order
  "fullKeep": false,                          # true => whole raw is one span
  "expect": "PARTIAL_TRANSLATE",
  "kind": "MIXED_CONTENT", "role": "BODY",
  "sensitive": "SAFE",
  "ref": ["启动项目之前，请先运行 npm install。"],   # optional reference
  "note": "optional provenance note"
}
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
AUTHORED = ROOT / "tests/golden/authored"
OUT_MAIN = ROOT / "tests/golden/corpus-main.jsonl"
OUT_HOLDOUT = ROOT / "tests/golden/corpus-holdout.jsonl"

VALID_EXPECT = {"TRANSLATE", "PARTIAL_TRANSLATE", "KEEP", "DEFER", "BLOCK"}
VALID_SENSITIVE = {"SAFE", "SENSITIVE", "UNKNOWN"}

SPAN_ID_PREFIX = "sp"


def find_span(raw: str, needle: str, from_char: int) -> tuple[int, int]:
    """Locate needle in raw at/after from_char; return UTF-8 byte offsets."""
    idx = raw.find(needle, from_char)
    if idx < 0:
        raise ValueError(f"span substring {needle!r} not found in raw {raw!r} (cursor {from_char})")
    prefix = len(raw[:idx].encode("utf-8"))
    return prefix, prefix + len(needle.encode("utf-8"))


def build_entry(e: dict, seq: int) -> dict:
    rid = e["id"]
    raw = e["raw"]
    if not raw or len(raw.encode("utf-8")) > 16384:
        raise ValueError(f"{rid}: empty or oversized raw")

    spans = []
    if e.get("fullKeep"):
        spans.append((0, len(raw.encode("utf-8")), raw, e.get("keepType", "OTHER")))
    else:
        cursor = 0  # character cursor; spans must appear in order
        for i, marker in enumerate(e.get("spans", [])):
            if "|" in marker:
                needle, stype = marker.rsplit("|", 1)
            else:
                needle, stype = marker, "OTHER"
            s, t = find_span(raw, needle, cursor)
            if raw.encode("utf-8")[s:t].decode("utf-8") != needle:
                raise ValueError(f"{rid}: slice mismatch for {needle!r}")
            spans.append((s, t, needle, stype))
            cursor = raw.index(needle, cursor) + len(needle)

    expect = e["expect"]
    if expect not in VALID_EXPECT:
        raise ValueError(f"{rid}: bad expect {expect}")

    sensitive = e.get("sensitive", "SAFE")
    if sensitive not in VALID_SENSITIVE:
        raise ValueError(f"{rid}: bad sensitive {sensitive}")

    return {
        "schemaVersion": "1.0",
        "id": rid,
        "stableKey": f"corpus:{rid}",
        "sessionId": "corpus-build",
        "documentEpoch": 1,
        "revision": 1,
        "sourceType": e.get("sourceType", "DOM"),
        "sourceLanguage": {"tag": e.get("sourceLanguage", "en"), "status": "EXPLICIT", "confidence": 1.0},
        "targetLanguage": e.get("targetLanguage", "zh-Hans"),
        "rawText": raw,
        "normalizedText": raw,
        "normalizationMap": [{"normalizedStart": 0, "normalizedEnd": len(raw.encode("utf-8")),
                              "rawStart": 0, "rawEnd": len(raw.encode("utf-8")), "kind": "IDENTITY"}],
        "semantic": {
            "kind": e.get("kind", "PROSE"),
            "role": e.get("role", "BODY"),
            "entityType": e.get("entityType"),
            "confidence": e.get("semConfidence", 1.0),
            "evidence": e.get("evidence", ["hand-authored"]),
        },
        "protectedSpans": [
            {
                "id": f"{SPAN_ID_PREFIX}{i}",
                "startByte": s,
                "endByte": t,
                "type": stype,
                "original": needle,
                "strategy": "EXACT" if stype not in ("ENTITY", "OTHER") else e.get("strategy", "EXACT"),
                "evidence": e.get("spanEvidence", ["hand-authored"]),
                "confidence": 1.0,
            }
            for i, (s, t, needle, stype) in enumerate(spans)
        ],
        "contextRef": {"groupId": e.get("group", f"doc:{rid[:4]}"), "version": 1,
                       "beforeIds": [], "afterIds": []},
        "bounds": None,
        "extractionConfidence": None,
        "transcript": None,
        "observedAtUtc": "2026-09-13T00:00:00Z",
        "capturedAtMonoMs": 0,
        "renderHint": "REPLACE_TEXT",
        "sensitive": {"status": sensitive, "reasons": e.get("sensitiveReasons", []), "scope": ""},
        "metadata": {
            "corpus.category": e["category"],
            "corpus.expect": expect,
            "corpus.provenance": e.get("note", "self-authored P1 corpus 2026-09-13"),
        },
    }


def main() -> int:
    files = sorted(AUTHORED.glob("*.jsonl"))
    if not files:
        print("no authored files", file=sys.stderr)
        return 1

    main_entries, holdout_entries = [], []
    seq = 0
    for f in files:
        for line_no, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            line = line.strip()
            if not line or line.startswith("//"):
                continue
            e = json.loads(line)
            entry = build_entry(e, seq)
            seq += 1
            if f.name.startswith("holdout"):
                holdout_entries.append((e, entry))
            else:
                main_entries.append((e, entry))

    for out, entries in ((OUT_MAIN, main_entries), (OUT_HOLDOUT, holdout_entries)):
        with out.open("w", encoding="utf-8", newline="\n") as fh:
            for e, entry in entries:
                fh.write(json.dumps(entry, ensure_ascii=False) + "\n")

    def count(entries, pred):
        return sum(1 for e, _ in entries if pred(e))

    keep = count(main_entries, lambda e: e["expect"] == "KEEP")
    mixed = count(main_entries, lambda e: e["expect"] == "PARTIAL_TRANSLATE")
    translate = count(main_entries, lambda e: e["expect"] == "TRANSLATE")
    block = count(main_entries, lambda e: e["expect"] == "BLOCK")
    print(json.dumps({
        "main": {"total": len(main_entries), "keep": keep, "mixed": mixed,
                 "translate": translate, "block": block},
        "holdout": {"total": len(holdout_entries)},
        "all": len(main_entries) + len(holdout_entries),
    }, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
