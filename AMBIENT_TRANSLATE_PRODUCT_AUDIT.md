# Ambient Translate Product Audit

审计日期：2026-09-28 · 审计人：ZCode（只读审计，零生产代码修改） · HEAD：`35fbd67`（master，无 tag，从未 push）

## 1. Executive Summary

**ENGINEERING COMPLETE — PRODUCT NOT READY。**

引擎层（共享 Rust 核心、翻译、保护、ASR、VAD、字幕语义、Android 服务/安全门控、MSI 打包机制）已达到工程完备且有新鲜的端到端证据；但**两个决定性的产品断点**使普通用户今天无法完成"下载→安装→几分钟内看到实时中文字幕"：

1. **Windows GUI 是空壳**：主界面的"翻译 开/关""字幕 开/关"按钮只翻转布尔值，不连接任何引擎；实时字幕/屏幕翻译/历史/术语表页面全部是静态说明文字。真实的字幕引擎（AudioPipeline/WasapiLoopback/OverlayWindow）只被测试 harness 驱动，无 GUI 接线。
2. **无签名的分发链 + 浏览器扩展需要开发者模式与注册脚本**：普通用户路径上存在 SmartScreen 拦截（未签名）、扩展开发者模式加载、以及必须跑 Python 注册脚本才能接通扩展与 broker。

## 2. Repository Overview

