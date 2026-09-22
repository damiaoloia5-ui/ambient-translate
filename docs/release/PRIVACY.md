# Ambient Translate — Privacy Documentation

**Version 1.0 · 2026-09-22 · This document describes actual, verified software behavior.**

## Summary

Ambient Translate is a **local-first** translation system. In its default configuration, all translation, OCR, speech recognition, and text processing happen on your device. No content is transmitted to any server.

---

## 1. Default Local Mode (what ships)

### What happens on your device

| Data type | Where processed | Persisted to disk? | Transmitted? |
|---|---|---|---|
| Web page text (browser) | Local Rust core + local NMT model | No | No |
| Screen text (Windows) | Local OCR + local NMT | No | No |
| Audio (subtitle) | Local ASR + local NMT | No | No |
| Translation memory | RAM only (session-lifetime) | No | No |
| History | Not implemented (by design) | No | No |
| OCR screenshots | RAM only, per-frame | No | No |
| Audio PCM | RAM ring buffer | No | No |

**Verified evidence**: the Android offline E2E ran with network disabled (`svc wifi disable; svc data disable`, ping unreachable) and translated 14/14 segments with cloudCalls=0, PC dependency=0, API dependency=0 (docs/evidence/p8/p8-engineering-full-2026-09-21.json).

### What is NEVER collected

- No telemetry, no analytics, no crash reporting
- No usage statistics
- No page content logging
- No audio recording or persistence
- No screenshot storage
- No user identifiers sent anywhere

### Local files written

| Location | Content | Lifetime |
|---|---|---|
| `%LOCALAPPDATA%/ambient/` (Windows) | Configuration, model manifest cache | Until uninstalled |
| `/data/data/dev.ambient.translate/` (Android) | App preferences (policy state) | Until uninstalled |
| Named pipe / IPC buffers | Ephemeral, RAM only | Per-request |

---

## 2. Optional Cloud/BYOK Mode (not yet implemented)

A future optional mode may allow users to configure a cloud translation provider with their own API key (BYOK — Bring Your Own Key). This mode is **not present in the current build**. When it ships:

- It will be **OFF by default**; you must explicitly enable it
- Your API key will be stored locally, encrypted at rest
- Text you translate will be sent to the configured provider
- The UI will clearly indicate when cloud mode is active
- Password fields, secure-marked content, and work-profile content will still never be sent (filtered before any egress)

**This is a design commitment, not a claim about the current software.**

---

## 3. Sensitive Content Boundaries (verified by tests)

The following content is **never translated, never logged, never stored, never transmitted** — regardless of mode:

### Windows (11 security tests, docs/evidence/p5)
- Password fields (UIA `IsPassword` — filtered before any pipeline stage)
- Secure-marked windows
- Editable sensitive fields
- Minimized windows
- Locked-screen content
- Capture-denied windows
- Overlay self-capture (prevents feedback loops)

### Android (8/8 policy tests + 6/6 service tests)
- Password input fields (`AccessibilityNodeInfo.isPassword`)
- Secure-marked packages
- Work-profile content (service STOPS, not just skips)
- User-excluded packages
- FLAG_SECURE-adjacent content (planned for P9 device testing)

### Browser
- No sensitive-field bypass exists in any code path

---

## 4. Permissions

### Windows
- No special permissions required. The app reads UIA text (the same accessibility API used by screen readers), captures screen pixels when the user explicitly activates screen translation, and captures audio when the user explicitly activates live subtitles.

### Browser extensions (Chrome/Edge/Firefox)
- `storage` — for extension settings
- `activeTab` — to interact with the current tab
- `nativeMessaging` — to communicate with the local broker process
- Host permissions (`<all_urls>`) — to translate pages; content is processed locally

### Android Reader
- `INTERNET` — to load web pages in the Reader WebView (the page content itself; translation is local)

### Android Global Translation (P9, user opt-in only)
- `AccessibilityService` — **must be enabled by the user in system settings**; never auto-enabled; visible notification + stop control
- MediaProjection — only for OCR fallback on structured-text-unavailable regions; requires explicit user grant

---

## 5. Data Deletion

### Windows
- Uninstall removes `%LOCALAPPDATA%/ambient/` (all configuration, model manifests)
- Models are stored in the installation directory and removed by uninstall

### Android
- Clear app data in system settings removes all preferences
- Uninstall removes everything

### Browser extension
- Remove extension; `chrome.storage` / `browser.storage` data is removed

---

## 6. Model Licenses

All bundled models are used under their licenses (see `docs/release/SBOM.json` and `docs/release/THIRD_PARTY_NOTICES.md` for the complete list with versions and hashes):

| Model | License |
|---|---|
| opus-mt-en-zh (translation) | Apache-2.0 |
| PP-OCRv4 mobile (OCR) | Apache-2.0 (weights) |
| Silero VAD | MIT |
| ONNX Runtime | MIT |
| CTranslate2 | MIT |

No model "phones home." No model receives updates without explicit user action.

---

## 7. Contact

This is a local project. No data reaches any server controlled by the developers. For questions about this document, refer to the source code and test evidence in the repository.

---

*This document accurately reflects the software as of 2026-09-22. Behavioral claims are backed by test evidence cited inline. If behavior changes, this document must be updated in the same commit.*
