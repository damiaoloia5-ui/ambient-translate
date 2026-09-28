#!/usr/bin/env python3
"""P10 zipformer streaming-protocol prototype (closure B10).

Reimplements the sherpa-onnx streaming pipeline for the local
sherpa-zipformer-en-2023-06-26 model on plain onnxruntime:

  PCM16 -> kaldi-native-fbank-compatible 80-dim fbank
       -> encoder (x[1,45,80] + cached states) every 45 frames
       -> encoder_out[1,16,512]
       -> greedy transducer decode (decoder y=[prev,cur] + joiner 500)

Validated by transcript equality against the desktop sherpa_onnx
1.13.8 reference (same models). This file is BOTH the design record
and the reference for the Kotlin port (ZipformerAsrEngine).
"""
from __future__ import annotations

import math
import sys
import wave
from pathlib import Path

import numpy as np
import onnxruntime as ort

ROOT = Path(__file__).resolve().parents[2]
MODEL = ROOT / "runtime-data/models/sherpa-zipformer-en-2023-06-26"

FEAT_DIM = 80
FRAME_SHIFT = 160       # 10ms @16k
FRAME_LENGTH = 400      # 25ms
FFT_SIZE = 512
PREEMPH = 0.97
LOW_FREQ = 20.0
HIGH_FREQ = -400.0      # offset from nyquist -> 7600Hz
CHUNK_FRAMES = 45       # encoder x T
BLANK = 0
UNK = 2

# ---------------------------------------------------------------- fbank


def povey_window(n: int) -> np.ndarray:
    i = np.arange(n, dtype=np.float64)
    a = 0.5 - 0.5 * np.cos(2.0 * math.pi * i / (n - 1))
    return np.power(a, 0.85)


def slaney_mel(f) -> np.ndarray:
    f = np.asarray(f, dtype=np.float64)
    return np.where(f < 1000.0, f * (3.0 / 200.0),
                    15.0 + (27.0 / np.log(6.4)) * np.log(f / 1000.0))


def inv_slaney_mel(m) -> np.ndarray:
    m = np.asarray(m, dtype=np.float64)
    return np.where(m < 15.0, m * (200.0 / 3.0),
                    1000.0 * np.exp((np.log(6.4) / 27.0) * (m - 15.0)))


def mel_banks(num_bins: int, fft_size: int, sr: int,
              low: float, high_off: float) -> np.ndarray:
    """kaldi-native-fbank slaney filterbank (mel-computations.cc):
    slaney-mel-spaced vertices, Hz-linear triangular ramps, slaney
    norm weight *= 2/(right_hz-left_hz)."""
    nyquist = sr / 2.0
    high = nyquist + high_off
    num_fft_bins = fft_size // 2 + 1
    m_low, m_high = slaney_mel(low), slaney_mel(high)
    mel_delta = (m_high - m_low) / (num_bins + 1)
    fft_bin_width = sr / fft_size
    bins = np.zeros((num_bins, num_fft_bins))
    for b in range(num_bins):
        left_hz = float(inv_slaney_mel(m_low + b * mel_delta))
        center_hz = float(inv_slaney_mel(m_low + (b + 1) * mel_delta))
        right_hz = float(inv_slaney_mel(m_low + (b + 2) * mel_delta))
        hz = fft_bin_width * np.arange(num_fft_bins)
        inside = (hz > left_hz) & (hz < right_hz)
        up = (hz - left_hz) / (center_hz - left_hz)
        down = (right_hz - hz) / (right_hz - center_hz)
        w = np.where(hz <= center_hz, up, down)
        bins[b] = np.where(inside, w, 0.0)  # norm off (empirical)
    return bins


