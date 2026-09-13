#!/usr/bin/env python3
"""Evidence recorder for Ambient Translate phases/gates.

Writes a unique timestamped evidence JSON under docs/evidence/.
Never overwrites an existing evidence file (the plan forbids it).

Usage:
  python tools/evidence/record_evidence.py --phase 0 --scope repository-freeze \
      --gate-status PASS \
      --commands-file run.json \
      --notes "..."
run.json format: [{"command": "...", "exitCode": 0, "logPath": "..."|null}, ...]
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE_DIR = ROOT / "docs" / "evidence"

VALID_GATES = {"PASS", "FAIL", "BLOCKED_EXTERNAL", "NOT_RUN"}
VALID_RELEASE = {"READY_TO_REVIEW", "BLOCKED_EXTERNAL", "NOT_READY"}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def git_output(args: list[str]) -> str | None:
    try:
        r = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, timeout=30)
        if r.returncode != 0:
            return None
        return r.stdout.strip()
    except Exception:
        return None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--phase", required=True)
    ap.add_argument("--scope", required=True, help="scope slug, e.g. repository-freeze")
    ap.add_argument("--gate-status", required=True)
    ap.add_argument("--release-status", default=None, help="optional READY_TO_REVIEW/...")
    ap.add_argument("--commands-file", default=None)
    ap.add_argument("--artifacts", nargs="*", default=[], help="paths to hash into evidence")
    ap.add_argument("--notes", default="")
    ap.add_argument("--external-blockers", nargs="*", default=[])
    ap.add_argument("--risks", nargs="*", default=[])
    args = ap.parse_args()

    if args.gate_status not in VALID_GATES:
        print(f"invalid gate status {args.gate_status}", file=sys.stderr)
        return 2
    if args.release_status is not None and args.release_status not in VALID_RELEASE:
        print(f"invalid release status {args.release_status}", file=sys.stderr)
        return 2

    commands = []
    if args.commands_file:
        with open(args.commands_file, encoding="utf-8") as f:
            commands = json.load(f)

    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    phase_slug = str(args.phase).zfill(2)
    out = EVIDENCE_DIR / f"phase-{phase_slug}-{args.scope}-{stamp}-evidence.json"
    if out.exists():
        print(f"refusing to overwrite {out}", file=sys.stderr)
        return 2
    EVIDENCE_DIR.mkdir(parents=True, exist_ok=True)

    artifacts = []
    for p in args.artifacts:
        full = ROOT / p if not os.path.isabs(p) else Path(p)
        if full.exists():
            artifacts.append({"path": str(p), "sha256": sha256_file(full),
                              "bytes": full.stat().st_size})
        else:
            artifacts.append({"path": str(p), "error": "MISSING"})

    evidence = {
        "schema": "ambient-translate-evidence/1.0",
        "phase": args.phase,
        "scope": args.scope,
        "timestampUtc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "gitCommit": git_output(["rev-parse", "HEAD"]),
        "gitBranch": git_output(["rev-parse", "--abbrev-ref", "HEAD"]),
        "dirtyPaths": (git_output(["status", "--short"]) or "").splitlines(),
        "commands": commands,
        "automated": {"recordedFrom": "real executions; NOT_RUN recorded explicitly, no stubs"},
        "manual": {"notes": args.notes},
        "performance": {},
        "security": {},
        "artifacts": artifacts,
        "risks": args.risks,
        "gateStatus": args.gate_status,
        "releaseStatus": args.release_status,
        "externalBlockers": args.external_blockers,
    }
    out.write_text(json.dumps(evidence, indent=2, ensure_ascii=False), encoding="utf-8")
    print(str(out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
