#!/usr/bin/env python3
"""P6 VAD matrix: energy-VAD baseline vs Silero VAD (MIT, license
matrix line 32) on the same corpus. Metrics: speech recall, false
trigger rate, endpoint delay, fragmentation, CPU, RAM.

Corpus: the ASR matrix TTS utterances (speech) concatenated with
recorded silence gaps (non-speech), so both engines see identical
audio with ground-truth speech/silence segmentation.
"""
from __future__ import annotations

import json
import subprocess
import sys
import time
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/e2e"))

OUT = ROOT / "runtime-data/smoke/p6-vad-matrix.json"
CORPUS = ROOT / "runtime-data/smoke/p6-asr-corpus"


def make_mixed_wav(out: Path, utt_paths: list[Path], gap_silence_s: float) -> list[tuple[int, int]]:
    """Concatenate utterances with silence gaps; return ground-truth
    speech intervals in samples."""
    speech = []
    frames = bytearray()
    rate = None
    silence = None
    for p in utt_paths:
        with wave.open(str(p)) as w:
            r = w.getframerate()
            if rate is None:
                rate = r
                silence = b"\x00\x00" * int(gap_silence_s * r)
            data = w.readframes(w.getnframes())
            start = len(frames) // 2
            frames += data
            speech.append((start, start + len(data) // 2))
            frames += silence
    with wave.open(str(out), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(bytes(frames))
    return speech, rate


def intervals_from_frames(flags: list[bool], min_speech_s: float, rate: int) -> list[tuple[int, int]]:
    out = []
    start = None
    for i, f in enumerate(flags):
        if f and start is None:
            start = i
        elif not f and start is not None:
            if (i - start) >= min_speech_s * rate:
                out.append((start, i))
            start = None
    if start is not None:
        out.append((start, len(flags)))
    return out


def overlap(a, b) -> bool:
    return a[0] < b[1] and b[0] < a[1]


def evaluate(detected, truth, rate) -> dict:
    recall = sum(1 for t in truth if any(overlap(t, d) for d in detected)) / max(1, len(truth))
    false_triggers = sum(1 for d in detected if not any(overlap(d, t) for t in truth))
    # Fragmentation: detected intervals per ground-truth interval.
    frag = []
    for t in truth:
        n = sum(1 for d in detected if overlap(d, t))
        frag.append(n)
    frag_avg = sum(frag) / max(1, len(frag))
    # Endpoint delay: for each truth interval with a matching detected
    # start, delay = detected.start - truth.start (s).
    delays = []
    for t in truth:
        cands = [d for d in detected if overlap(d, t)]
        if cands:
            delays.append((min(c[0] for c in cands) - t[0]) / rate)
    return {
        "speechRecall": round(recall, 3),
        "falseTriggers": false_triggers,
        "fragmentation": round(frag_avg, 2),
        "startDelayP50": round(sorted(delays)[len(delays) // 2], 3) if delays else None,
    }


def run_energy(samples, rate) -> list[tuple[int, int]]:
    """Mirror of the C# EnergyVad thresholds (30ms frames, RMS above
    2% of peak). Returns intervals in SAMPLE positions."""
    import math

    frame = max(1, int(0.03 * rate))
    peak = max(1e-9, max(abs(s) for s in samples[:: max(1, len(samples) // 20000)]))
    threshold = 0.02 * peak
    intervals = []
    start = None
    for i in range(0, len(samples) - frame, frame):
        rms = math.sqrt(sum(s * s for s in samples[i : i + frame]) / frame)
        voiced = rms > threshold
        if voiced and start is None:
            start = i
        elif not voiced and start is not None:
            if i - start >= 0.1 * rate:
                intervals.append((start, i))
            start = None
    if start is not None:
        intervals.append((start, len(samples)))
    return intervals


def run_silero(samples, rate) -> list[bool]:
    from silero_vad import load_silero_vad, get_speech_timestamps

    model = load_silero_vad()
    import numpy as np

    arr = np.array(samples, dtype=np.float32)
    if rate != 16000:
        # Silero requires 8k/16k: linear resample is fine for VAD.
        n_out = int(len(arr) * 16000 / rate)
        x = np.linspace(0, len(arr) - 1, n_out)
        arr = np.interp(x, np.arange(len(arr)), arr).astype(np.float32)
        effective_rate = 16000
    else:
        effective_rate = rate
    ts = get_speech_timestamps(arr, model, sampling_rate=effective_rate,
                               return_seconds=False)
    # Map back to original sample positions.
    flags = [False] * len(samples)
    scale = rate / 16000
    for seg in ts:
        s = int(seg["start"] * scale)
        e = min(int(seg["end"] * scale), len(samples))
        for i in range(s, e):
            flags[i] = True
    return flags


def main() -> int:
    utts = sorted(CORPUS.glob("utt_*.wav"))
    if len(utts) < 8:
        print("corpus missing (run p6_asr_matrix first)")
        return 1
    mixed = CORPUS / "mixed_with_gaps.wav"
    truth, rate = make_mixed_wav(mixed, utts[:10], gap_silence_s=1.5)
    with wave.open(str(mixed)) as w:
        frames = w.readframes(w.getnframes())
    import numpy as np

    samples = np.frombuffer(frames, dtype=np.int16).astype(np.float32) / 32768.0

    t0 = time.perf_counter()
    energy_int = run_energy(list(samples), rate)
    energy_cpu = time.perf_counter() - t0

    t1 = time.perf_counter()
    silero_flags = run_silero(list(samples), rate)
    silero_cpu = time.perf_counter() - t1

    silero_int = []
    # silero flags are per-sample; group.
    start = None
    for i, f in enumerate(silero_flags):
        if f and start is None:
            start = i
        elif not f and start is not None:
            silero_int.append((start, i))
            start = None
    if start is not None:
        silero_int.append((start, len(silero_flags)))

    dur = len(samples) / rate
    import psutil

    result = {
        "gate": "P6-VAD-MATRIX",
        "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "corpus": f"10 utterances + 1.5s gaps, {dur:.1f}s total",
        "truthIntervals": len(truth),
        "energyBaseline": {
            **evaluate(energy_int, truth, rate),
            "cpuSeconds": round(energy_cpu, 3),
            "model": "RMS threshold (C# EnergyVad mirror, 30ms frames)",
        },
        "sileroVad": {
            **evaluate(silero_int, truth, rate),
            "cpuSeconds": round(silero_cpu, 3),
            "model": "Silero VAD v5 (MIT, license matrix line 32)",
        },
        "rssMb": psutil.Process().memory_info().rss >> 20,
    }
    OUT.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(result, ensure_ascii=False, indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
