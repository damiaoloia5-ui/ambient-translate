#!/usr/bin/env python3
"""Reproducible MindSpore Lite conversion pipeline for HarmonyOS P1C.

Turns the repo's opus-mt-en-zh ONNX exports into static .ms files the
on-device NmtEngine.ets runs. Every step here was derived empirically
on 2026-09-30 (see HARMONYOS_NEXT_PATH_P1_PLAN.md P1C notes); run from
the workspace root with the tools venv python (needs onnx, onnxsim,
onnxruntime, numpy).

Stages:
  1. INLINE  external .onnx.data weights into the model file
     (onnxsim's dlpack bridge corrupts/skips external-data tensors —
     the first simplified decoder produced repetition garbage).
  2. ISNAN -> Not(Equal(x, x)) surgery: MSL's ONNX parser lacks IsNaN;
     a bare Equal is polarity-INVERTED (true when healthy) and zeroes
     every NaN-guard — that produced an all-zero encoder hidden state
     and immediate-EOS decoding.
  3. DECODER mask surgery: Range-derived position ids -> direct
     `arange_in` input; GatherND mask expansion -> direct boolean
     `self_mask_cond`/`cross_mask_cond` inputs (all [1,256,256]);
     dead-code elimination. Encoder keeps its in-graph mask machinery
     (pads naturally via attention_mask zeros).
  4. onnxsim with pinned [1,256] inputs (kills every dynamic
     Shape/Slice chain that MSL's infer-shape pass rejects).
  5. Drop now-unused graph inputs; converter_lite -> .ms.

Verification BEFORE device deploy (desktop, same protocol as the
device engine):
  - encoder: padded [1,256] hidden[:, :n] == exact-length original
    (max diff 1.3e-06 observed)
  - decoder: padded greedy decode == original dynamic greedy decode
    == '汇编者发布未使用变量的警告 。' (== CT2 broker baseline)

Inputs (workspace): runtime-data/models/opus-mt-en-zh-onnx/
  encoder_fp32.onnx + .data, decoder_fp32.onnx + .data
Outputs (by default D:/ohos-local/msl): nmt_enc.ms, nmt_dec.ms
"""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

import onnx
from onnx import TensorProto, helper

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "runtime-data/models/opus-mt-en-zh-onnx"
OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("D:/ohos-local/msl")
CONVERTER = Path("D:/ohos-local/msl/mindspore-lite-2.4.10-win-x64/tools/converter/converter/converter_lite.exe")
MAX_LEN = 256
VENV_PY = sys.executable


def inline(src: Path, dst: Path) -> None:
    m = onnx.load(src, load_external_data=True)
    onnx.save_model(m, dst, save_as_external_data=False)
    print(f"inline {src.name} -> {dst.name}")


def isnan_surgery(src: Path, dst: Path) -> None:
    m = onnx.load(src)
    g = m.graph
    nodes, n = [], 0
    for node in list(g.node):
        if node.op_type != "IsNaN":
            nodes.append(node)
            continue
        x, out = node.input[0], node.output[0]
        eq = onnx.NodeProto(); eq.CopyFrom(node)
        eq.op_type = "Equal"; eq.name = node.name + "__eq"
        del eq.input[:]; eq.input.extend([x, x])
        del eq.output[:]; eq.output.append(out + "__eq")
        notn = onnx.NodeProto(); notn.CopyFrom(node)
        notn.op_type = "Not"; notn.name = node.name + "__not"
        del notn.input[:]; notn.input.append(out + "__eq")
        del notn.output[:]; notn.output.append(out)
        nodes.extend([eq, notn]); n += 1
    del g.node[:]; g.node.extend(nodes)
    onnx.checker.check_model(m, full_check=False)
    onnx.save_model(m, dst, save_as_external_data=False)
    print(f"IsNaN->Not(Equal) x{n}: {dst.name}")


