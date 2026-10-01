"""Per-window frame counts from the desktop reference encoder.

Reimplements the minimal fbank + encoder loop from
tools/e2e/p10_zipformer_protocol.py by IMPORTING it as a module (no
dynamic exec) and driving its classes directly.
"""
import importlib.util
import wave
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location(
    "zfp", ROOT / "tools/e2e/p10_zipformer_protocol.py")
zfp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(zfp)

w = wave.open(str(ROOT / "runtime-data/asr/p10_test_en.wav"))
pcm16 = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16)
pcm = pcm16.astype(np.float32) / 32768.0
pcm = np.concatenate([pcm, np.zeros(8000, dtype=np.float32)])
fb = zfp.Fbank()
fb.accept(pcm)
total = fb.n_frames_ready()
zf = zfp.Zipformer()
consumed = 0
counts = []
while consumed + zfp.CHUNK_FRAMES <= total:
    chunk = np.stack([fb.get_frame(t) for t in range(consumed, consumed + zfp.CHUNK_FRAMES)])
    enc = zf.run_encoder(chunk, consumed)
    counts.append(enc.shape[1])
    consumed += 32
print("frame counts:", counts)
