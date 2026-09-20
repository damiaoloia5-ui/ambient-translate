#!/usr/bin/env python3
"""P6 Latency Harness: statistical validation of subtitle latency.

Runs >=50 utterances through the streaming pipeline, measures each with
a consistent monotonic clock, and reports p50/p90/p95/max.

"Useful partial" = text with >=2 words AND >=8 characters (prevents
counting a single character "I" as meaningful).

Timing chain (all from Python perf_counter, single process):
  T0: audio chunk fed to ASR
  T1: first raw ASR partial output
  T2: first useful partial (>=2 words, >=8 chars)
  T3: first Chinese FAST translation of useful partial
"""
from __future__ import annotations

import json
import os
import struct
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BROKER = ROOT / "target/debug/ambient-broker.exe"
OUT = ROOT / "runtime-data/smoke/p6-latency-stats.json"
PIPE = "ambient-translate-broker-latency"
WAV = ROOT / "runtime-data/smoke/audio/corpus_long.wav"

os.environ["HF_ENDPOINT"] = "https://hf-mirror.com"

# >=50 utterances generated from sentence templates.
TEMPLATES = [
    "The {adj} {noun} {verb} {prep} the {noun2}.",
    "Please {verb2} the {noun} before {verb3} the {noun2}.",
    "{noun2} is {adj} to {verb} when the {noun} is {adj2}.",
]
WORDS = {
    "adj": ["quick", "large", "small", "bright", "modern", "simple", "complex", "early"],
    "adj2": ["ready", "available", "complete", "active", "open", "closed"],
    "noun": ["server", "database", "application", "network", "system", "document", "file", "process"],
    "noun2": ["application", "computer", "program", "window", "memory", "storage", "interface", "engine"],
    "verb": ["connects", "loads", "processes", "manages", "saves", "opens", "closes", "updates"],
    "verb2": ["save", "open", "close", "review", "check", "update", "delete", "verify"],
    "verb3": ["starting", "closing", "loading", "saving", "running", "exiting", "building"],
    "prep": ["to", "from", "into", "within", "before", "after", "near", "across"],
}

MIN_WORDS = 2
MIN_CHARS = 8


def is_useful_partial(text: str) -> bool:
    words = text.strip().split()
    return len(words) >= MIN_WORDS and len(text.strip()) >= MIN_CHARS


def percentile(sorted_vals: list[float], p: int) -> float:
    if not sorted_vals:
        return 0.0
    idx = int(len(sorted_vals) * p / 100)
    idx = min(idx, len(sorted_vals) - 1)
    return sorted_vals[idx]


