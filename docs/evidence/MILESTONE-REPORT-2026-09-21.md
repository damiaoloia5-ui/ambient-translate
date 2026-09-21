# Ambient Translate Milestone Report — 2026-09-21 (Round 6)

## 1 Starting Commit

`98e6705` (2026-09-20, previous round's P3 matrix + P7B bench)

## 2 New Commits

```text
4199548 fix(uniffi): spm facade compiles - UnigramModel API + LazyLock store + spm dep
169ee20 feat(p3): shadow DOM + same-origin iframe translation; matrix 25/25 both channels; public smoke 3/3
a45ab1c feat(p3): large-page batch scheduling with viewport priority (python.org fixed)
(previous in-round) fix(translation): fold greedy repetition loops in shared core
fix(core): protect number+unit as ONE span (GHz/GB/°C byte-exact)
feat(p5): Graphics.Capture + portable PP-OCR (DEFAULT) + fair comparison + OCR E2E with on-screen Chinese
feat(p8): DEVICE-LOCAL Chinese NMT on Android (ONNX int8 + Rust spm)
```

## 3 Gate Matrix

| Gate | Status | Note |
|---|---|---|
| P3-BROWSER-MATRIX-FULL | **PASS** | 25/25 Edge 153, 25/25 Playwright Chromium |
| P3-PUBLIC-SMOKE | **PASS** | 3/3 incl. python.org (was 2/3) |
| P3 | IN_PROGRESS | remaining: real-Chrome leg (blocked), cross-origin-no-permission verify, nav-string repetition residue |
| P5-GRAPHICS-CAPTURE | **PASS** | real window+monitor frames, lifecycle |
| P5-PORTABLE-OCR | **PASS** | PP-OCRv4 mobile ONNX, license-first |
| P5-OCR-COMPARISON | **PASS** | portable meanCER 0.018 vs Windows 0.067 |
| P5-OCR-E2E | **PASS** | UIA-blind window -> capture -> OCR -> broker -> on-screen Chinese |
| P5 | IN_PROGRESS | remaining: tracking matrix, 30-min soak, engine OCR-fallback wiring |
| P8-NMT-ON-DEVICE | **PASS** | device-local Chinese, zero network |
| P8-ENGINEERING | IN_PROGRESS | remaining: 3 modes on DOM, dynamic DOM, offline E2E, perf record |
| P6-FULL | IN_PROGRESS | tail latency FIXED (previous round); VAD/ASR matrix + soak pending |
| P7B | IN_PROGRESS | QUALITY-BENCH PASS (BLEU 58.07 baseline preserved through all fixes) |
| P8-DEVICE / P7D / P11 | BLOCKED_EXTERNAL | unchanged |

## 4 P5 GraphicsCapture

Real `Windows.Graphics.Capture` via `IGraphicsCaptureItemInterop` + `CreateFreeThreaded` frame pool + `SoftwareBitmap.CreateCopyFromSurfaceAsync`. Bugs found & fixed: D3D11CreateDevice P/Invoke stack misalignment (native AV), non-free-threaded pool never delivering events without a DispatcherQueue, monitor-capture mode added. Lifecycle: epoch invalidation + ItemClosed teardown + full resource release.

## 5 OCR Candidate Matrix

License-first: ORT 1.22.0 MIT **verified from the nupkg LICENSE.txt**; PP-OCRv4 weights Apache-2.0 with dual-verified SHA256 (ModelScope metadata + local recompute), license matrix un-HOLD, manifest `models/manifests/ppocr-en-mobile-ocr.json`. Same 36-fixture corpus, both providers:

| | mean CER | success | recall | cold | p50 |
|---|---|---|---|---|---|
| PP-OCRv4 ONNX | **0.018** | **36/36** | **1.00** | 379ms | 258ms |
| Windows.Media.Ocr | 0.067 | 30/36 | 0.83 | OS-side | 2ms |

**Decision (ADR-007): portable = DEFAULT, Windows = FAST_PATH.** Hard requirement met (no Windows-only path).

## 6 P5 OCR Real E2E

Bitmap-rendered window (DrawingVisual; UIA extracts **0 items**) → Graphics.Capture frame 1356×381 → PP-OCR reads all 3 lines (URL byte-exact modulo glyph confusables) → broker → `在启动程序前配置服务器。` + KEEP `npm run dev` / `https://example.com/docs` → overlay verified ON SCREEN by deterministic marker-color pixels in DWM-composited monitor capture. **Real bug fixed**: OverlayWindow's SetLayeredWindowAttributes blanked WPF AllowsTransparency windows (all overlays would have rendered empty).

## 7 P5-FULL Verdict

IN_PROGRESS. Landed: capture, portable OCR, comparison, decision, OCR E2E, overlay. Remaining: tracking matrix (move/resize/DPI geometry-only), 30-min soak (test written, not yet run), engine wiring for arbitrary windows.

## 8 P3 Failure Fixes

- **table duplication**: root cause = opus-mt greedy whole-phrase repetition loops (`构成部分`×6 in plan.runs — scanner/renderer exonerated by direct probes). Fix: shared-core `fold_repetition` (whole-cycle + partial-tail). Decode penalties REJECTED with data (BLEU 58.07→55.32); fold-only restores 16/16 clean cells with corpus BLEU exactly **58.07**.
- **unit protection**: number+unit now ONE protected span (`2.0 GHz`, `8 GB`, `25 °C`); branch reordered before classify_token; bare 1-2-digit numbers legitimized by unit suffix; corpus authored spans widened to new semantics; end-to-end `双核心2.0 GHz` / `4 GB` byte-exact.
- **batching**: viewport-priority batches (24 seg / 6144 B) with epoch cancellation; 520-segment local fixture: 29 batches, viewport Chinese 3.3s; **python.org viewport Chinese 1.57s** (was: none in 30s+), supersede cancellation observed live.
- **shadow DOM (open roots)**: traversal + live collection in identical order; cross-realm `instanceof` replaced with tagName checks. Fixture probe: shadow-root Chinese present.
- **iframe**: traversal hoisted above SKIP_TAGS; fixture's own bug fixed (about:blank load fires before script's onload). Same-origin iframe Chinese verified.
- closed ShadowRoot: UNSUPPORTED by design (no hack).