- **Workspace（Cargo，7 crates）**：`core/translation-core`（纯逻辑核心：契约/分段/保护/决策/会话）、`core/bindings/{wasm,cabi,uniffi}`、`engines/translation/{spm,ct2-bindings}`、`runtime/broker`（Windows 命名管道/stdio 服务）。
- **apps/windows**：WPF .NET10 shell + UIA/OCR/字幕引擎类库 + tests（114 个）。
- **apps/android**：Kotlin/Compose 单 module（Reader/全局服务/实时字幕），JVM 36 + instrumented 5 测试。
- **extensions/browser-extension**：MV3（Chromium + Firefox overlay manifest），TypeScript，vitest 20。
- **packages/**：DOM adapter/renderer（Node 侧，测试用）。
- **models/manifests**：模型准入清单（许可证先行，SHA256）。
- **docs/**：evidence（gate 台账+报告）、release（PRIVACY/SBOM/THIRD_PARTY_NOTICES）、adr。
- **tools/**：e2e（python harness，工程验证主载体）、msi（WiX7 打包）。
- 架构流（字幕）：Audio → VAD(Silero) → ASR(zipformer onnx) → SubtitleStateMachine(PARTIAL/FINAL/FAST/REFINED/epoch) → Translation(opus int8 / madlad quality) → Guard/restore → Overlay 渲染。桌面 ASR 基线为 faster-whisper（Python harness 内），Windows GUI 侧无 ASR 接线。

## 3. Current Platform Support

| 平台 | 状态 | 依据 |
|---|---|---|
| Windows（引擎/类库） | ENGINEERING ONLY | 全部能力在类库+harness 验证；GUI 未接线 |
| Windows（浏览器扩展链） | PARTIAL | broker native-host stdio 实测翻译正确；扩展需开发者模式+注册脚本 |
| Android Reader | PARTIAL | 模拟器 E2E 全链 PASS（含端上 NMT）；**真机 arm64 NOT VERIFIED** |
| Android 实时字幕 | ENGINEERING ONLY | 生命周期/安全门控/合成链 PASS；真实采集需真人授权+真机 |
| Android 全局服务 | ENGINEERING ONLY | 模拟器验证；OEM 真机 BLOCKED_EXTERNAL |
| Chrome/Edge 扩展 | PARTIAL | 代码完备可构建；商店发布素材缺失、未签名 |
| Firefox 扩展 | PARTIAL | MV3 overlay manifest 存在（P7C 真 Gecko PASS，旧代码口径） |
| macOS | NOT IMPLEMENTED | 无任何代码 |
| Linux | NOT IMPLEMENTED | 无任何代码 |
| iOS | NOT IMPLEMENTED | 仅 UniFFI 绑定存在，无 app |
| HarmonyOS | NOT IMPLEMENTED | 无代码（可迁移性评估见 §15） |

## 4. Feature Matrix

| 功能 | 引擎 | GUI/产品入口 | 状态 |
|---|---|---|---|
| 网页翻译（扩展） | ✓ broker+codec | 需开发者模式加载+注册脚本 | PARTIAL |
| Windows 实时字幕 | ✓ 类库完整 | **无**（按钮空壳） | ENGINEERING ONLY |
| Windows 屏幕翻译/UIA/OCR | ✓ 类库完整 | **无**（页面占位） | ENGINEERING ONLY |
| Android Reader | ✓ | ✓ | PARTIAL（真机未验） |
| Android 实时字幕 | ✓（服务/管线完整） | ✓（入口+授权流） | ENGINEERING ONLY（真机/真采集外） |
| Android 全局翻译 | ✓ | 系统设置+应用内 | ENGINEERING ONLY |
| 历史记录 | ✗ | 占位文字 | NOT IMPLEMENTED |
| 术语表 | ✗ | 占位文字 | NOT IMPLEMENTED |
| 云翻译/云 ASR | ✗（无任何云路径） | — | NOT IMPLEMENTED（亦无 BYOK） |
| 模型下载/更新 | ✗（全部预打包） | — | NOT IMPLEMENTED |
| 设置（质量档位） | ✓ | Windows 设置面板（新） | PARTIAL |

## 5. Current Build Artifacts

| 产物 | 路径 | 时间戳 | 与源码一致性 |
|---|---|---|---|
| MSI 0.1.3（最新） | `tools/msi/AmbientTranslate-0.1.3.msi`（163MB） | 09-28 15:15 | **broker/模型=最新；WPF exe=09-22 旧构建**（staging 目录多数文件 09-22） |
| MSI 0.1.0–0.1.2 | 同目录 | 09-28 早 | 历史版本（安装/升级/卸载均验证 exit 0） |
| Windows 免安装目录 | `runtime-data/release/windows/` | 混合 09-22/09-28 | 同上；WPF 部分过期 |
| Android debug APK | `apps/android/app/build/outputs/apk/debug/app-debug.apk`（293MB，4 ABI，全模型内置） | 09-28 15:56 | **最新**（含 assets 回退+base64 修复） |
| Android AAB | `apps/android/app/build/outputs/bundle/release/app-release.aab`（175MB，未签名） | 09-28 15:05 | **过期**：不含 15:05 后的 NMT assets 回退与 base64 修复 |
| 扩展 zip×2 | `runtime-data/release/browser-extension-{chromium,firefox}.zip` | 09-22 | dist 与 src 无实质差异（扩展代码 09-21 后未改） |
| 签名 | — | — | **全部 NotSigned**（Get-AuthenticodeSignature 验证） |

## 6. First Run User Journey（官网下载推演）

推演：用户在 digitalscopelab.com 下载 → 播放英文视频 → 看到中文字幕。

1. 下载 MSI → 2. 双击 → **SmartScreen"未知发布者"强拦**（未签名，P0）→ 3. 安装（本身顺畅，exit 0）→ 4. 启动 AmbientTranslate.Windows.exe → 5. 主界面显示模型就绪点+空壳开关与说明文字 → 6. 点"字幕 开/关" → **什么都不发生**（P0：断点，无法继续）。
- 替代路径（浏览器扩展）：需打开 `edge://extensions`→开发者模式→加载解压缩→复制 ID→**运行 Python 注册脚本**→重启浏览器。第 5 步（终端+脚本）普通用户不可行（P0）。
- Android：安装 293MB APK（需允许未知来源）→ Reader 可用（模拟器实证全链）；实时字幕入口→系统授权（需真人点击，真机表现 NOT VERIFIED）。

**First Run Friction List**：SmartScreen 拦截；GUI 空壳（致命）；扩展需开发者模式；扩展接通需 Python 脚本；WPF 桌面路径需手动先启动 broker（app 不拉起进程，仅管道客户端）；错误提示为开发者文案（"Broker: 不可达(ex…"）；无首次向导/语言选择/权限解释；中文界面中混杂英文（Android 首页全英文）；Android 无应用图标（系统默认 ic_menu_view）。

## 7. Productization Gaps

- **P0-1** Windows GUI 与引擎未接线（字幕/屏幕翻译按钮空壳，主功能页面占位）。
- **P0-2** 全部产物未签名（SmartScreen/商店硬阻塞）。
- **P0-3** 浏览器扩展接通需开发者模式+注册脚本（无商店上架路径）。
- **P0-4** MSI 内 WPF exe 为 09-22 旧构建（staging 未随源码刷新；用户拿到的 GUI 不含 9-28 修复）。
- **P1-1** Android AAB 过期且未签名；versionCode=1；无 Play/AppGallery 素材（截图/说明/隐私链接）。
- **P1-2** 无模型下载/更新机制（当前全打包 293MB/163MB 体积即为代价；换模型=发新版）。
- **P1-3** 无崩溃处理/遥测（WPF 无全局异常钩子；broker 仅 stderr+TEMP 日志）。
- **P1-4** 无自动更新（MSI MajorUpgrade 仅支持手动覆盖安装）。
- **P2-1** i18n 缺失（硬编码中/英混杂，无资源框架）。
- **P2-2** 无历史/术语表实现（UI 承诺了功能）。
- **P2-3** WPF 模型检测仍用 repo 路径（安装布局下状态点误报"模型未检测"）。
- **P3** 品牌图标（Android 用系统图标；exe 无 ApplicationIcon）；EULA 缺失；开机启动/托盘（有 NotifyIcon 依赖但未接）。

## 8. UI / UX Problems

- 主页/网页/屏幕/字幕/历史/术语表 6 页为静态占位文本（开发者口吻，含"P5 提供/P6 提供"字样）——**工程术语直接暴露给用户**。
- 字幕/翻译开关无状态反馈、无加载态、无错误页、无取消。
- 设置面板质量档位切换后提示"重启翻译服务 (broker) 后生效"——**要求用户理解 broker 概念**。
- 诊断面板输出原始 JSON 字段名（workerState/ok）。
- Android 首页英文（"Reader/Open Reader/Paste a URL…"），字幕入口中文——语言混乱。
- 无空状态插图/向导/权限解释页。

## 9. Reliability Problems

- 无崩溃恢复：GUI 无异常钩子；broker 崩溃后 GUI 只显示"不可达"。
- broker 单实例管道占用语义存在（重复启动报错），但 GUI 不自动拉起/重启 broker。
- 长稳证据：30 分钟 soak（C# 114/114 内含，09-28 实测）RAM/句柄无增长；P13 2h soak 为旧 harness 口径。
- 断电/升级场景：MSI 卸载会删除 HKCU 注册（含用户 dev 覆盖）——升级路径验证过（0.1.0→0.1.1→0.1.3）。
- Android FGS 生命周期/撤销路径有测试覆盖（4/4，09-28）。

## 10. Performance（09-28 实测口径）

| 指标 | 值 | 命令/来源 |
|---|---|---|
| Android ASR RTF（JVM，zipformer int8） | **0.172**（6.15s 音频/1.06s 计算） | `gradle :app:testDebugUnitTest --tests AsrPerfBenchmark` |
| ASR 首句 partial | 155ms（JVM） | 同上 |
| ASR 模型加载 | 1290ms（JVM）/ 1997ms（模拟器 x86_64） | 同上 / logcat NMT ready |
| OPUS 翻译（122 句批量） | BLEU 48.68，2.0s 总量 | `cargo test --test opus_profile_regression -- --ignored` |
| MADLAD through-core | BLEU 58.16，36s/122 句 | `cargo test --test madlad_profile_regression -- --ignored` |
| 字幕 E2E 延迟 | **0.371s 为 P6 历史 harness 口径，当前 GUI 未接线，无法复测** | NOT VERIFIED（产品口径） |
| Windows 真机 CPU/RAM/GPU、arm64 真机、全屏游戏 | — | **BLOCKED_EXTERNAL_DEVICE** |

## 11. Privacy & Security

- **零网络**（本地优先）：全仓生产代码无 http 客户端；Android networkSecurityConfig 仅放行模拟器 10.0.2.2 明文；音频/文本不出机器（PRIVACY.md 与实现一致）。
- **无遥测/分析/崩溃上报**（也无 opt-in 机制）。
- 凭据扫描：生产代码 0 命中（Bearer/JWT 命中均为敏感检测器自身的测试样本；OcrProviders 的 localhost 为 OCR 测试 URL 样本）。无打包 API key 风险（无云路径）。
- Mimosa 静态扫描（09-28，22,987 文件）：项目源码 0 finding；1,336 条全部位于工具 venv 第三方包。
- Rust 生产路径 82 处 unwrap/expect（多为初始化/不可达路径，未见请求路径 panic 风险；建议 P2 复核）。
- 敏感过滤（密码/secure 内容不翻译）在三个平台均有实现+测试。

## 12. Packaging & Release

- Windows：WiX7 per-user MSI 可装/升/卸（实测三轮 exit 0）；缺代码签名、EULA、自动更新、版本资源（exe 无产品版本信息）；staging 刷新流程缺失（P0-4）。
- Android：可产出未签名 AAB（当前一份过期）；versionCode=1；无图标；Play/AppGallery 合规素材全缺。
- 浏览器：MV3 manifest 合规；**无 icons 字段**（商店必需）；无隐私说明页链接；商店 zip 未按目录结构组织。

## 13. Website Integration Requirements（缺失素材清单）

缺失：产品名/定位文案、logo（SVG+PNG 全套）、应用图标（Win/Android/扩展）、截图（≥5 张关键界面——**需先有真 GUI**）、hero 图、≤30s 演示视频、changelog/release notes、下载制品托管（MSI/APK/扩展 zip + SHA256）、文档站（快速开始/FAQ）、EULA、产品页隐私摘要（PRIVACY.md 已有可改写）。
已有可复用：PRIVACY.md、THIRD_PARTY_NOTICES.md、SBOM.json、LICENSE_MATRIX.md、工程 evidence 报告。

## 14. Commercialization Readiness

当前无 feature flag/entitlement/license/account/cloud API（本地优先，无账户概念）。
- FREE/PRO 本地分层：**低难度**——设置文件+启动 gating 即可（现有 qualityProfile 机制可扩展）。
- Cloud Plus：**高难度**——需新建云后端、账户、密钥托管、隐私重审（当前"零网络"是核心卖点，加云需架构性改造）。

## 15. HarmonyOS Portability

**可直接复用（纯计算，无平台 IO）**：translation-core（含 ProtectedSpanCodec/guard）、zipformer ASR 协议实现（KaldiFbank/引擎语义）、VAD 语义、字幕状态机语义、模型清单体系。Rust 侧需 ohos-rs 工具链 + 绑定层（UniFFI 无 HarmonyOS 目标；napi-rs/ohos 绑定为可行路径）。
**必须重写**：全部 UI（ArkTS）、音频捕获（AVScreenCapturer/AudioCapturer）、overlay 窗口、前台服务/权限流（HarmonyOS 权限模型不同）、accessibility 对应物、通知/常驻卡片。
**评估**：核心 60–70% 逻辑可携，平台层 100% 重写；风险集中在 ohos-rs 成熟度与模型 ABI（ORT HarmonyOS 支持需验证——NOT VERIFIED）。

## 16. Test Results（本轮真实执行）

| 命令 | 结果 | 时长 | 日期 |
|---|---|---|---|
| `cargo test --workspace` | 131 passed / 0 failed | ~2min | 09-28 |
| `dotnet test`（apps/windows.tests，broker 在场） | 114 passed / 0 failed（**含 30min soak**） | 30m41s | 09-28 |
| `npx vitest run`（browser-extension） | 20 passed | 14s | 09-28 |
| `gradle :app:testDebugUnitTest` | 36 passed / 0 failed | ~1min | 09-28 |
| `gradle :app:connectedDebugAndroidTest`（MgP0 x86_64 AVD） | 5 passed / 0 failed（含 Reader 产品 E2E：英文页→端上 NMT→中文上屏） | 37s | 09-28 |
| 安装版 broker stdio 冒烟（MSI 0.1.3 安装目录） | hello→capabilities→翻译"运行npm install添加依赖关系。" | <10s | 09-28 |
| MSI install/upgrade/uninstall（0.1.0→0.1.1→0.1.3） | 三轮 exit 0，文件/注册表/ARP 验证 | 各<1min | 09-28 |
| 本轮审计中修复并复验 | release broker 二进制污染（重建）；tracking 测试 skip 语义 | — | 09-28 |

## 17. External Blockers

arm64 真机（从未验证）；Windows 代码签名证书；Android keystore/商店账号；浏览器商店账号与审核；Mac/Xcode；干净 VM/沙箱（需提权）；真人盲评（P7D）；真人 MediaProjection 授权点击（模拟器无法代点）。

## 18. Recommended Productization Roadmap

- **P0 — Windows GUI 接线**：把现有引擎类库接到真实 UI（字幕开/关启动 AudioPipeline+overlay；屏幕翻译页接 ScreenTranslationEngine；删占位文本）。这是唯一能把"工程完成"变成"产品"的步骤。
- **P1 — Windows 发布基线**：staging 刷新脚本（源码→产物一致性）+ 代码签名 + EULA + 版本资源 + 重打 MSI。
- **P2 — 扩展上架路径**：商店账号、icons、隐私页、打包结构；去掉"注册脚本"依赖（首次运行向导代注册 HKCU）。
- **P3 — Android 发布基线**：重建签名 AAB、图标、真机验证矩阵（arm64 全功能）。
- **P4 — 首启体验**：向导（语言选择/权限解释/演示音频）、错误文案人话化、i18n 框架。
- **P5 — 可靠性**：崩溃处理/日志轮转/broker 自动拉起与守护。
- **P6 — 模型管理**：按需下载+校验+更新（摆脱 293MB 安装包）。
- **P7 — 网站接入**：素材制作+制品托管+下载页。
- **P8 — Private Beta**（邀请制，绕过部分签名/商店阻塞验证反馈回路）。
- **P9 — Public Beta / 正式发布**。

## 19. Go / No-Go

| 渠道 | 判定 | 缺口 |
|---|---|---|
| Windows Public Beta | **NO-GO** | GUI 空壳（P0-1）、未签名（P0-2）、MSI 内 WPF 过期（P0-4） |
| Android Public Beta | **CONDITIONAL GO** | Reader 链路有实证；需签名 AAB 重建+图标+真机验证+商店素材；实时字幕标注 Beta |
| Browser Extension Beta | **CONDITIONAL GO** | 功能完备（broker stdio 实测）；需 icons/隐私页/商店账号，且"注册脚本"必须由首启向导替代后才算普通用户可用 |