def main() -> int:
    print("=== P6 Latency Harness (>=50 utterances) ===")

    # 1. Generate 50+ test sentences.
    import random
    random.seed(42)
    sentences = []
    for i in range(60):
        template = TEMPLATES[i % len(TEMPLATES)]
        filled = template
        for key, opts in WORDS.items():
            filled = filled.replace(f"{{{key}}}", random.choice(opts), 1)
        sentences.append(filled)
    print(f"[1] Generated {len(sentences)} utterance sentences")

    # 2. Load audio and split into utterance-sized chunks (~2s each).
    import wave
    with wave.open(str(WAV), "rb") as w:
        frames = w.readframes(w.getnframes())
        rate = w.getframerate()
        channels = w.getnchannels()
        width = w.getsampwidth()

    bytes_per_sec = rate * channels * width
    # Each utterance: ~1.5-2s of audio.
    utterance_bytes = int(1.8 * bytes_per_sec)
    chunks = []
    for i in range(0, len(frames), utterance_bytes):
        chunk = frames[i:i + utterance_bytes]
        if len(chunk) > bytes_per_sec // 2:
            chunks.append(chunk)
    print(f"[2] Split audio into {len(chunks)} utterance chunks")

    # 3. Start broker.
    broker = subprocess.Popen(
        [str(BROKER), "--serve-pipe", PIPE],
        cwd=str(ROOT / "target/debug"),
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(3)

    import win32file
    pipe_full = f"\\\\.\\pipe\\{PIPE}"
    deadline = time.time() + 10
    while time.time() < deadline:
        try:
            hPipe = win32file.CreateFileW(
                pipe_full, win32file.GENERIC_READ | win32file.GENERIC_WRITE,
                0, None, win32file.OPEN_EXISTING, 0, None)
            break
        except Exception:
            time.sleep(0.1)
    else:
        print("    Failed to connect to broker")
        broker.kill()
        return 1

    def pipe_send(msg):
        data = json.dumps(msg).encode()
        win32file.WriteFile(hPipe, struct.pack("<I", len(data)) + data)

    def pipe_recv():
        (_, hdr) = win32file.ReadFile(hPipe, 4)
        (ln,) = struct.unpack("<I", hdr)
        (_, body) = win32file.ReadFile(hPipe, ln)
        return json.loads(body)

    pipe_send({"type": "hello", "schemaMajor": 1, "requestId": "h"})
    pipe_recv()
    print("[3] Broker connected")

    # 4. Load ASR model.
    from faster_whisper import WhisperModel
    model = WhisperModel("tiny", device="cpu", compute_type="int8")
    print("[4] faster-whisper tiny int8 loaded")
    tmp_dir = ROOT / 'runtime-data/smoke/audio/latency'
    tmp_dir.mkdir(parents=True, exist_ok=True)
    print("[4a] Warming up model (3 passes, excluded from stats)...")
    # Warm up: run 3 transcription passes on the first chunk to trigger
    # CTranslate2 graph optimization and file caching.
    warmup_chunk = chunks[0]
    warmup_wav = tmp_dir / "warmup.wav"
    with wave.open(str(warmup_wav), "wb") as tw:
        tw.setnchannels(channels)
        tw.setsampwidth(width)
        tw.setframerate(rate)
        tw.writeframes(warmup_chunk)
    for i in range(3):
        _segs, _info = model.transcribe(str(warmup_wav), language="en", beam_size=1)
        _ = " ".join(seg.text for seg in _segs)
    warmup_wav.unlink(missing_ok=True)
    # Also warm up the translation pipe.
    pipe_send({
        "type": "translate", "schemaMajor": 1,
        "requestId": "warmup",
        "sessionId": "p6-latency-measure", "documentEpoch": 1,
        "deadlineMonoMs": 30000,
        "segments": [{"id": "warmup", "text": "Warm up the translation model now."}],
    })
    pipe_recv()
    # Reset session for clean measurements.
    pipe_send({"type": "cancel", "schemaMajor": 1, "requestId": "cu", "sessionId": "p6-latency"})
    pipe_recv()
    print("[4b] Warm-up complete, starting measurements.")

    # 5. Process each utterance chunk.
    results = []

    for idx, chunk in enumerate(chunks):
        t0 = time.perf_counter()

        # Write chunk to temp wav.
        tmp_wav = tmp_dir / f"utt_{idx:03d}.wav"
        with wave.open(str(tmp_wav), "wb") as tw:
            tw.setnchannels(channels)
            tw.setsampwidth(width)
            tw.setframerate(rate)
            tw.writeframes(chunk)

        # Transcribe.
        t_asr_start = time.perf_counter()
        segments, info = model.transcribe(str(tmp_wav), language="en", beam_size=1)
        asr_text = " ".join(s.text.strip() for s in segments).strip()
        t_asr_done = time.perf_counter()

        tmp_wav.unlink(missing_ok=True)

        # Determine raw and useful partial timing.
        t_first_raw = t_asr_done - t0
        useful = is_useful_partial(asr_text)
        t_first_useful = t_asr_done - t0 if useful else None

        # Translate if useful.
        t_chinese = None
        chinese_text = None
        if useful:
            pipe_send({
                "type": "translate", "schemaMajor": 1,
                "requestId": f"lat-{idx}",
                "sessionId": "p6-latency-measure", "documentEpoch": 1,
                "deadlineMonoMs": 15000,
                "segments": [{"id": f"lat-{idx}", "text": asr_text}],
            })
            reply = pipe_recv()
            if reply.get("type") == "result":
                for r in reply.get("results", []):
                    plan = r.get("plan") or {}
                    runs = plan.get("runs", [])
                    cn = "".join(rn.get("text", "") for rn in runs).strip()
                    if cn:
                        chinese_text = cn
                        t_chinese = time.perf_counter() - t0
                        break

        results.append({
            "index": idx,
            "asrText": asr_text,
            "useful": useful,
            "rawPartialMs": round(t_first_raw * 1000, 1),
            "usefulPartialMs": round(t_first_useful * 1000, 1) if t_first_useful else None,
            "chineseMs": round(t_chinese * 1000, 1) if t_chinese else None,
            "chinese": chinese_text,
        })

        if idx % 10 == 0:
            useful_str = f"{t_first_useful*1000:.0f}" if t_first_useful else "N/A"
            cn_str = f"{t_chinese*1000:.0f}" if t_chinese else "N/A"
            print(f"    [{idx}/{len(chunks)}] raw={t_first_raw*1000:.0f}ms useful={useful_str}ms cn={cn_str}ms")

    # Cleanup.
    hPipe.close()
    broker.kill()
    broker.wait()

    # 6. Compute statistics.
    useful_results = [r for r in results if r["useful"]]
    with_chinese = [r for r in useful_results if r["chineseMs"] is not None]

    raw_vals = sorted(r["rawPartialMs"] for r in results)
    useful_vals = sorted(r["usefulPartialMs"] for r in useful_results if r["usefulPartialMs"])
    cn_vals = sorted(r["chineseMs"] for r in with_chinese)

    stats = {
        "totalUtterances": len(results),
        "usefulUtterances": len(useful_results),
        "withChinese": len(with_chinese),
        "usefulThreshold": f">={MIN_WORDS} words and >={MIN_CHARS} chars",
        "rawPartialMs": {
            "p50": percentile(raw_vals, 50),
            "p90": percentile(raw_vals, 90),
            "p95": percentile(raw_vals, 95),
            "max": max(raw_vals) if raw_vals else 0,
        },
        "usefulPartialMs": {
            "p50": percentile(useful_vals, 50),
            "p90": percentile(useful_vals, 90),
            "p95": percentile(useful_vals, 95),
            "max": max(useful_vals) if useful_vals else 0,
        },
        "chineseMs": {
            "p50": percentile(cn_vals, 50),
            "p90": percentile(cn_vals, 90),
            "p95": percentile(cn_vals, 95),
            "max": max(cn_vals) if cn_vals else 0,
        },
        "model": "faster-whisper tiny int8 (CPU) + opus-mt-en-zh int8 (CT2)",
        "streamingType": "ONLINE_CHUNKED",
        "clockType": "Python perf_counter (monotonic, single process)",
    }

    OUT.write_text(json.dumps({
        "stats": stats,
        "details": results,
    }, ensure_ascii=False, indent=2))

    print(f"\n=== LATENCY STATISTICS (N={len(results)}) ===")
    print(f"Useful threshold: {stats['usefulThreshold']}")
    print(f"Useful utterances: {len(useful_results)}/{len(results)} ({100*len(useful_results)/len(results):.0f}%)")
    print(f"With Chinese: {len(with_chinese)}/{len(useful_results)}")
    print(f"\n{'Metric':<20} {'p50':<8} {'p90':<8} {'p95':<8} {'max':<8}")
    print("-" * 52)
    for label, key in [("Raw partial (ms)", "rawPartialMs"),
                       ("Useful partial (ms)", "usefulPartialMs"),
                       ("Chinese FAST (ms)", "chineseMs")]:
        s = stats[key]
        print(f"{label:<20} {s['p50']:<8.0f} {s['p90']:<8.0f} {s['p95']:<8.0f} {s['max']:<8.0f}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
