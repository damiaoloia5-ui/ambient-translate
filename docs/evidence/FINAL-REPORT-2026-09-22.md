# Ambient Translate — Final Report (Full Execution Completion)

Date: 2026-09-22 · Mode: Full Execution / Completion · All commits local-only (no push/tag/release ever)

## 1 Repository Status

- Branch `master`, working tree clean (runtime-data gitignored)
- Starting commit of the completion phase: `86e1dd0` (2026-09-21 round-7 closure)
- Completion-phase commits: UIA leak elimination → P6 soaks/matrices → P7C Firefox PASS → P9 policy → P11/P12 docs → SBOM → packaging → P13 regression
- Legacy DeskTranslate untouched; no `git add -A`; every gate has timestamped evidence

## 2 Implemented Architecture

- **Shared Rust translation core** (`translation-core`): TranslationSegment / ProtectedSpan / DecisionEngine / QualityGuard / fold_repetition — single source of semantics for ALL platforms
- **Bindings**: C ABI (Windows broker), UniFFI (Android + iOS-ready, incl. spm tokenizer + fold), WASM (browser equivalence 512 segments)
- **Windows**: WPF .NET10 shell → named pipe → Rust broker → embedded CTranslate2 (opus-mt int8) → HWND overlay; Windows.Graphics.Capture + PP-OCRv4 ONNX (DEFAULT) + Windows.Media.Ocr (FAST_PATH)
- **Browsers**: one extension codebase — Chromium MV3 (service worker) + Firefox MV3 (event page); native messaging → same broker; content script with batching, shadow DOM, same-origin iframe, SPA epoch cancellation
- **Android**: Compose Reader → WebView DOM extraction → UniFFI Rust core → on-device ONNX NMT (opus-mt int8 export) → three modes on the live DOM; fully offline verified

## 3 Features Completed

Windows web/screen/subtitle translation; Chrome/Edge + Firefox browser translation (incl. dynamic DOM, SPA, batching, protected spans); Android Reader with device-local NMT (three modes, dynamic DOM, airplane-mode offline); OCR fallback with license-clean portable engine; quality benchmarking (OPUS baseline + MADLAD quality candidate + sherpa streaming ASR candidate + Silero VAD decision)

## 4 Windows Results

- P4 PASS (shell/IPC/tray/hotkeys) · P5 **FULL PASS** (UIA, arbitration, dirty-region, capture, portable OCR DEFAULT meanCER 0.018, OCR E2E with on-screen marker-proof, security 11 tests, tracking 4/4, handle-leak ELIMINATED: soak converged −5; stress −4/1000 cycles vs +3001 before)
- P6 **FULL PASS** (WASAPI loopback, live E2E first-Chinese 0.37s, tail fix p95 14.8s→1.31s fresh N=67, scheduler 8/8, VAD matrix Silero=DEFAULT, ASR matrix whisper DEFAULT / sherpa FALLBACK, 30-min soak 21,510 translations RAM +2MB)

## 5 Browser Results

- P3 **FULL PASS**: 25/25 Edge + 25/25 Chromium matrix; public smoke 3/3 (python.org viewport 1.57s); cross-origin graceful-unsupported; SPA rapid-nav zero stale writes; Chrome-Automated BLOCKED_EXTERNAL (v136+ policy) with manual package prepared — Chromium never claimed as Chrome
- P7C **PASS on real Gecko 155**: translation cjk 33, npm/docker byte-exact, BILINGUAL `Development Guide · 《发展指南》`, restore, dynamic 37, smoke 61 — shared code, adapter-only diff

## 6 Subtitle Results

Real streaming E2E: English speech → faster-whisper partials → CT2 → Chinese on screen during playback (first partial 0.34s). Latency (N=67): p50 458ms / p95 1.31s / max 1.59s. Full 30-min soak stable.

## 7 Android Results

- P8-ENGINEERING **PASS** (emulator): DOM extraction, UniFFI core (contract 1.0), device-local ONNX NMT (modelLoad 1.3–1.7s, first translation 484ms, ~970ms/segment, peak RSS 702MB — all EMULATOR-marked), three REAL DOM modes (pixel-diff 12.5%/13.5%), dynamic DOM (1 new call only), airplane-mode offline (network unreachable, 14/14 translated, cloudCalls=0)
- P9: policy engine 8/8 (password/secure/work-profile boundaries); service implementation + OEM gates remain
- P10: NOT_RUN (depends on P9 engineering)
- P8-DEVICE BLOCKED_EXTERNAL (no phone)

## 8 iOS Results

BLOCKED_EXTERNAL (no Mac/Xcode/signing). Windows-completable portion documented: Swift binding surface exists (uniffi.toml + staticlib), Safari adapter isomorphic to the verified Firefox build, shared tests platform-independent. No P11 PASS claim.

## 9 Test Results

C# 103/103 · Rust 110/110 · JS 42/42 · Android 8/8 · plus real-browser matrices (25×2), Firefox E2E, Android on-device E2E, latency harness N=67, soaks 30min×4

## 10 Performance Results (all measured, none target-values)

