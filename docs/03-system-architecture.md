# 03 — 系统架构

决策：Rust 共享语义 Core + 平台原生采集/显示 + 可替换推理 Provider。参见 [ADR-002](adr/ADR-002-shared-core.md)、[契约](05-translation-segment-contract.md)。这是新项目架构，不继承旧 WinForms 主控制器。

```mermaid
flowchart TD
  DOM[DOM adapter] --> SEG[TranslationSegment]
  UIA[Windows UIA / Android Accessibility] --> SEG
  OCR[Capture / dirty regions / OcrProvider] --> SEG
  ASR[Audio / VAD / AsrProvider] --> SEG
  SEG --> SENSITIVE[Sensitive content filter]
  SENSITIVE --> DEC[Normalize / classify / protect / decision]
  DEC --> CTX[Context + glossary snapshot]
  CTX --> TM[Translation Memory lookup]
  TM -->|miss| PROVIDER[TranslationProvider]
  PROVIDER --> GUARD[Restore entities / quality guard]
  TM -->|hit revalidated| RENDER[Revision checked RenderPlan]
  GUARD --> RENDER
  GUARD -->|accepted FINAL only| SAVE[Memory insertion]
```

## 唯一职责与所有权

Core 拥有决策规则、offset 转换、context budget、glossary 优先级、cache key、QualityGuard、会话与 revision 合法性状态机。平台只提供 observations、CapabilitySnapshot、时钟/存储/transport 接口和 RenderPlan 执行；禁止在 Kotlin/Swift/C#/TS 另写一套英文字母判定。Provider 不决定隐私、采集、渲染和入库。

Core 库不持有 UI、HTTP、OS API、数据库连接或 GPU handle；调用者传 immutable snapshots，通过 `analyze → prepare → accept` 产生决策/请求/渲染计划。异步工作由宿主协调，pending 状态机及合法转移仍由共享 Core 验证。平台存储适配器可不同，但 key、生命周期和恢复规则相同。

浏览器 `Rust → WASM` 负责语义；Windows C ABI（显式 UTF-8 buffer/free）绑定；Android Kotlin、iOS Swift 用 UniFFI 同步 facade。长推理不穿 FFI callback：平台 task/coroutine 执行 provider，再将 response 送 Core。Swift async binding 风险通过同步边界隔离。Phase 1 必须验证 native/WASM 相同语料一致，后续移动 Gate 验证同一结果。

## 进程模型与离线闭环

Windows：WPF .NET 10 shell → 用户级 named pipe → Rust broker/AI supervisor → 继承 stdin/stdout framing → C++ inference worker。Core 在 broker 中拥有主会话；shell 的本地 Core 实例仅作输入预检，不能重复调度。最先做 CPU CTranslate2 Marian NMT 小 worker，Phase 2 已可供 CLI 调用；Phase 3 加 Rust native messaging host，故浏览器 Gate 不依赖 Phase 4 的 WPF。

Chrome/Edge（Firefox另验适配）：content script/DOM worker → MV3 background → native messaging host → 已存在的本地 broker/worker。WASM 本地预检、保护和版本判断；native broker 重做敏感/协议验证；选定唯一请求 owner，禁止两个 Core 重复调用 provider。Chrome/Edge 首发默认本地 companion；standalone WASM NMT 是 Phase 7 实验，不是 Phase 3 的隐含依赖。没有 companion 时显示安装提示/原文；不会自动联网。

边界消息明确区分：browser→本地broker传 `SegmentEnvelope`（TranslationSegment及必要的原始run映射），broker不能信任页面侧的SAFE标签，重新检查rawText/context。broker→模型worker才传 `TranslationRequest`（preparedRuns、最小context，无恢复表）。WASM只是预检/页面restore ledger，broker是provider调用与全局资源调度owner；render计划回页面后再次校验live node。没有浏览器live handles进入broker。

Android/iOS：相同 Rust Core + 自有进程内 provider native library（ORT Mobile/小模型），在专用 dispatcher/actor 外执行；遵循移动进程生命周期，不假定能常驻桌面 daemon。iOS Safari extension 不假设 containing app 永远运行；先评估 bounded native request，小模型超出 extension 预算则 Safari 只提供导入 Reader 的明确降级，不能谎称 Safari 内联离线 Gate 通过。

## IPC 决策

