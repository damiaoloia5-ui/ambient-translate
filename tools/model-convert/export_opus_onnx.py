#!/usr/bin/env python3
"""Export opus-mt-en-zh (MarianMT) to ONNX for Android/iOS mobile NMT.

Uses the transformers ONNX export API directly (encoder/decoder
seq2seq-lm). No KV-cache export (mobile decoder loop re-feeds);
correctness first, speed tuned after on-device measurement.

Output: runtime-data/models/opus-mt-en-zh-onnx/
  encoder_model.onnx, decoder_model.onnx (+ manifest with SHA256s)
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HF_DIR = ROOT / "runtime-data/models/opus-mt-en-zh-hf"
OUT = ROOT / "runtime-data/models/opus-mt-en-zh-onnx"


def sha256(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    if not HF_DIR.exists():
        print("missing HF model dir", HF_DIR)
        return 1
    OUT.mkdir(parents=True, exist_ok=True)

    from transformers import AutoModelForSeq2SeqLM, AutoTokenizer
    from transformers.onnx import export
    from transformers.onnx.features import FeaturesManager

    feature = "seq2seq-lm"
    model_kind, onnx_config_builder = FeaturesManager.get_supported_features_for_model_class(
        AutoModelForSeq2SeqLM).items()  # noqa: F841 - API shape varies by version
    # Simpler supported path:
    model = AutoModelForSeq2SeqLM.from_pretrained(str(HF_DIR))
    tokenizer = AutoTokenizer.from_pretrained(str(HF_DIR))
    onnx_config = FeaturesManager.get_config(model_type="marian", feature=feature)(model.config)
    _, onnx_outputs = export(
        preprocessor=tokenizer,
        model=model,
        config=onnx_config,
        opset=onnx_config.default_onnx_opset,
        output_path=str(OUT / "model.onnx"),
    )
    print("onnx outputs:", list(onnx_outputs))

    files = {}
    for f in sorted(OUT.glob("*.onnx")):
        files[f.name] = {"sizeBytes": f.stat().st_size, "sha256": sha256(f)}

    manifest = {
        "modelId": "opus-mt-en-zh-onnx-mobile",
        "exportedFrom": {
            "dir": "runtime-data/models/opus-mt-en-zh-hf",
            "upstreamRevision": "408d9bc410a388e1d9aef112a2daba955b945255",
            "license": "Apache-2.0 (Helsinki-NLP/opus-mt-en-zh, verified 2026-09-13)",
        },
        "exportTool": "transformers.onnx export API (seq2seq-lm)",
        "files": files,
        "tokenizerFiles": ["source.spm", "target.spm"],
        "admissionStatus": "PENDING_QUANTIZATION_AND_DEVICE_TEST",
    }
    (OUT / "onnx-manifest.json").write_text(
        json.dumps(manifest, indent=2), encoding="utf-8")
    print(json.dumps(files, indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
