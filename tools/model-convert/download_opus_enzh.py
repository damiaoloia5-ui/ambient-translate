#!/usr/bin/env python3
"""Download OPUS-MT en-zh at the pinned revision from hf-mirror.

Records SHA256 of every file into model-manifest.json (tools env only;
runtime-data is gitignored). License: Apache-2.0 (model card verified
2026-09-13; HF revision 408d9bc410a388e1d9aef112a2daba955b945255).
"""
from __future__ import annotations

import hashlib
import json
import sys
import urllib.request
from pathlib import Path

REPO = "Helsinki-NLP/opus-mt-en-zh"
REVISION = "408d9bc410a388e1d9aef112a2daba955b945255"
MIRROR = "https://hf-mirror.com"
FILES = [
    "config.json",
    "pytorch_model.bin",
    "source.spm",
    "target.spm",
    "tokenizer_config.json",
    "vocab.json",
    "generation_config.json",
    "README.md",
]
OUT = Path(__file__).resolve().parents[2] / "runtime-data" / "models" / "opus-mt-en-zh-hf"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    manifest = {"repo": f"{MIRROR}/{REPO}", "revision": REVISION, "files": {}}
    for name in FILES:
        dst = OUT / name
        url = f"{MIRROR}/{REPO}/resolve/{REVISION}/{name}"
        if dst.exists() and dst.stat().st_size > 0:
            print(f"skip {name} (exists)")
        else:
            print(f"download {name} ...")
            tmp = dst.with_suffix(dst.suffix + ".part")
            try:
                urllib.request.urlretrieve(url, tmp)
                tmp.rename(dst)
            except Exception as e:  # noqa: BLE001
                print(f"FAILED {name}: {e}", file=sys.stderr)
                return 1
        manifest["files"][name] = {
            "bytes": dst.stat().st_size,
            "sha256": sha256(dst),
        }
        print(f"  {name}: {manifest['files'][name]['bytes']} bytes")
    (OUT / "model-manifest.json").write_text(json.dumps(manifest, indent=2))
    print("manifest written")
    return 0


if __name__ == "__main__":
    sys.exit(main())