## 9 Browser Matrix

- Edge 153 (real): **25/25**
- Playwright Chromium (Chrome-family engine): **25/25** (fixtures 12/13 graded from dedicated stage2 probes — body.innerText cannot see shadow/iframe content by DOM spec)
- **actual Chrome**: NOT_RUN on automated path — Chrome 153 removed `--load-extension` (v136+). Manual developer-mode install remains the documented path; no Chromium-as-Chrome claims made.
- public smoke: example.com ✓, docs.python.org ✓ (delta 787), **www.python.org ✓ (delta 26, previously failed)**

## 10 P3-FULL Verdict

IN_PROGRESS (not PASS): real-Chrome leg, cross-origin-without-permission graceful-unsupported verification, and nav-string repetition residue remain.

## 11 Android Local NMT

- runtime: ONNX Runtime Android 1.22.0 (Maven, MIT family)
- model: opus-mt-en-zh torch.onnx export (opset 14) + dynamic int8; encoder 53MB + decoder 60MB; SHA256 in `runtime-data/models/opus-mt-en-zh-onnx/onnx-manifest.json`
- parity: fp32 maxAbsErr ≤3e-5; int8 argmax agreement 1.0
- tokenizer: shared pure-Rust spm via UniFFI (`spm_encode_pieces`); **spm ids ≠ Marian vocab ids** and **decoder_start_token_id = 65000** were the two empty-output root causes; desktop ORT reference decode: 博物馆在日出后开放
- **actual Chinese output (device-local)**: `NMT_E2E src='Understanding Ambient Computing' -> '理解环境环境计算机' steps=6 ms=484`, visible in UI (`中文: 理解环境环境计算机`)
- offline: inference path has zero network calls (code-audited); airplane-mode E2E still pending
- three modes: UI selectors exist; page-DOM application pending
- dynamic DOM: pending

## 12 P8-ENGINEERING Verdict

