# 11 — iOS / iPadOS / Safari

Swift + SwiftUI + WKWebView Reader；共享Rust Core的Swift同步绑定；Safari共享TS DOM逻辑/WASM语义。产品基础min iOS17（工程维护选择，不是Safari扩展API最低版本）；Safari extension官方从iOS/iPadOS15已支持。[Safari15 release notes](https://developer.apple.com/documentation/safari-release-notes/safari-15-release-notes?language=objc)

## 路径与约束

| 路径 | 目标 | 进入条件 | 不能推出的能力 |
|---|---|---|---|
| Legacy Compatible Path | Safari DOM / 分享到Reader / WKWebView | 基础OS、extension授权；bounded本地推理或Reader接力 | containing app可任意常驻 |
| Modern Path（实验） | 用户主动选择的屏幕内容采集 | 对实际SDK逐symbol查availability；runtime probe；许可与系统picker；device test | capture API存在就能任意App悬浮翻译 |
| ReplayKit Path（受限） | 用户发起的应用录屏/广播扩展能力验证 | entitlement、系统UI、明确采集状态、扩展生命周期预算 | 无需授权全系统常驻/任意音频必可读 |
| Unsupported | 任意App通用全局overlay、DRM绕过、安全字段读取 | 永不启用 | 不拿PiP/后台audio伪装权限 |

本次官方搜索正文中的[ScreenCaptureKit iOS示例](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-on-ios?changes=l_7_5&language=objc)明确要求iOS27+，使用system content-sharing picker，并提到screen-capture/audio后台模式。**这是示例的要求，不是已验证整个框架每个符号的最低版本或正式发布状态。** SCStream网页为JS shell、Markdown抓取失败，本机无Apple SDK，精确availability/可分发性仍是Phase11的显式spike任务。不得写成“ScreenCaptureKit仅macOS”或“iOS27捕获已生产可用”。基础App不因该实验提高最低OS。

## Safari offline gate

Safari 只共享 message schema、DOM adapter concepts、TranslationSegment、Core WASM logic 与 provider contract；独立实现 Safari Extension Adapter、Containing App / Native Handler Bridge、lifecycle、entitlement、App Group / Keychain boundary。不得直接复用 Chrome Native Messaging 的 host 注册、transport 或进程常驻假设；实际 API 名称及 availability 在 P11 使用当前 Apple SDK 编译、权限和真机验证后确定。 单次请求必须有长度、deadline、取消与宿主终止处理；App Group 只共享有期限的任务/已许可模型文件，Keychain secret 不暴露给页面或共享任务。共享WASM执行语义，推理候选是有限任务native extension小模型或browser worker小模型。Phase11先测真实Safari内存/后台终止与native handler时间预算，再决定内联本地推理能否达标。模型内存、App Group共享只读文件访问、并发占用和WASM CSP都需实机。

如果无法在extension预算内离线内联翻译：保留共享scanner/protected tokens与“在Reader打开”入口，Safari内联能力标Partially Supported，并作为独立未达Gate项；这可构成受限版本，但不能称完整Safari翻译验收完成。不能自动切云来掩盖本地失败。用户已有独立云授权时可提供可选cloud profile，Key只在native Keychain，页面不可读。

## Reader / 分享

仅用户分享/输入的HTTP(S) URL；WKWebView受控bridge用WKContentWorld隔离与origin校验，导航撤销session；不跨App读取Cookie/屏幕。Share extension只解析URL/短文本并写有期限的App Group任务，主App消费后删除；原始屏幕/音频不写共享容器。引用Core同一contract/golden。

## 验收与发布

Xcode/Apple SDK、Mac执行节点、iPhone/iPad真机是Phase11外部资源，不能在Windows伪造xcodebuild通过。Simulator完成基础布局/协议；真机检查Safari站点授权、扩展重启、低内存杀死、off/on恢复、原文保护、Reader断网（已缓存合成网页）与小模型离线。现代capture仅以官方可用SDK+真机系统picker+锁屏停止记录作Supported依据。App Store/开发者签名需用户账户及授权；未获得时保存unsigned artifacts/日志，并将签名/分发Gate标BLOCKED_EXTERNAL，不掩盖。

Planning 1.1：P11进入只要求P2共享Core与P3-DOM可复用契约/renderer子Gate，不依赖Android P10或Firefox。缺Mac/Xcode/iPhone/签名只阻塞对应Apple子Gate和P12-iOSSafari；其他平台独立继续发布准备。
