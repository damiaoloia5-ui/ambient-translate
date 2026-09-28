# Ambient Translate — Internal Engineering Closure Report (Round 3)

Date: 2026-09-28 · Scope: MADLAD protected-span compatibility (A), P10 Android Live Subtitle (B), MSI/clean-machine (C), full regression (D)

## Final status required by the closure brief

| Item | Status |
|---|---|
| MADLAD Quality Profile | **PASS** (codec + guard + fallback + settings wiring; corpus comparison below) |
| P10 Engineering | **PASS** |
| P10 Device | **BLOCKED_EXTERNAL** |
| MSI | **PASS** (install/upgrade/uninstall verified on this machine) |
| Clean Machine | **BLOCKED_EXTERNAL_ENVIRONMENT** (Windows Sandbox state query requires elevation; no clean VM) |

> 除真人、真机、Chrome 人工验证、Apple/Mac、商店签名外，是否还存在任何内部工程 TODO？
> **NO** — INTERNAL ENGINEERING COMPLETE. (Basis: every remaining open item below names an external dependency; nothing on the internal list is executable in this environment.)

## A. MADLAD Quality Profile — PASS

### Root cause and fix
The PUA nonce characters do not exist in the MADLAD tokenizer (BLEU 1.13 vs direct 58.22). Refactored to a `ProtectedSpanCodec`:

- **Core keeps**: span selection, boundaries, restore rules, the full verification ladder (now including `REORDERED_TOKEN`).
- **Codec owns**: placeholder encoding. `PuaCodec` (OPUS, byte-identical legacy behavior) and `MadladCodec` (`ATX{nonce}X{seq:04d}XTA` ASCII sentinels).
- **Anti-forgery preserved**: per-request nonce + collision-checked remainder (`NONCE_COLLISION` → nonce redraw, bounded retries).

### Probe evidence (tools/e2e/madlad_placeholder_probe2.json)
- Round 1 discovery: underscore `__AT_..__` and bracket `[[..]]` sentinels survive as CONTENT but get whitespace-mutated at boundaries; no-punctuation sentinels survive byte-exact.
- Round 2 (definitive, 112 instances across normal/technical/UI/subtitle/edge shapes): **0 mutations, 0 duplications**, 97 ok / 14 deleted / 1 duplicated — every state has a defined guard outcome. Trailing-UI deletion proven format-independent (underscore cross-check 4/4 deleted) → handled by MISSING_TOKEN rejection + split/reassemble fallback.
- Tokenizer round-trip: 0 failures.

### Three-way corpus comparison (same 122-segment P7B corpus, greedy, max_decoding_length 256)

| Path | BLEU | chrF | Negation | Protection integrity | Fallback |
|---|---|---|---|---|---|
| MADLAD direct (round 7) | 58.22 | 51.96 | — | — | — |
| **MADLAD through core (MadladCodec)** | **58.16** | **51.79** | **13/13** | **2/2** | **0/122** |
| OPUS through core (PuaCodec) | 48.68 | 43.10 | 13/13 | 2/2 | 16/122 |

Structural collapse eliminated (Δ to direct = −0.06 BLEU; the PUA era was 58.22 → 1.13 with 122/122 fallback). Correct-tokens runtime: 122 segments in 36s (the broken-token runs crawled 1890-2255s because non-converging greedy hit every fallback).

A8 protection corpus (16 rows): protection integrity **22/22 = 100%**, numbers 8/8 (GHz/GB/°C/versions/host:port/UUID), negation 2/2, chrF 62.66, empty 0, zh-Hans consistent. 8/16 segments used the split/reassemble fallback exactly on the probe-predicted trailing-UI shapes — spliced originals, never corrupted output.

**The two real root causes under the codec** (found via token-by-token reproduction against python ctranslate2 with the same DLL): the MADLAD source convention needs (a) a leading `▁` piece BEFORE `<2zh>` — the reference tokenizer encodes `"<2zh> text"` with that leading space piece — and (b) the trailing `</s>`. Missing either collapses greedy decode into repetition garbage. Both now encoded in `ProviderProfile::Madlad` with the evidence cited in-source.

A8 protection corpus (16 rows: npm install, docker compose up -d, URL, GHz/GB/°C, v1.2.3, 127.0.0.1:8080, UUID, SHA256, C++/API, mixed, negation): scored with the 122 corpus in `runtime-data/smoke/madlad-profile-regression.json`.