class Fbank:

    def __init__(self):
        self.win = povey_window(FRAME_LENGTH)
        self.banks = mel_banks(FEAT_DIM, FFT_SIZE, 16000, LOW_FREQ, HIGH_FREQ)
        self.frames: list[np.ndarray] = []
        self.pcm = np.zeros(0, dtype=np.float64)

    def accept(self, samples: np.ndarray):
        self.pcm = np.concatenate([self.pcm, samples])

    def n_frames_ready(self) -> int:
        # snip_edges=False: frame t centered at t*160, window
        # [t*160-200, t*160+200); reflection pads the edges, so ALL
        # centers are valid once the last window's right edge (with
        # reflection) is computable — kaldi-native-fbank yields
        # floor((N + shift/2) / shift) frames; iterate empirically.
        n = len(self.pcm)
        return max(0, (n + FRAME_SHIFT // 2) // FRAME_SHIFT)

    def frame(self, t: int) -> np.ndarray:
        # knf FirstSampleOfFrame (snip_edges=false): window start =
        # frame_midpoint - window/2 = t*shift + shift/2 - len/2.
        start = t * FRAME_SHIFT + FRAME_SHIFT // 2 - FRAME_LENGTH // 2
        idx = np.arange(start, start + FRAME_LENGTH)
        n = len(self.pcm)
        # knf reflection: -1 -> 0, -2 -> 1; dim -> dim-1, dim+1 -> dim-2
        idx = np.where(idx < 0, -idx - 1, idx)
        idx = np.where(idx >= n, 2 * n - 1 - idx, idx)
        idx = np.clip(idx, 0, max(0, n - 1))
        x = self.pcm[idx].copy()
        x -= x.mean()                      # remove DC
        x[1:] -= PREEMPH * x[:-1]          # preemphasize
        x[0] -= PREEMPH * x[0]
        x *= self.win
        return x

    def get_frame(self, t: int) -> np.ndarray:
        x = self.frame(t)
        spec = np.abs(np.fft.rfft(x, FFT_SIZE)) ** 2
        fbank = np.log(np.maximum(self.banks @ spec, 1e-10))
        return fbank.astype(np.float32)


# ---------------------------------------------------------------- model


class Zipformer:

    def __init__(self):
        so = ort.SessionOptions()
        so.inter_op_num_threads = 1
        so.intra_op_num_threads = 2
        self.enc = ort.InferenceSession(
            str(MODEL / "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx"), so)
        self.dec = ort.InferenceSession(
            str(MODEL / "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx"), so)
        self.join = ort.InferenceSession(
            str(MODEL / "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx"), so)
        self.enc_in = [i.name for i in self.enc.get_inputs()]
        self.enc_out = [o.name for o in self.enc.get_outputs()]
        self.states = {}
        for i in self.enc.get_inputs():
            if i.name == "x":
                continue
            shape = [d if isinstance(d, int) else 1 for d in i.shape]
            dtype = np.int64 if i.type == "tensor(int64)" else np.float32
            self.states[i.name] = np.zeros(shape, dtype=dtype)
        self.tokens = [l.split()[0] for l in
                       (MODEL / "tokens.txt").read_text(encoding="utf-8").splitlines()]

    def run_encoder(self, x: np.ndarray, processed_lens: int | None = None):
        feeds = {"x": x.reshape(1, CHUNK_FRAMES, FEAT_DIM).astype(np.float32)}
        feeds.update(self.states)
        # processed_lens is STATE carried by the model itself
        # (new_processed_lens output feeds the next call); explicit
        # values are only for experiments.
        if processed_lens is not None:
            feeds["processed_lens"] = np.array([processed_lens], dtype=np.int64)
        outs = self.enc.run(None, feeds)
        result = dict(zip(self.enc_out, outs))
        enc_out = result.pop("encoder_out")
        # new_* outputs map back onto inputs by stripping the prefix
        # (new_cached_key_0 -> cached_key_0, new_embed_states ->
        # embed_states, new_processed_lens -> processed_lens).
        for k, v in result.items():
            self.states[k.removeprefix("new_")] = v
        return enc_out

    def decode_greedy(self, enc_out: np.ndarray, hyp: list[int]) -> list[int]:
        # Exact sherpa online-transducer-greedy-search-decoder.cc:
        # tokens seed = [context_size-1 x -1] + [blank]; decoder input =
        # last 2 tokens; ONE joiner evaluation per frame (<=1 token);
        # unk (2) treated as blank.
        tokens = hyp if hyp else [-1, BLANK]
        for t in range(enc_out.shape[1]):
            y = np.array([tokens[-2:]], dtype=np.int64)
            dec_out = self.dec.run(None, {"y": y})[0]      # [1,512]
            logits = self.join.run(None, {
                "encoder_out": enc_out[:, t, :].astype(np.float32),
                "decoder_out": dec_out})[0]                  # [1,500]
            new = int(np.argmax(logits[0]))
            if new != BLANK and new != UNK:
                tokens.append(new)
        return tokens

    def detokenize(self, hyp: list[int]) -> str:
        pieces = [self.tokens[i] for i in hyp if 0 < i < len(self.tokens)]  # -1 seed skipped
        return "".join(pieces).replace("\u2581", " ").strip()


def main() -> int:
    wav = sys.argv[1] if len(sys.argv) > 1 else str(
        ROOT / "runtime-data/asr/p10_test_en.wav")
    w = wave.open(wav)
    pcm16 = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16)
    pcm = pcm16.astype(np.float32) / 32768.0
    # tail padding per the sherpa reference protocol
    pcm = np.concatenate([pcm, np.zeros(8000, dtype=np.float32)])

    fb = Fbank()
    fb.accept(pcm)
    total = fb.n_frames_ready()
    zf = Zipformer()

    hyp: list[int] = []
    consumed = 0
    STEP = int(sys.argv[2]) if len(sys.argv) > 2 else 32
    while consumed + CHUNK_FRAMES <= total:
        chunk = np.stack([fb.get_frame(t) for t in
                          range(consumed, consumed + CHUNK_FRAMES)])
        enc_out = zf.run_encoder(chunk, consumed)  # sherpa: pl = num_processed BEFORE shift
        consumed += STEP
        hyp = zf.decode_greedy(enc_out, hyp)
    print("MINE:", repr(zf.detokenize(hyp)))
    ref_path = ROOT / "runtime-data/asr/p10_ref.txt"
    if ref_path.exists():
        ref = ref_path.read_text(encoding="utf-8")
        print("REF :", repr(ref))
        print("MATCH" if zf.detokenize(hyp) == ref else "DIFF")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
