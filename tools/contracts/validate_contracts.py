#!/usr/bin/env python3
"""Contracts gate: schema syntax, corpus rebuild determinism, quotas.

Runs the corpus builder (must be idempotent: rebuilding must not change
the emitted files), checks size quotas, validates every schema file
parses as JSON Schema 2020-12, and executes the dependency direction
check. Deep per-segment validation (byte boundaries, overlaps) lives in
the Rust tests; this gate covers the artifact layer.
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCHEMA_DIR = ROOT / "core/contracts/schemas"
MAIN = ROOT / "tests/golden/corpus-main.jsonl"
HOLDOUT = ROOT / "tests/golden/corpus-holdout.jsonl"

errors: list[str] = []


def check_schemas() -> None:
    schemas = sorted(SCHEMA_DIR.glob("*.schema.json"))
    if len(schemas) < 5:
        errors.append(f"expected >=5 schema files, found {len(schemas)}")
    for s in schemas:
        try:
            doc = json.loads(s.read_text(encoding="utf-8"))
        except Exception as e:  # noqa: BLE001
            errors.append(f"{s.name}: invalid JSON: {e}")
            continue
        if doc.get("$schema") != "https://json-schema.org/draft/2020-12/schema":
            errors.append(f"{s.name}: not draft 2020-12")
        if "$id" not in doc or "type" not in doc:
            errors.append(f"{s.name}: missing $id or type")


def check_corpus_deterministic() -> None:
    before_main = MAIN.read_bytes()
    before_holdout = HOLDOUT.read_bytes()
    r = subprocess.run(
        [sys.executable, str(ROOT / "tools/golden/build_corpus.py")],
        capture_output=True, text=True, timeout=120,
    )
    if r.returncode != 0:
        errors.append(f"corpus build failed: {r.stderr.strip()}")
        return
    if MAIN.read_bytes() != before_main or HOLDOUT.read_bytes() != before_holdout:
        errors.append("corpus rebuild is not deterministic (emitted files changed)")


def check_quotas() -> None:
    counts = {"KEEP": 0, "PARTIAL_TRANSLATE": 0, "TRANSLATE": 0, "BLOCK": 0, "DEFER": 0}
    total = 0
    for line in MAIN.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        total += 1
        v = json.loads(line)
        counts[v["metadata"]["corpus.expect"]] += 1
    holdout = sum(1 for l in HOLDOUT.read_text(encoding="utf-8").splitlines() if l.strip())
    if total + holdout < 400:
        errors.append(f"corpus total {total + holdout} < 400")
    if counts["KEEP"] < 100:
        errors.append(f"KEEP {counts['KEEP']} < 100")
    if counts["PARTIAL_TRANSLATE"] < 100:
        errors.append(f"MIXED {counts['PARTIAL_TRANSLATE']} < 100")
    if holdout < 100:
        errors.append(f"holdout {holdout} < 100")


def check_dependencies() -> None:
    r = subprocess.run(
        [sys.executable, str(ROOT / "tools/gate/dependency_check.py")],
        capture_output=True, text=True, timeout=60,
    )
    if r.returncode != 0:
        errors.append(f"dependency check failed: {r.stderr.strip()}")


def main() -> int:
    check_schemas()
    check_corpus_deterministic()
    check_quotas()
    check_dependencies()
    if errors:
        for e in errors:
            print(f"ERROR: {e}", file=sys.stderr)
        return 1
    print("contracts gate: PASS (schemas, determinism, quotas, dependencies)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