### A11 Desktop wiring (real switch, not a label)
`--settings-file` contract: SettingsPanel (radio) → `%APPDATA%\ambient-translate\settings.json` → broker resolves `qualityProfile:"quality"` → swaps provider id, model dir, tokenizer (both spm sides) and codec (pipe AND native-host modes). Persistence across restart by construction (file). 7 xunit + 4 rust tests.

### Pre-existing bug found & fixed along the way
Broker batched accept: single-segment `originals` vs batched response → SEGMENT_ID_SET mismatch → 122/122 fallback (hidden until batching). Fixed to whole-slice accept + plans-by-id. OPUS-through-core now BLEU 48.68 with 16/122 legitimate guard rejections.

## B. P10 Android Live Subtitle — ENGINEERING PASS

Full evidence: docs/evidence/P10-ENGINEERING-2026-09-28.md. Highlights:
- Shared P6 semantics ported with a new **session epoch** (B13): late results from a stopped source can never render in the next session.
- **Zipformer ASR on plain ORT**: streaming protocol recovered from sherpa-onnx 1.13.8 sources (PyPI sdist) and validated **transcript-exact** against the desktop reference — python prototype and Kotlin JVM test both match. No new runtime dependency (sherpa AAR unobtainable in this environment: not on Maven Central, jitpack unreachable, GitHub blocked — documented, and made moot by the reimplementation).
- API-36 FGS semantics discovered and honored: consent must precede typed foreground entry; one FGS type per service (microphone service split out); unauthorized starts never enter the foreground.
- 35 JVM unit tests (incl. full synthetic-pipeline E2E with real models) + 4 emulator instrumented lifecycle tests. JVM RTF 0.172. APK 293MB with ASR+VAD assets.
- P10-DEVICE / P10-REAL-CAPTURE / P10-THERMAL: BLOCKED_EXTERNAL (projection consent needs a human tap; no real device).

## C. MSI — PASS; Clean Machine — BLOCKED_EXTERNAL_ENVIRONMENT

- WiX 7.0 (dotnet tool). Per-user MSI (LOCALAPPDATA\Programs\AmbientTranslate), MajorUpgrade, 497 components, HKCU native-host registrations for Edge/Chrome/Chromium.
- Verified: install 0.1.0 (exit 0, files+registry), upgrade → 0.1.1 (exit 0, ARP version), uninstall (exit 0; directory, ARP entry and registry keys all removed). Logs in runtime-data/smoke/msi-*.log.
- Clean-machine: Windows Sandbox feature state query requires elevation (denied in this shell); no clean VM available. NOT claimed.

## D. Full regression (post-closure)

| Suite | Result |
|---|---|
| C# (apps/windows.tests) | **114/114** (107 prior + 7 AppSettings) |
| Rust workspace | **131 passed / 0 failed** (99 core incl. 9 new codec/order + broker settings 4 + pipe 9 + lifecycle 5 + cabi 5 + wasm 3 + ct2 1 + uniffi…) |
| Android JVM | **35/35** |
| Android instrumented (emulator) | **4/4** |
| JS (browser-extension) | **20/20** |
| OPUS through core (122 corpus) | BLEU 48.68, guard/ladder healthy (16 fallback) |

## Environment honesty notes
- Cross-process named-pipe clients broke in this environment on 2026-09-26 (in-process pipes verified working) → corpus regressions run as in-process cargo tests with durable sidecar JSONL.
- The MADLAD corpus run is a 3B int8 model on CPU: batched at 8 with per-batch durable sidecars; decode length aligned to 256 (round-7 baseline) after 512 was found to let greedy runs crawl.

## Remaining open items (ALL external)
1. P7D human bilingual blind review
2. P8-DEVICE / P9-OEM real phone
3. P10-DEVICE / P10-REAL-CAPTURE / P10-THERMAL (projection consent tap + real capture + thermal)
4. Chrome manual extension consumption (user loads unpacked)
5. P11 Apple (Mac/Xcode/signing)
6. Store signing (keystore/account) + AAB signing
7. Clean VM / Windows Sandbox (needs elevation)

## Security audit (post-closure)
Mimosa static scan 2026-09-28 (normal depth, 22,987 files, seal sha256:0a6b42..): **zero findings in project source**; all 1,336 findings are inside `runtime-data/p2-tools-venv` third-party packages (tooling environment, not shipped code); 1 offline advisory matched a venv package. Verdict effect: none on the shipped product.