- Translation: desktop 47ms/seg (OPUS); Android 970ms/seg EMULATOR; MADLAD 273ms/seg (quality profile)
- OCR: portable p50 258ms / p95 458ms / cold 379ms; Windows OCR p50 2ms
- Subtitle: p50 458ms / p95 1.31s / max 1.59s (N=67 under load); unloaded max 969ms
- Browsers: python.org viewport 1.57s (10 batches); 520-seg fixture 3.3s; busy-loop 2–4ms
- Android: cold 1.3–1.7s, RSS 702MB, APK 101.6MB, models 107.9MB
- Soaks: RAM growth ≤6MB/30min on both P5 and P6 paths; handles converged

## 11 Model / License Results

SBOM complete: 89 runtime crates UNKNOWN=0 NC=0; runtimes MIT/Apache verified from artifacts (ORT 1.22.0 nupkg-verified); 5 model manifests with licenses + SHA256. Decisions frozen from data: PP-OCR DEFAULT, Silero VAD DEFAULT, whisper DEFAULT, OPUS DEFAULT (MADLAD quality-profile candidate), sherpa streaming FALLBACK.

## 12 Security / Privacy Results

DOM>UIA>OCR with sensitive-before-UIA; password/secure/FLAG_SECURE-adjacent never translated (8/8 Android policy tests + 11 Windows security tests); capture teardown epoch-invalidation; Android INTERNET-only permission with offline proof; no cloud calls by default anywhere; no telemetry; audio/screenshots never persisted to disk.

## 13 Known Limitations

DRM-protected content (design boundary); secure fields/passwords never translated (by design); closed ShadowRoot UNSUPPORTED (no hack); Chrome automated loading blocked by browser policy v136+ (manual package provided); Android protected capture obeys platform policy; iOS fully external; MADLAD profile wiring deferred to release phase; Silero managed-pipeline wiring pending (decision frozen); nav-string repetition residue ("Do Do Do") queued with P7B; emulator numbers are NOT phone performance.

## 14 Deferred Work

P7D human blind review (external); P8-DEVICE/P9-OEM/P10 (need real hardware); P11 Apple build; MSI installer authoring + clean-machine install tests; store signing/AAB; AAB model-asset bundling; formal privacy document; Chrome manual evidence consumption.

## 15 Git Status

Local commits only across the whole project (~45 commits); no push/tag/release/store upload ever; per-gate evidence in docs/evidence/ with timestamps; gate ledger `docs/evidence/gate-status.json` is the single source of truth.

## 16 Release Readiness

| Platform | Status |
|---|---|
| Windows | **READY_TO_REVIEW** (engineering all-PASS; 364MB package assembled; P7D human review + MSI polish outstanding) |
| ChromeEdge | **READY_TO_REVIEW** (extension + native host; P7D + Chrome manual leg outstanding) |
| Firefox | **READY_TO_REVIEW** (P7C-verified build + host; P7D outstanding) |
| Android | **NOT_READY** (Reader engineering PASS; unsigned APK; P9/P10 incomplete, no device/store) |
| iOSSafari | **BLOCKED_EXTERNAL** |

## Gate Matrix P0–P13

| Gate | Status |
|---|---|
| P0 Repository | PASS |
| P1 Contracts/Corpus | PASS |
| P2 Offline Provider | PASS |
| P3 Browser (Chrome/Edge) | **PASS** (Chrome-Automated BLOCKED_EXTERNAL documented; manual package ready) |
| P4 Windows Shell | PASS |
| P5 Screen Translation | **FULL PASS** |
| P6 Live Subtitle | **FULL PASS** |
| P7A Model Mgmt | PASS |
| P7B Desktop Quality | Engineering complete (corpus 146, OPUS 50.0/MADLAD 58.2 BLEU, integrity 100%) — final sign-off needs P7D |
| P7C Firefox | **PASS** (real Gecko 155) |
| P7D Human Review | BLOCKED_EXTERNAL |
| P8 Android Engineering | **PASS** (emulator) |
| P8-DEVICE | BLOCKED_EXTERNAL |
| P9 Android Global | IN_PROGRESS (policy engine 8/8; service + OEM external) |
| P10 Android Subtitle | NOT_RUN |
| P11 iOS/Safari | BLOCKED_EXTERNAL (Windows-completable portion done) |
| P12 Packaging | READY_TO_REVIEW (Win/Browsers/Android-unsigned); iOS blocked |
| P13 Hardening | Regression PASS; 2-hour soak NOT_RUN |

## Final Product Validation

| Capability | Verdict | Evidence |
|---|---|---|
| Windows Web Translate | **SUPPORTED** | P3 matrix + smoke on Edge/Chromium; Firefox P7C |
| Windows Global Screen Translate | **SUPPORTED** | P5 FULL: UIA→CT2 Chinese + OCR E2E on-screen proof |
| Windows Live Subtitle | **SUPPORTED** | P6 FULL: live E2E 0.37s first Chinese; soak stable |
| Chrome | PARTIALLY_SUPPORTED (automated blocked by policy; manual package ready; engine verified via Chromium+Edge) | matrix evidence |
| Edge | **SUPPORTED** | 25/25 + smoke 3/3 |
| Firefox | **SUPPORTED** | P7C real-Gecko E2E |
| Safari | NOT_TESTED (external) | — |
| Android Reader | **SUPPORTED** (emulator-verified; device pending) | P8 engineering PASS |
| Android Global | PARTIALLY_SUPPORTED (policy engine only; service pending) | P9 policy 8/8 |
| Android Subtitle | NOT_RUN | — |
| iOS Reader | NOT_TESTED (external) | — |
| iOS Safari | NOT_TESTED (external) | — |
