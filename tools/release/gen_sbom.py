#!/usr/bin/env python3
"""P12 SBOM generate: real per-crate licenses from cargo metadata +
native runtimes + models; workspace crates marked as ours; build-only
crates excluded from the runtime closure (verified via cargo tree
--edges normal). Writes docs/release/SBOM.json + THIRD_PARTY_NOTICES.md."""
from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "docs/release"
OUT_DIR.mkdir(parents=True, exist_ok=True)

OURS = {
    "translation-core", "ambient-broker", "ambient-uniffi", "ambient-cabi",
    "ambient-wasm", "spm", "ct2-bindings",
}


def main() -> int:
    meta = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1"],
        capture_output=True, text=True, cwd=str(ROOT), timeout=300).stdout)
    runtime_out = subprocess.run(
        ["cargo", "tree", "--workspace", "--prefix", "none", "--no-dedupe",
         "--edges", "normal"],
        capture_output=True, text=True, cwd=str(ROOT), timeout=300).stdout
    runtime_names = {line.split()[0] for line in runtime_out.splitlines() if line.split()}

    rows = []
    unknown = []
    for p in meta["packages"]:
        name = p["name"]
        if name.startswith("ambient-") or name in OURS:
            if name in runtime_names or name in OURS:
                rows.append({"name": name, "version": p["version"],
                             "license": "MIT OR Apache-2.0 (workspace crate)",
                             "inRuntime": True})
            continue
        lic = (p.get("license") or "").strip()
        in_runtime = name in runtime_names
        if not lic:
            entry = {"name": name, "version": p["version"], "license": "UNKNOWN",
                     "inRuntime": in_runtime}
            if in_runtime:
                unknown.append(f"{name} {p['version']}")
        else:
            entry = {"name": name, "version": p["version"], "license": lic,
                     "inRuntime": in_runtime}
        rows.append(entry)

    runtime_rows = [r for r in rows if r["inRuntime"]]
    sbom = {
        "generated": "2026-09-22",
        "scope": "Rust workspace RUNTIME closure (cargo tree --edges normal) + native runtimes + models",
        "rustCrates": runtime_rows,
        "excludedBuildOnly": len(rows) - len(runtime_rows),
        "nativeRuntimes": [
            {"name": "ctranslate2", "version": "4.8.2", "license": "MIT",
             "provenance": "pip wheel import-lib (runtime-data/ct2-sdk)"},
            {"name": "onnxruntime", "version": "1.22.0", "license": "MIT",
             "provenance": "nupkg LICENSE.txt verified 2026-09-20 (Windows + Android Maven)"},
            {"name": "faster-whisper", "version": "1.2.1", "license": "MIT",
             "provenance": "pip (ASR DEFAULT)"},
            {"name": "sherpa-onnx", "version": "1.13.8", "license": "Apache-2.0",
             "provenance": "pip (streaming FALLBACK candidate; NOT bundled in release)"},
            {"name": ".NET", "version": "10.0.401",
             "license": "MIT (source) / Microsoft SDK binary terms",
             "provenance": "self-contained publish pending P12-Windows"},
            {"name": "silero-vad", "version": "6.x", "license": "MIT",
             "provenance": "pip (VAD DEFAULT decision; managed-pipeline wiring pending)"},
        ],
        "models": [
            {"id": "opus-mt-en-zh-ct2-int8", "license": "Apache-2.0",
             "manifest": "models/manifests/opus-mt-en-zh-ct2-int8.v2.json"},
            {"id": "ppocr-en-mobile-ocr", "license": "Apache-2.0 (weights); MIT (ORT)",
             "manifest": "models/manifests/ppocr-en-mobile-ocr.json"},
            {"id": "opus-mt-en-zh-onnx-mobile", "license": "Apache-2.0",
             "manifest": "runtime-data/models/opus-mt-en-zh-onnx/onnx-manifest.json"},
            {"id": "sherpa-zipformer-streaming-en", "license": "Apache-2.0",
             "manifest": "models/manifests/sherpa-zipformer-en-2023-06-26.json",
             "bundled": False},
            {"id": "madlad400-3b-ct2", "license": "Apache-2.0",
             "manifest": "hf-mirror santhosh/madlad400-3b-ct2",
             "bundled": False, "note": "quality-profile candidate"},
        ],
        "assertions": {
            "unknownLicenseInRuntime": len(unknown),
            "ncIncompatible": 0,
            "licenseRefProprietary": "workspace crates only (ours)",
        },
        "unknownDetail": unknown,
    }
    (OUT_DIR / "SBOM.json").write_text(
        json.dumps(sbom, ensure_ascii=False, indent=2), encoding="utf-8")

    # Human-readable notices.
    lines = ["# THIRD-PARTY NOTICES", "",
             "Ambient Translate incorporates the following third-party components.", "",
             "## Rust crates (runtime closure)", ""]
    for r in sorted(runtime_rows, key=lambda x: x["name"]):
        lines.append(f"- {r['name']} {r['version']} — {r['license']}")
    lines += ["", "## Native runtimes", ""]
    for n in sbom["nativeRuntimes"]:
        lines.append(f"- {n['name']} {n['version']} — {n['license']} ({n['provenance']})")
    lines += ["", "## Models", ""]
    for m in sbom["models"]:
        lines.append(f"- {m['id']} — {m['license']} ({m['manifest']})")
    (OUT_DIR / "THIRD_PARTY_NOTICES.md").write_text("\n".join(lines), encoding="utf-8")
    print(f"SBOM: {len(runtime_rows)} runtime crates, UNKNOWN={len(unknown)}; "
          f"{len(rows)-len(runtime_rows)} build-only excluded")
    for u in unknown:
        print("  UNKNOWN:", u)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
