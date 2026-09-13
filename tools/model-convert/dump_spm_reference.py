#!/usr/bin/env python3
"""Dump reference tokenizations from the real spm models (tools env).

Emits JSON {source: [[piece,...], ...]} for a fixed probe set so the
Rust tokenizer equivalence test can compare against sentencepiece's
own output.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
# sentencepiece python module lives in the tools venv; caller must use it.

import sentencepiece as spm  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "runtime-data" / "models" / "opus-mt-en-zh-hf" / "source.spm"
TGT = ROOT / "runtime-data" / "models" / "opus-mt-en-zh-hf" / "target.spm"

PROBES = [
    "Run npm install before starting the project.",
    "The museum opens after sunrise.",
    "Open Settings and run docker compose up -d.",
    "See https://example.com/docs for details.",
    "The API returns 201 when the resource is created.",
    "Hello world! 🎉 café naïve 中文 mixed text.",
    "Version 4 supports up to 128 concurrent sessions.",
    "Never store the recovery phrase in a plain text file.",
]


def main() -> int:
    src_sp = spm.SentencePieceProcessor(model_file=str(SRC))
    tgt_sp = spm.SentencePieceProcessor(model_file=str(TGT))
    out = {
        "probes": PROBES,
        "source_pieces": [src_sp.encode(p, out_type=str) for p in PROBES],
        "source_ids": [src_sp.encode(p, out_type=int) for p in PROBES],
        "target_pieces": [tgt_sp.encode(p, out_type=str) for p in PROBES],
        "eos_id": src_sp.eos_id(),
        "unk_id": src_sp.unk_id(),
        "bos_id": src_sp.bos_id(),
        "pad_id": src_sp.pad_id(),
        "vocab_size": src_sp.get_piece_size(),
    }
    dst = ROOT / "tests" / "fixtures" / "spm-reference.json"
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_text(json.dumps(out, ensure_ascii=False, indent=1))
    print(f"vocab={out['vocab_size']} eos={out['eos_id']} unk={out['unk_id']} -> {dst}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