def mask_surgery(src: Path, dst: Path) -> None:
    m = onnx.load(src)
    g = m.graph
    g.input.append(helper.make_tensor_value_info("arange_in", TensorProto.INT64, [MAX_LEN]))
    for node in g.node:
        node.input[:] = ["arange_in" if i == "arange" else i for i in node.input]
    drop = {n.name for n in g.node if n.op_type == "Range" and "arange" in n.output}
    drop |= {n.name for n in g.node if n.op_type == "Squeeze" and "sym_size_int_22" in n.output}
    g.input.append(helper.make_tensor_value_info("self_mask_cond", TensorProto.BOOL, [1, MAX_LEN, MAX_LEN]))
    g.input.append(helper.make_tensor_value_info("cross_mask_cond", TensorProto.BOOL, [1, MAX_LEN, MAX_LEN]))
    for node in g.node:
        for i in range(len(node.input)):
            if node.input[i] == "bitwise_and_1":
                node.input[i] = "self_mask_cond"
            elif node.input[i] == "bitwise_and_3":
                node.input[i] = "cross_mask_cond"
    live: set[str] = set()

    def mark(t: str) -> None:
        if t in live:
            return
        live.add(t)
        n = next((n for n in g.node if t in n.output), None)
        if n is None:
            return
        for i in n.input:
            mark(i)

    for o in g.output:
        mark(o.name)
    keep = [n for n in g.node if any(o in live for o in n.output) and n.name not in drop]
    del g.node[:]; g.node.extend(keep)
    onnx.checker.check_model(m, full_check=False)
    onnx.save(m, dst)
    print(f"mask surgery: {dst.name}")


def simplify(src: Path, dst: Path, shapes: dict) -> None:
    import onnxsim
    m = onnx.load(src)
    s, ok = onnxsim.simplify(m, overwrite_input_shapes=shapes)
    assert ok, f"onnxsim failed for {src.name}"
    g = s.graph
    used: set[str] = set()
    for n in g.node:
        used.update(n.input)
    for i in g.initializer:
        used.add(i.name)
    live = [i for i in g.input if i.name in used]
    del g.input[:]
    for i in live:
        g.input.append(i)
    onnx.save_model(s, dst, save_as_external_data=False)
    print(f"simplify+clean: {dst.name} inputs={[i.name for i in g.input]}")


def convert(src: Path, out_stem: Path) -> Path:
    env_path = OUT.parent / "env"
    ms = out_stem.with_suffix(".ms")
    subprocess.run([str(CONVERTER), "--fmk=ONNX", f"--modelFile={src}",
                    f"--outputFile={out_stem}"], check=True, capture_output=True)
    print(f"converted {ms.name} ({ms.stat().st_size} bytes)")
    return ms


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    # encoder: inline -> IsNaN fix -> pinned simplify -> convert
    inline(SRC / "encoder_fp32.onnx", OUT / "encoder_inline.onnx")
    isnan_surgery(OUT / "encoder_inline.onnx", OUT / "encoder_v2.onnx")
    simplify(OUT / "encoder_v2.onnx", OUT / "encoder_static.onnx",
             {"input_ids": [1, MAX_LEN], "attention_mask": [1, MAX_LEN]})
    convert(OUT / "encoder_static.onnx", OUT / "nmt_enc")
    # decoder: inline -> IsNaN fix -> mask surgery -> pinned simplify -> convert
    inline(SRC / "decoder_fp32.onnx", OUT / "decoder_inline.onnx")
    isnan_surgery(OUT / "decoder_inline.onnx", OUT / "decoder_v2.onnx")
    mask_surgery(OUT / "decoder_v2.onnx", OUT / "decoder_masks.onnx")
    simplify(OUT / "decoder_masks.onnx", OUT / "decoder_static.onnx", {
        "decoder_input_ids": [1, MAX_LEN],
        "encoder_hidden_states": [1, MAX_LEN, 512],
        "arange_in": [MAX_LEN],
        "self_mask_cond": [1, MAX_LEN, MAX_LEN],
        "cross_mask_cond": [1, MAX_LEN, MAX_LEN],
    })
    convert(OUT / "decoder_static.onnx", OUT / "nmt_dec")
    print("\nNext: verify with D:/ohos-local/msl/check_padded.py (padded"
          " protocol must print 汇编者发布未使用变量的警告 。) before"
          " staging into the HAP rawfiles.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
