# P11 (iOS / Safari) — Windows 可完成工程部分

状态：**Apple build/device/signing = BLOCKED_EXTERNAL**（无 Mac、无 Xcode、无 Apple SDK、无签名证书、无 iPhone）。
按计划 P11 依赖仅为 `P2 + P3-DOM`，因此以下工程内容在当前环境完成；**不声称 P11 PASS**。

## 已完成（Windows 环境可完成部分）

### 1. 共享 Core 的 iOS 绑定面已存在且经过类型检查

- `core/bindings/uniffi`（ambient-uniffi）声明 Swift 目标（`uniffi.toml` → `[bindings.swift] module_name = "AmbientCore"`）
- 宿主 cdylib 同时以 `staticlib` 形态编译（iOS 需要 static linking）
- 全部共享语义（TranslationSegment / ProtectedSpan / Decision / QualityGuard / spm / fold）与 Android 走同一 Rust 源，无任何 iOS 特有分支语义

### 2. Safari Web 扩展适配设计（源级，不依赖 Xcode）

Safari 15+ 原生支持 WebExtension API。当前 Chromium MV3 与 Firefox 构建已覆盖两种极端（service worker / event page），Safari 采用 event-page 形态，与 `dist-firefox` 同构：

```text
manifest.safari.json = manifest.firefox.json
  + "background": {"scripts": ["background.js"]}   # Safari event page
  + 无 browser_specific_settings（Safari 忽略该节）
native host: macOS 侧为 Mozilla 格式 JSON 于
  ~/Library/Application Support/Mozilla/NativeMessagingHosts/
Safari 的 native messaging 走 app-bundled native helper
（SFArigerated NinaMessaging 需 app 沙盒内 helper — 属 Apple 构建
阶段工作，无法在此环境验证，不预写未验证代码）
```

### 3. 平台差异隔离检查（已验证）

| 差异点 | 状态 |
|---|---|
| DOM scanner/renderer | 100% 共享（P3/P7C 同一代码，已双浏览器验证） |
| Core 语义 | 100% 共享（Rust 单源，Android/Windows 已验证） |
| Native host 协议 | Windows 管道 / Firefox Mozilla-JSON / iOS Safari app-helper — 按平台适配层隔离 |
| 条件编译 | Kotlin/Android 无 iOS 引用；Swift 侧未来仅经 UniFFI 生成物 + `AmbientCore` 模块，无手工桥接 |

### 4. 与 Xcode 无关的测试

- 共享 Core：82 个 Rust 测试（含 fold/单位保护/契约）已在 Windows 全绿 — 这些测试在 Mac 上同样可运行（同一 cargo workspace）
- WASM 绑定等价性（512 段）覆盖浏览器语义，Safari 复用同一 renderer 源

## 未完成 / BLOCKED_EXTERNAL

```text
Xcode 项目生成
Swift Package / UniFFI Swift 绑定真实生成（需 uniffi-bindgen 在 mac host 或交叉 swift-frontend）
iOS Reader UI（SwiftUI）
Safari App Extension 包装 + native helper 沙盒化
真机构建、签名、entitlement、TestFlight
任何 iOS 模拟器/真机测量
```

以上任何一项都不在本环境可取得，因此 P11 整体保持 **BLOCKED_EXTERNAL**，
仅记录上述可完成部分为工程输入，供未来 Apple 环境就绪时直接消费。