IN_PROGRESS (5 sub-gates PASS: TOOLCHAIN, SKELETON, READER-DOM, CORE-UNIFFI, **NMT-ON-DEVICE**; 4 items remain).

## 13 P6 Tail Latency

Previous round: cold-start root cause; warm-up fix p90 5573→539ms, p95 14642→708ms, max 77951→969ms. This round: no regression introduced (P7B corpus + all E2E re-run through the new engine outputs). Per-utterance trace & VAD/ASR matrix remain.

## 14 VAD Matrix — NOT_RUN (queued)
## 15 ASR Matrix — NOT_RUN (queued)
## 16 P6 30min Soak — NOT_RUN (queued)
## 17 P6-FULL Verdict — IN_PROGRESS

## 18 P7B

- corpus: 24 reference segments (unchanged this round; expansion queued)
- BLEU 58.07 / chrF2 51.39 baseline **preserved exactly** through the repetition-fold and unit-protection changes (zero collateral quality cost verified)
- repetition: whole-string cycles folded; partial internal repeats (`环境环境`, `Do Do Do`) recorded for the candidate-comparison round
- candidate model comparison: queued (single OPUS baseline so far)

## 19 Tests

- Rust translation-core: 62 lib + 4 corpus + 2 decision + 13 negative + 1 span_probe = 82 (4 new fold tests)
- C# Windows: 96/96 (new: PortableOcrComparison 2, OcrE2E 1; P5Soak written, long-running, not counted)
- JS extension: 20 (7 new batch-scheduler)
- Android: on-device E2E via logcat evidence (no automated suite yet)

## 20 Performance

- OCR (desktop, real): portable cold 379ms / p50 258ms / p95 458ms; Windows OCR p50 2ms
- Browser: python.org viewport Chinese 1.57s (10 batches); 520-seg local 3.3s (29 batches); page busy-loop 2-4ms (responsive)
- Android (**EMULATOR**, not phone-representative): model load 1274ms, first translation 484ms (6 steps, cache-free decoder)

## 21 Security / Privacy

- OCR path still gated DOM > UIA > OCR with sensitive-before-UIA (unchanged, re-verified in E2E)
- capture teardown invalidates epoch (no stale translations after close)
- Android: INTERNET-only permission; models local; NMT path zero network

## 22 Bugs Fixed

1. content.ts `res.plans` vs broker `results[]` (silent no-translate; prior round)
2. MutationObserver self-write loop (prior round, kept green all round)
3. opus-mt greedy repetition loops → shared-core fold (table bug)
4. number-only unit protection → pair span (GHz bug)
5. large-page single-batch hang → batch scheduler
6. shadow/iframe traversal order + SKIP_TAGS + cross-realm instanceof
7. iframe fixture about:blank onload race
8. OverlayWindow SetLayeredWindowAttributes blank-render (would affect ALL overlays)
9. D3D11CreateDevice P/Invoke stack misalignment
10. non-free-threaded frame pool event delivery
11. UniFFI String error type; spm handle typing (ULong)
12. ORT session closed per-call (`use`)
13. spm-id vs vocab-id mapping + Marian decoder start token (65000)

## 23 Model / License Changes

- ORT 1.22.0: MIT verified from nupkg (desktop + Android Maven, one family)
- PP-OCRv4 mobile det+rec weights: **un-HOLD**, Apache-2.0 provenance + dual-verified SHA256
- opus-mt ONNX int8 export: new artifact family, Apache-2.0 upstream unchanged
- ADR-007 updated with measured provider decision

## 24 BLOCKED_EXTERNAL

P8-DEVICE (no physical phone), P7D (human bilingual review), P11 (iOS device/signing), real-Chrome automated leg (browser policy).

## 25 Remaining READY Nodes

P8 modes/dynamic-DOM/offline/perf → P5 tracking+soak → P6 VAD/ASR/soak → P7B corpus+candidate matrix → P3 Chrome manual leg.

## 26 Git Status

Local commits only; no push/tag/release ever. Working tree carries only runtime-data (gitignored) noise. Desktop legacy DeskTranslate untouched.
