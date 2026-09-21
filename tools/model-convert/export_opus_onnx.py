#!/usr/bin/env python3
"""Export opus-mt-en-zh (MarianMT) to ONNX for mobile NMT.

optimum 2.x removed the built-in ONNX exporter and transformers.onnx
is gone, so this uses torch.onnx.export directly on the Marian
submodules:

  encoder_model.onnx: input_ids, attention_mask -> last_hidden_state
  decoder_model.onnx: decoder_input_ids, decoder_attention_mask,
                      encoder_attention_mask, encoder_hidden_states
                      -> logits (decoder + lm_head + final_logits_bias)

Then dynamic-int8 quantizes both. A parity probe (torch vs ORT logits)
guards the export before/after quantization.

Output: runtime-data/models/opus-mt-en-zh-onnx/ + manifest SHA256s.
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path

import numpy as np
import torch

ROOT = Path(__file__).resolve().parents[2]
HF_DIR = ROOT / "runtime-data/models/opus-mt-en-zh-hf"
OUT = ROOT / "runtime-data/models/opus-mt-en-zh-onnx"


def sha256(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


class MarianDecoderWithHead(torch.nn.Module):
    """Decoder + lm_head + final_logits_bias as one callable."""

    def __init__(self, model):
        super().__init__()
        self.decoder = model.get_decoder()
        self.lm_head = model.lm_head
        self.bias = model.final_logits_bias

    def forward(self, decoder_input_ids, decoder_attention_mask,
                encoder_attention_mask, encoder_hidden_states):
        out = self.decoder(
            input_ids=decoder_input_ids,
            attention_mask=decoder_attention_mask,
            encoder_attention_mask=encoder_attention_mask,
            encoder_hidden_states=encoder_hidden_states,
            use_cache=False,
            return_dict=True,
        )
        seq = out.last_hidden_state
        logits = self.lm_head(seq) + self.bias
        return logits


def main() -> int:
    from transformers import MarianMTModel

    OUT.mkdir(parents=True, exist_ok=True)
    model = MarianMTModel.from_pretrained(str(HF_DIR), torch_dtype=torch.float32)
    model.eval()

    B, S = 1, 16
    input_ids = torch.randint(100, 2000, (B, S))
    attention_mask = torch.ones(B, S, dtype=torch.int64)
    decoder_input_ids = torch.randint(100, 2000, (B, 4))
    decoder_attention_mask = torch.ones(B, 4, dtype=torch.int64)
    encoder_attention_mask = attention_mask

    with torch.no_grad():
        encoder_hidden = model.get_encoder()(
            input_ids=input_ids, attention_mask=attention_mask,
            return_dict=True).last_hidden_state

    # --- encoder ---
    torch.onnx.export(
        model.get_encoder(),
        (input_ids, attention_mask),
        str(OUT / "encoder_fp32.onnx"),
        input_names=["input_ids", "attention_mask"],
        output_names=["last_hidden_state"],
        dynamic_axes={
            "input_ids": {0: "batch", 1: "seq"},
            "attention_mask": {0: "batch", 1: "seq"},
            "last_hidden_state": {0: "batch", 1: "seq"},
        },
        opset_version=14,
    )

    # --- decoder + head ---
    dec = MarianDecoderWithHead(model)
    dec.eval()
    torch.onnx.export(
        dec,
        (decoder_input_ids, decoder_attention_mask,
         encoder_attention_mask, encoder_hidden),
        str(OUT / "decoder_fp32.onnx"),
        input_names=["decoder_input_ids", "decoder_attention_mask",
                     "encoder_attention_mask", "encoder_hidden_states"],
        output_names=["logits"],
        dynamic_axes={
            "decoder_input_ids": {0: "batch", 1: "dseq"},
            "decoder_attention_mask": {0: "batch", 1: "dseq"},
            "encoder_attention_mask": {0: "batch", 1: "seq"},
            "encoder_hidden_states": {0: "batch", 1: "seq"},
            "logits": {0: "batch", 1: "dseq"},
        },
        opset_version=14,
    )

    # --- parity probe fp32 ---
    import onnxruntime as ort

    with torch.no_grad():
        ref_hidden = encoder_hidden.numpy()
        ref_logits = dec(
            decoder_input_ids, decoder_attention_mask,
            encoder_attention_mask, encoder_hidden).numpy()

    sess = ort.InferenceSession(str(OUT / "encoder_fp32.onnx"),
                                providers=["CPUExecutionProvider"])
    got_hidden = sess.run(None, {
        "input_ids": input_ids.numpy(),
        "attention_mask": attention_mask.numpy()})[0]
    enc_err = float(np.abs(got_hidden - ref_hidden).max())
    assert enc_err < 5e-3, f"encoder parity {enc_err}"

    sess_d = ort.InferenceSession(str(OUT / "decoder_fp32.onnx"),
                                  providers=["CPUExecutionProvider"])
    got_logits = sess_d.run(None, {
        "decoder_input_ids": decoder_input_ids.numpy(),
        "decoder_attention_mask": decoder_attention_mask.numpy(),
        "encoder_attention_mask": encoder_attention_mask.numpy(),
        "encoder_hidden_states": got_hidden})[0]
    dec_err = float(np.abs(got_logits - ref_logits).max())
    # int8 will widen this; fp32 must be tight on argmax agreement.
    ref_arg = ref_logits.argmax(-1)
    got_arg = got_logits.argmax(-1)
    assert (ref_arg == got_arg).mean() > 0.99, "decoder argmax diverges"

    # --- dynamic int8 quantization ---
    from onnxruntime.quantization import quantize_dynamic, QuantType

    quantize_dynamic(str(OUT / "encoder_fp32.onnx"),
                     str(OUT / "encoder_model.onnx"),
                     weight_type=QuantType.QInt8)
    quantize_dynamic(str(OUT / "decoder_fp32.onnx"),
                     str(OUT / "decoder_model.onnx"),
                     weight_type=QuantType.QInt8)

    # int8 parity on argmax
    s8 = ort.InferenceSession(str(OUT / "encoder_model.onnx"),
                              providers=["CPUExecutionProvider"])
    h8 = s8.run(None, {"input_ids": input_ids.numpy(),
                       "attention_mask": attention_mask.numpy()})[0]
    d8 = ort.InferenceSession(str(OUT / "decoder_model.onnx"),
                              providers=["CPUExecutionProvider"])
    l8 = d8.run(None, {
        "decoder_input_ids": decoder_input_ids.numpy(),
        "decoder_attention_mask": decoder_attention_mask.numpy(),
        "encoder_attention_mask": encoder_attention_mask.numpy(),
        "encoder_hidden_states": h8})[0]
    agree8 = float((l8.argmax(-1) == ref_arg).mean())
    print(f"parity: enc_err={enc_err:.2e} dec_err={dec_err:.2e} int8 argmax agree={agree8:.4f}")
    assert agree8 > 0.9, f"int8 argmax agreement too low: {agree8}"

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
        "exportTool": "torch.onnx.export (opset 14) + onnxruntime quantize_dynamic int8",
        "parity": {
            "encoderMaxAbsErr": enc_err,
            "decoderMaxAbsErr": dec_err,
            "int8ArgmaxAgreement": agree8,
        },
        "files": files,
        "tokenizerFiles": ["source.spm", "target.spm"],
        "admissionStatus": "EXPORTED_PARITY_OK_DEVICE_TEST_PENDING",
    }
    (OUT / "onnx-manifest.json").write_text(
        json.dumps(manifest, indent=2), encoding="utf-8")
    print(json.dumps({k: v for k, v in files.items()}, indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
