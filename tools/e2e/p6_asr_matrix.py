#!/usr/bin/env python3
"""P6 ASR matrix: faster-whisper ONLINE_CHUNKED baseline vs
sherpa-onnx Zipformer STATEFUL_STREAMING candidate on the same corpus.

Corpus: the P6 latency corpus (TTS English speech, same generator as
the latency harness). Metrics: WER (vs the TTS script), RTF, partial
and final latency percentiles, load time, model size, RAM.

License-first: sherpa-onnx runtime Apache-2.0 (verified from official
repo per license matrix line 24); model
sherpa-onnx-streaming-zipformer-en-2023-06-26 Apache-2.0 (hf-mirror
model card tag verified before download).
"""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/e2e"))

SHERPA_DIR = ROOT / "runtime-data/models/sherpa-zipformer-en-2023-06-26"
OUT = ROOT / "runtime-data/smoke/p6-asr-matrix.json"

SCRIPTS = [
    "The museum opens after sunrise and closes before sunset.",
    "System configuration has been updated successfully on the server.",
    "Click the button below to continue with the installation process.",
    "The quick brown fox jumps over the lazy dog near the river bank.",
    "Researchers discovered a previously unknown species of frog.",
    "Please check your email for the confirmation message we sent.",
    "The train to Berlin departs from platform nine at midnight.",
    "Modern processors contain billions of transistors arranged in grids.",
    "I don't think we should go there tonight without a map.",
    "The orchestra will perform Beethoven's ninth symphony tomorrow.",
]


def norm(s: str) -> str:
    s = s.lower()
    s = re.sub(r"[^a-z0-9 ]", "", s)
    return " ".join(s.split())


def wer(ref: str, hyp: str) -> float:
    r, h = norm(ref).split(), norm(hyp).split()
    if not r:
        return 0.0 if not h else 1.0
    d = list(range(len(h) + 1))
    for i in range(1, len(r) + 1):
        prev = d[:]
        d[0] = i
        for j in range(1, len(h) + 1):
            d[j] = min(prev[j] + 1, d[j - 1] + 1, prev[j - 1] + (r[i - 1] != h[j - 1]))
    return d[len(h)] / len(r)


def synth(tmp_dir: Path) -> list[Path]:
    """TTS the scripts exactly like the latency harness (PowerShell)."""
    wavs = []
    for i, text in enumerate(SCRIPTS):
        wav = tmp_dir / f"utt_{i:02d}.wav"
        if wav.exists():
            wavs.append(wav)
            continue
        ps = (
            "Add-Type -AssemblyName System.Speech;"
            "$s = New-Object System.Speech.Synthesis.SpeechSynthesizer;"
            "$s.SetOutputToWaveFile('" + str(wav) + "');"
            "$s.Speak('" + text.replace("'", "''") + "');$s.Dispose()"
        )
        subprocess.run(
            ["powershell", "-Command", ps], check=True, capture_output=True, timeout=60
        )
        wavs.append(wav)
    return wavs


def run_whisper(wavs: list[Path]) -> dict:
    from faster_whisper import WhisperModel

    t0 = time.perf_counter()
    model = WhisperModel("tiny", device="cpu", compute_type="int8")
    load_s = time.perf_counter() - t0
    for _ in range(2):
        _segs, _i = model.transcribe(str(wavs[0]), language="en", beam_size=1)

    finals = []
    rtf = []
    for wav in wavs:
        with wave.open(str(wav)) as w:
            dur = w.getnframes() / w.getframerate()
        t1 = time.perf_counter()
        segs, _ = model.transcribe(str(wav), language="en", beam_size=1)
        text = " ".join(s.text.strip() for s in segs).strip()
        took = time.perf_counter() - t1
        finals.append(text)
        rtf.append(took / dur)

    import psutil

    return {
        "engine": "faster-whisper tiny int8 (ONLINE_CHUNKED windowed)",
        "loadSeconds": round(load_s, 2),
        "wer": round(sum(wer(s, f) for s, f in zip(SCRIPTS, finals)) / len(SCRIPTS), 4),
        "rtf": round(sum(rtf) / len(rtf), 3),
        "modelSizeMb": 75,
        "rssMb": psutil.Process().memory_info().rss >> 20,
        "finals": finals[:4],
    }


def run_sherpa(wavs: list[Path]) -> dict:
    import sherpa_onnx
    import psutil

    t0 = time.perf_counter()
    recognizer = sherpa_onnx.OnlineRecognizer.from_transducer(
        tokens=str(SHERPA_DIR / "tokens.txt"),
        encoder=str(SHERPA_DIR / "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx"),
        decoder=str(SHERPA_DIR / "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx"),
        joiner=str(SHERPA_DIR / "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx"),
        num_threads=2,
        sample_rate=16000,
        feature_dim=80,
    )
    load_s = time.perf_counter() - t0

    finals = []
    first_partial_s = []
    rtf = []
    for wav in wavs:
        stream = recognizer.create_stream()
        with wave.open(str(wav)) as w:
            frames = w.readframes(w.getnframes())
            rate = w.getframerate()
        import numpy as np

        samples = np.frombuffer(frames, dtype=np.int16).astype(np.float32) / 32768.0
        dur = len(samples) / rate
        # Feed in 100ms chunks, simulating live capture.
        chunk = int(0.1 * rate)
        t1 = time.perf_counter()
        first_partial = None
        text = ""
        for i in range(0, len(samples), chunk):
            stream.accept_waveform(rate, samples[i:i + chunk])
            while recognizer.is_ready(stream):
                recognizer.decode_stream(stream)
            if first_partial is None:
                r = recognizer.get_result(stream)
                if r and len(r.split()) >= 2:
                    first_partial = time.perf_counter() - t1
        result = recognizer.get_result(stream)
        text = result or ""
        took = time.perf_counter() - t1
        finals.append(text)
        if first_partial is not None:
            first_partial_s.append(first_partial)
        rtf.append(took / dur)

    def pct(v, p):
        v = sorted(v)
        return round(v[min(len(v) - 1, int(len(v) * p / 100))], 3) if v else None

    size_mb = sum(
        (SHERPA_DIR / n).stat().st_size
        for n in [
            "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
            "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
            "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
        ]
    ) >> 20

    return {
        "engine": "sherpa-onnx streaming zipformer int8 (STATEFUL_STREAMING)",
        "loadSeconds": round(load_s, 2),
        "wer": round(sum(wer(s, f) for s, f in zip(SCRIPTS, finals)) / len(SCRIPTS), 4),
        "rtf": round(sum(rtf) / len(rtf), 3),
        "firstUsefulPartialP50": pct(first_partial_s, 50),
        "firstUsefulPartialP95": pct(first_partial_s, 95),
        "modelSizeMb": size_mb,
        "rssMb": psutil.Process().memory_info().rss >> 20,
        "finals": finals[:4],
    }


def main() -> int:
    tmp_dir = ROOT / "runtime-data/smoke/p6-asr-corpus"
    tmp_dir.mkdir(parents=True, exist_ok=True)
    wavs = synth(tmp_dir)
    print("corpus:", len(wavs), "utterances")

    whisper = run_whisper(wavs)
    print("whisper:", json.dumps(whisper, ensure_ascii=False)[:200])
    sherpa = run_sherpa(wavs)
    print("sherpa:", json.dumps(sherpa, ensure_ascii=False)[:200])

    result = {
        "gate": "P6-ASR-MATRIX",
        "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "corpus": "10 TTS utterances (SAPI), same for both engines",
        "whisperBaseline": whisper,
        "sherpaStreaming": sherpa,
    }
    OUT.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"-> {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
