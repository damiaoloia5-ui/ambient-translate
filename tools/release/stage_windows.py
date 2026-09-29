#!/usr/bin/env python3
"""P0F deterministic Windows release staging.

Single source of truth for the staged release directory
(runtime-data/release/windows): rebuilds the WPF app (Release,
self-contained), copies the current release broker + all runtime
DLLs, stages models (translation + ASR + VAD) with the exact layout
the app resolves at runtime, and writes a build manifest (HEAD,
timestamps, SHA256 of every payload). The MSI generator consumes
this directory; nothing is hand-copied anymore.

Every subprocess call is a FIXED literal argv list (no shell, no
user input anywhere in this tool).

Usage: python tools/release/stage_windows.py [--skip-build]
"""
from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STAGE = ROOT / "runtime-data/release/windows"


def publish_app() -> None:
    print("publishing WPF app (Release, self-contained, win-x64)...")
    r = subprocess.run(
        ["dotnet", "publish", str(ROOT / "apps/windows/AmbientTranslate.Windows.csproj"),
         "-c", "Release", "-r", "win-x64", "--self-contained", "true",
         "-o", str(STAGE)],
        cwd=str(ROOT), capture_output=True, text=True)
    if r.returncode != 0:
        print(r.stdout[-2000:], r.stderr[-2000:])
        raise SystemExit("dotnet publish failed")


def build_broker() -> None:
    print("building release broker...")
    r = subprocess.run(["cargo", "build", "--release", "-p", "ambient-broker"],
                       cwd=str(ROOT), capture_output=True, text=True)
    if r.returncode != 0:
        print(r.stderr[-2000:])
        raise SystemExit("cargo build failed")


def build_extension() -> None:
    print("building browser extension...")
    r = subprocess.run(["node", "build.mjs"],
                       cwd=str(ROOT / "extensions/browser-extension"),
                       capture_output=True, text=True)
    if r.returncode != 0:
        print(r.stderr[-1500:])
        raise SystemExit("extension build failed")


def git_head() -> str:
    r = subprocess.run(["git", "rev-parse", "HEAD"], cwd=str(ROOT),
                       capture_output=True, text=True)
    return r.stdout.strip()


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    h.update(path.read_bytes())
    return h.hexdigest()


def clean_stage() -> None:
    if STAGE.exists():
        shutil.rmtree(STAGE, ignore_errors=True)
    STAGE.mkdir(parents=True, exist_ok=True)


def stage_broker_runtime() -> None:
    for name in ("ambient-broker.exe", "ct2-host.dll", "ctranslate2.dll",
                 "onnxruntime.dll", "libiomp5md.dll", "cudnn64_9.dll"):
        src = ROOT / "target/release" / name
        if src.exists():
            shutil.copy2(src, STAGE / name)
        else:
            print(f"  (missing, skip: {name})")


def stage_models() -> None:
    def cp(src: Path, rel: str) -> None:
        dst = STAGE / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)

    for f in (ROOT / "runtime-data/models/opus-mt-en-zh-ct2").iterdir():
        if f.is_file():
            cp(f, f"models/opus-mt-en-zh-ct2/{f.name}")
    hf = ROOT / "runtime-data/models/opus-mt-en-zh-hf"
    for name in ("source.spm", "target.spm", "vocab.json", "config.json"):
        cp(hf / name, f"models/opus-mt-en-zh-hf/{name}")
    asr = ROOT / "runtime-data/models/sherpa-zipformer-en-2023-06-26"
    for name in ("encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
                 "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
                 "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
                 "tokens.txt"):
        cp(asr / name, f"models/asr/{name}")
    cp(ROOT / "runtime-data/models/silero-vad/silero_vad.onnx",
       "models/vad/silero_vad.onnx")
    paddle = ROOT / "runtime-data/models/paddle-ocr"
    if paddle.is_dir():
        shutil.copytree(paddle, STAGE / "models/paddle-ocr", dirs_exist_ok=True)


def stage_extension() -> None:
    ext = STAGE / "extensions"
    ext.mkdir(parents=True, exist_ok=True)
    for f in (ROOT / "extensions/browser-extension/dist").iterdir():
        shutil.copy2(f, ext / f.name)


def write_manifest() -> None:
    rows = []
    for p in sorted(STAGE.rglob("*")):
        if p.is_file() and p.name != "build-manifest.json":
            rows.append({"path": str(p.relative_to(STAGE)), "sha256": sha256(p),
                         "bytes": p.stat().st_size})
    manifest = {
        "generatedAt": datetime.now(timezone.utc).isoformat(),
        "gitHead": git_head(),
        "files": rows,
    }
    (STAGE / "build-manifest.json").write_text(json.dumps(manifest, indent=1),
                                               encoding="utf-8")
    print(f"staged {len(rows)} files; HEAD {manifest['gitHead'][:12]}")


def main() -> int:
    if "--skip-build" in sys.argv:
        write_manifest()
        return 0
    clean_stage()
    publish_app()
    build_broker()
    stage_broker_runtime()
    stage_models()
    build_extension()
    stage_extension()
    write_manifest()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
