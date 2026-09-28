# P10 Android Live Subtitle — Engineering Gate Evidence

Date: 2026-09-28 · Result: **P10-ENGINEERING PASS** (device gates BLOCKED_EXTERNAL)

## Scope delivered (B1–B17)

| Item | Status | Evidence |
|---|---|---|
| B1 shared subtitle semantics | PASS | `SubtitleStateMachine` (P6 port: PARTIAL/FINAL lock, FAST/REFINED no-regress, LCP) + session epoch; `PartialTranslationScheduler` latest-wins |
| B2 AudioSource abstraction | PASS | `AudioSource` interface + PlaybackCapture/Microphone/Injected implementations |
| B3 official capture path | PASS | user tap → MediaProjection consent (activity result) → FGS → `AudioPlaybackCaptureConfiguration` → AudioRecord → PCM; no auto-grant, no bypass |
| B4 permission state machine | PASS | NOT_REQUESTED→REQUESTING→GRANTED/DENIED/REVOKED/STOPPED; denied never auto-retries, only `userInitiatedRetry` re-arms; unit tests |
| B5 foreground service | PASS | targetSdk 36 semantics discovered & honored: mediaProjection-typed `startForeground` requires PRIOR consent — unauthorized paths never enter the foreground (stop immediately); START_NOT_STICKY (no auto-restart); emulator test 4/4 |
| B6 capture boundary taxonomy | PASS | CAPTURE_ALLOWED/DENIED/SOURCE_NOT_CAPTURABLE/SOURCE_EXITED/SILENT/UNKNOWN; silence is NEVER classified as DRM; unit tests |
| B7 UID/usage filtering | PASS | match-list config builder (USAGE_MEDIA/USAGE_GAME; UID match on API 34+) — capture one app's media, never the system mix |
| B8 PCM pipeline | PASS | `PcmRing` bounded (drop-oldest, RAM bounded by construction) + linear `PcmResampler` 48k→16k (chunk-continuous, sine unit test); PCM memory only |
| B9 Silero VAD | PASS | Kotlin ORT port incl. the load-bearing 64-sample context prepend; JVM test: silence + pure tone stay unvoiced |
| B10 mobile ASR | PASS | `KaldiFbank` + `ZipformerAsrEngine` on ORT 1.22.0 — streaming protocol recovered from sherpa-onnx 1.13.8 sources: **transcript-EXACT** vs desktop reference (`runtime-data/asr/p10_ref.txt`), python prototype AND Kotlin JVM test both match. Apache-2.0, license verified 2026-09-21 pre-download, SHA256 manifested |
| B11 synthetic pipeline E2E | PASS | WAV PCM → InjectedPcmSource → VAD → fbank → zipformer → state machine → scheduler → translator → renderer, REAL models, JVM test. Synthetic ≠ device capture (explicit) |
| B12 subtitle UI | PASS | `SubtitleOverlayRenderer` (P9 accessibility overlay reuse; Chinese-only + bilingual, latest revision only) |
| B13 session isolation | PASS | epoch advance kills late ASR partials/finals/translations; JVM tests |
| B14 microphone mode | PASS | separate `MicrophoneSubtitleService` (microphone FGS type — API 36 rejects combined types, verified) + RECORD_AUDIO gate; playback denial NEVER auto-switches (emulator test) |
| B15 security tests | PASS | consent/permission gating (platform-enforced + service-refusal), notification+STOP, no-silent-mic-fallback, boundary cleanup; 4 emulator instrumented + JVM suite |
| B16 performance | EMULATOR/JVM | load 1290ms, first partial 155ms, RTF **0.172** (6.15s audio → 1.06s compute), queue depth 0 — JVM leg; device/thermal NOT claimed |
| B17 verdict | PASS | P10-ENGINEERING; P10-DEVICE / P10-REAL-CAPTURE / P10-THERMAL BLOCKED_EXTERNAL |

## Test counts
- Android JVM unit tests: **35/35** (subtitle core 19 + ASR/VAD E2E 3 + perf 1 + prior P9 12)
- Android emulator instrumented: **4/4** (`SubtitleServiceLifecycleTest`)
- APK: debug 292.8MB (now bundles ASR 70MB int8 + VAD 2.3MB, noCompress for mmap)

## Notable engineering findings
1. **API 36 FGS typing**: `startForeground` with the manifest type (even via the untyped overload) validates the mediaProjection prerequisites — consent MUST precede the service start; untyped calls inherit the manifest type.
2. **Combined FGS types rejected**: `mediaProjection|microphone` in one service made mic-mode starts demand projection prerequisites → split services per type.
3. **`revokeRuntimePermission` kills the app process** — test ordering matters; revokes removed (fresh installs reset state).
4. **Zipformer protocol** (the recovery that made B10 possible): 45-frame windows consumed with a **13-frame overlap** (shift 32), `processed_lens = 32k`, state feedback by name (`new_*` → strip prefix), decoder input = last-2-tokens seeded `[-1, 0]`, **one emission per frame** (no inner loop), unk(2) treated as blank. Slaney-mel filterbank with Hz-linear ramps, no norm; windows at `t*160-120` with `−i→−1` reflection.