| 方案 | 决策/理由 |
|---|---|
| Chrome/Edge Native Messaging；Firefox独立核验 | 桌面浏览器桥接，按 extension ID allowlist，长度帧、JSON；无页面直接调用 |
| Safari bridge | 独立 Safari Extension Adapter + Containing App / Native Handler Bridge；P11核验SDK/lifecycle/entitlement/App Group/Keychain，不沿用Chrome host安装协议 |
| Named pipe | Windows shell/broker，仅当前用户 SID，随机会话身份校验、拒绝远程客户端 |
| stdin/stdout RPC | 私有 AI child worker 初版；父子继承句柄、4 字节小端长度 + JSON，stdout 只能协议，stderr 脱敏 |
| Local HTTP / gRPC | 初版不开放端口；调试若需启用必须显式 opt-in、loopback、token、Origin allowlist，不能默认部署 |
| Shared memory | Phase 5/6 测得 copy 成瓶颈后才加；OS ACL、序号、长度、frame ownership、回收测试 |
| Python worker | benchmark/转换环境可用；不成为默认运行时或用户手动安装前置条件 |

协议消息 `hello/capabilities/request/cancel/result/error/health`，每条带 schema major、requestId、sessionId、documentEpoch、revision、deadline。未知 major 拒绝，minor 仅允许可忽略扩展字段。单条文本 IPC 上限 256 KiB；浏览器不经 native messaging 传音频/截图。初版音频用带 sequence 的 binary frame pipe（独立 media channel），控制 JSON 独立通道；小 ROI 可二进制复制，禁止无界 base64。

## 并发、错误和资源

每来源有界队列 128 个 text segment；P0 视口优先、字幕 deadline 次序可抢占后台预取，不能抢占已经提交的 FINAL。并发每 provider 初始 1，确认线程安全/显存后提高；同 cache key 合并 in-flight。用户暂停、route/navigation、window/source change 递增 epoch 并取消旧任务。过期 response 只计数不显示/缓存。

timeout、unsupportedLanguage、permissionDenied、protectedContent、noAudioOrUnknown、modelUnavailable、overloaded、qualityRejected、staleRevision 是有区别的 typed error。重试同一 revision 最多 2 次，指数退避带 jitter，总 deadline 不延长；失败保留原文。worker 连续崩溃 3 次/5 分钟熔断，明确选择 CPU/Lite 或停止当前源，不能换云。

权限拒绝与内容策略拒绝不会触发 OCR 绕过；只有 `UNREADABLE_NON_SENSITIVE` 才允许经同意的 fallback。模型下载网络与 translation upload 网络是不同 capability。

## 目录蓝图

以下目录在各 Phase 才逐步建立；本次不生成空产品脚手架。

```text
ambient-translate/
  apps/windows/                 WPF shell, settings, tray
  apps/android/                 Compose + WebView + services
  apps/ios/                     SwiftUI + Reader + Safari container
  extensions/browser-extension/ src/{content,background,popup,settings,browser-adapter}
  core/contracts/               JSON schemas, versions, generated DTO sources
  core/translation-core/        Rust crate
    src/{decision,context,glossary,memory,quality,sensitive,session}
  core/bindings/{wasm,cabi,uniffi}/
  engines/translation/{ct2,ort-mobile,llama,cloud}/
  engines/asr/{sherpa,whisper,nemotron}/
  engines/ocr/{windows,paddle-ort}/
  engines/vad/silero/
  runtime/{broker,native-host,worker,ipc}/
  adapters/{dom,windows-uia,windows-audio,screen-capture,android-accessibility,audio-capture}/
  renderers/{dom,windows-overlay,android-overlay,subtitle}/
  packages/{settings-schema,design-tokens}/
  models/{manifests,licenses}/
  tests/{golden,integration,e2e,performance,privacy,fixtures}/
  tools/{gate,benchmark,model-convert,release}/
  docs/adr/
  research/{evidence,legacy-validation,work}/
```

架构允许新增模型/平台适配器而不修改语义枚举。依赖图检查禁止 core → adapters/apps/engines；绑定只依赖 core；各平台禁止相互 import；实验代码不能进入发布包。

## 规范权威与执行依赖

User hard constraints → Legal / Security / Privacy boundaries → Verified platform capability facts → Core contracts → ADR → Execution Plan → Platform implementation details。Core contract 不得覆盖 password / secure field、DRM、OS capture policy、user consent、store policy、privacy restriction、platform permission model。能力未知保持未验证，不能由数据模型推导授权或 Supported。

核心架构不变；[执行 DAG](17-roadmap.md)只定义任务前置与分支 Gate，不要求同时开发所有平台。工程实现资格与发布资格分开，跨平台共享 Core 的真实回归仍会阻断受影响分支。

Safari 只共享 message schema、DOM adapter concepts、TranslationSegment、Core WASM logic 与 provider contract；独立实现 Safari Extension Adapter、Containing App / Native Handler Bridge、lifecycle、entitlement、App Group / Keychain boundary。不得直接复用 Chrome Native Messaging 的 host 注册、transport 或进程常驻假设；实际 API 名称及 availability 在 P11 使用当前 Apple SDK 编译、权限和真机验证后确定。
