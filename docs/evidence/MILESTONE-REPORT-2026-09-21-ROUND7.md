# Ambient Translate Milestone Report — 2026-09-21 (Round 7, Closure Phase)

## 1 Starting Commit

`f4a35db`

## 2 New Commits

```text
feat(p8): ENGINEERING PASS - full closed loop on Android (three modes DOM, dynamic DOM, offline, perf)
feat(p3,p5): cross-origin graceful-unsupported + nav fresh-content; tracking matrix 4/4
feat(p6,p7b): latency re-measured (N=67 fresh evidence) + corpus expanded to 146 segments
feat(p7b,p5): MADLAD-400-3B candidate comparison (+10.2 BLEU) + UIA handle-leak fixes
```

## 3 Gate Matrix

| Gate | Status | One-line evidence |
|---|---|---|
| P8-ENGINEERING | **PASS** | 3 modes on DOM (pixel-diff 12.5/13.5%), dynamic DOM (1 new call only), offline airplane (14/14, network unreachable), perf EMULATOR-marked |
| P8-LOCAL-NMT / P5-OCR-DEFAULT | PASS | ledger aliases per closure instructions |
| P3-CROSS-ORIGIN-NAV | PASS | graceful-unsupported; post-nav fresh content translated |
| P3-TRACKING-MATRIX | PASS | move/resize => 0 provider calls (4/4) |
| P6-LATENCY-REMEASURE | PASS | fresh N=67: p50 457 / p90 1234 / p95 1308 / max 1593ms (under soak load) |
| P7B-CORPUS-EXPANSION | PASS | 146 segments (122 new, 4 layers) |
| P7B-CANDIDATE-COMPARISON | PASS | MADLAD-3B BLEU 58.22 vs OPUS 47.98 (+10.2); technical +25 |
| P5-SOAK-30MIN | **FAIL_ON_HANDLES** | 3 runs: RAM/providers/queue PASS; handles +114/+134/+128 — open defect, not waived |
| P3-FULL | IN_PROGRESS | Chrome leg BLOCKED_EXTERNAL; 'Do Do Do' residue |
| P5-FULL | IN_PROGRESS | soak handles defect open |
| P6-FULL | IN_PROGRESS | VAD/ASR matrix + subtitle soak pending |
| P7B | IN_PROGRESS | P7D human review BLOCKED_EXTERNAL; profile wiring release-phase |
| P8-DEVICE / P7D / P11 | BLOCKED_EXTERNAL | unchanged |

## 4 P8 Android

- **Three modes**: ContractPipeline runs the shared-core contract end-to-end (analyze → prepare → local NMT → accept → RenderPlan); the injected renderer rewrites tagged text nodes per mode. Verified by pairwise screenshot pixel-diffs (ORIGINAL vs TRANSLATED 12.5%, TRANSLATED vs BILINGUAL 13.5%) — the page DOM genuinely changes, not just Compose state.
- **Dynamic DOM**: MutationObserver reports only new subtrees; fixture: initial 4 segments/4 NMT calls, then 1 inserted paragraph → 1 new call (4→5). Old-paragraph provider calls = 0; no whole-page retranslate.
- **Offline**: svc wifi+data disabled, ping unreachable the whole run, page from inline URL-safe-base64 (zero network); NMT ready + 14/14 translated + mode switches offline. cloudCalls=0, pcDependency=0.
- **Local NMT**: prior-round evidence (ONNX int8 + Rust spm via UniFFI).
- **Performance (EMULATOR)**: APK 101.6MB, models 107.9MB, cold load 1274–1719ms, first translation 484ms, ~970ms/segment, peak RSS 702MB, cache-free decoder.

## 5 P8 Verdict

**P8-ENGINEERING PASS** (emulator; P8-DEVICE BLOCKED_EXTERNAL; release-ready NOT claimed).

## 6 P5

- Tracking: 4/4 tests (move/resize/minimize-restore zero calls; text change re-translates; engine dedup on live desktop).
- Overlay loop: zero provider calls in all three 30-min soaks — no self-feedback loop.
- Soak: FAIL_ON_HANDLES — see matrix. Two root-cause attempts (cached CUIAutomation static; FinalReleaseComObject per visited element) committed but insufficient; remaining suspect is dynamic-dispatch COM RCW minting. Open defect.
- Verdict: P5-FULL IN_PROGRESS (one defect + subtitle soak).

## 7 P3

- Chrome: automated leg BLOCKED_EXTERNAL (v136+ removed --load-extension); manual developer-mode path documented; Chromium never claimed as Chrome.
- iframe: cross-origin-no-permission = graceful unsupported (contentDocument NULL, page unbroken, zero errors); same-origin translated (prior round).
- shadow: translated (prior round, re-verified in matrix).
- navigation: post-popstate fresh paragraph translated (cjk 11); no stale carryover observed.
- Verdict: P3-FULL IN_PROGRESS — remaining items are the Chrome leg (external) and a quality residue.

## 8 P6

- Latency before/after (fresh evidence): before-fix p95 ~14.8s / max ~86s → now p95 1.31s / max 1.59s (measured under concurrent soak load; unloaded prior run max 0.97s). p50 457ms.
- Scheduler: 8/8 tests (latest-wins, bounded, cancel-aware).
- VAD / ASR matrices + 30-min subtitle soak: NOT_RUN this round (queued).

## 9 P7B

- Corpus: 146 measured segments (technical 25 / web 20 / UI 25 / subtitle 52 + 24 seed).
- Candidates: MADLAD-400-3B (Apache-2.0) BLEU 58.22 / chrF 51.96 vs OPUS 47.98/42.26 on the same 122; technical layer 35.5→60.6. Decision: OPUS stays DEFAULT; MADLAD = desktop quality-profile candidate.
- Metrics: BLEU, chrF, negation 13/13 both, numbers 1/1 both, repetition 0-1, no traditional-only chars.

## 10 Tests

- C#: 96 + 4 (tracking) + soak (long-running) = 101 green in normal runs.
- Rust: 82 core (+3 targets). JS: 20 extension + scanner suites. Android: emulator E2E via logcat/UI-dump.

## 11 Security

- OCR path DOM>UIA>OCR with sensitive-before-UIA intact; capture teardown epoch-invalidation; Android INTERNET-only + offline-verified; no cloud calls anywhere.

## 12 Bugs

- MADLAD tag convention (target tag on source side) — two ~0-BLEU harness runs before the fix.
- UIA handle leak: two fixes landed (cached automation static; per-element FinalReleaseComObject), defect still open — documented.
- adb `input text` 1.8KB limit (chunked/share-intent); inline: base64 for offline pages; isValidUrl inline: acceptance.

## 13 Models/Licenses

- MADLAD-400-3B-CT2: Apache-2.0 (hf-mirror santhosh/madlad400-3b-ct2), 2.95GB, license-first verified.
- No other model changes; ORT 1.22.0 + PP-OCRv4 + opus-mt unchanged from round 6.

## 14 Blockers

P8-DEVICE (no phone), P7D (human review), P11 (iOS), Chrome automated leg (browser policy), P5 soak handles (open defect).

## 15 Git

Local commits only; no push/tag/release ever; working tree clean apart from gitignored runtime-data.
