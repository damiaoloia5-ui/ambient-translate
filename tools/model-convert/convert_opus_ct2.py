#!/usr/bin/env python3
"""Convert OPUS-MT en-zh (pinned HF revision) to CTranslate2 int8.

Tools environment only (docs/03: Python is for conversion/benchmark,
never the shipped runtime). Output: runtime-data/models/opus-mt-en-zh-ct2
with model.bin + copied spm/vocab files. Records SHA256 of outputs.
"""
from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "runtime-data" / "models" / "opus-mt-en-zh-hf"
DST = ROOT / "runtime-data" / "models" / "opus-mt-en-zh-ct2"


def main() -> int:
    import ctranslate2
    from ctranslate2.converters import TransformersConverter

    conv = TransformersConverter(str(SRC))
    print("converting to int8 ...", flush=True)
    conv_output = conv.convert(
        output_dir=str(DST),
        force=True,
        quantization="int8",
    )
    # Copy tokenizer assets next to the model for the worker.
    import shutil

    for name in ["source.spm", "target.spm", "vocab.json", "tokenizer_config.json"]:
        src = SRC / name
        if src.exists():
            shutil.copy2(src, DST / name)

    manifest = {"source": str(SRC), "quantization": "int8", "files": {}}
    for p in sorted(DST.rglob("*")):
        if p.is_file():
            h = hashlib.sha256()
            with p.open("rb") as f:
                for chunk in iter(lambda: f.read(1 << 20), b""):
                    h.update(chunk)
            manifest["files"][str(p.relative_to(DST))] = {
                "bytes": p.stat().st_size,
                "sha256": h.hexdigest(),
            }
    (DST / "ct2-manifest.json").write_text(json.dumps(manifest, indent=2))
    print(json.dumps({k: v["bytes"] for k, v in manifest["files"].items()}, indent=1))
    print("ct2 version:", ctranslate2.__version__)
    return 0


if __name__ == "__main__":
    sys.exit(main())
