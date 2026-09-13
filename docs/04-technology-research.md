# 04 — 当前技术研究与选型依据

日期 2026-09-11。事实来源及版本见 [官方来源登记](research-sources.md)。本文件的性能判断是工程风险分析，**没有本机模型测量结果**；最终 KPI 见 [benchmark 方案](16-performance-benchmarks.md)。

## 平台与 UI

| 对象 | 查证结果 | 决策/理由 | 风险与 fallback |
|---|---|---|---|
| Windows 音频 | 进程 loopback 示例要求 build20348；可包括子进程 | runtime feature probe，优先显式进程树来源 [R01](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/) | 不能定位单浏览器 tab；经用户同意改 endpoint，仍失败可选 mic |
| Windows UIA | 可访问能力/权限由 provider 决定 | TextPattern → 非 editable ValuePattern/Name；只读 [R03](https://learn.microsoft.com/en-us/dotnet/framework/ui-automation/ui-automation-security-overview) | UIA_TIMEOUT 与敏感拒绝分开，前者可用户授权 OCR |
| Windows AI OCR | 官方要求 NPU，支持 polygon/confidence | 可选加速 adapter，不能唯一基础 OCR [R04](https://learn.microsoft.com/en-us/windows/ai/apis/text-recognition) | 无硬件则 portable OCR；小字仍需测 |
| Windows shell | .NET10 是当前 LTS | C# WPF .NET10，overlay 单独 native HWND；选成熟互操作与测试生态 [R05](https://dotnet.microsoft.com/en-us/platform/support/policy) | WinUI3 更现代但引入 AppSDK 生命周期复杂度；Tauri/Electron 增加 WebView 层；旧 WinForms仅参考 |
| Chrome/Edge；Firefox另验 | MV3 content scripts 与页面共享 DOM | TS + Vite + 标准 WebExtension adapters；Rust WASM语义；native messaging 本地模型 | service worker 会重启，队列状态不能只在内存；Safari独立bridge见[iOS方案](11-ios-plan.md)；见 [Chrome](https://developer.chrome.com/docs/extensions/develop/concepts/content-scripts) |
| Android | Compose、MediaProjection、PlaybackCapture 官方支持 | Kotlin/Compose/WebView，minSdk29 是产品选择；targetSdk 在 Phase0/12 按当时 Play 要求锁定 | API29 不等于能 single-app sharing（14+）；政策可能拒绝 Accessibility，保留 Reader |
| iOS | Safari extension 从 iOS15；新官方 capture 示例 min27 | SwiftUI/WKWebView，产品最低 iOS17 为维护成本选择；capture 为独立 availability flag | 不提高整个 App minOS；modern path 不通过则禁用而保留 Safari/Reader |

Windows 首发支持当前仍受支持的 Windows11 x64；Windows10 19041+仅兼容实验，不宣传仍受系统厂商维护。ARM64 在 Phase7/12 单独 build/硬件 Gate。Android OEM 与浏览器版本保存在 compatibility manifest，不用平台名替代实证。

## 共享 Core 比较

| 路线 | 优点 | 成本/否决理由 |
|---|---|---|
| Rust shared core | 内存安全、同规则编译 native/WASM、适合无 IO 核心 | FFI/工具链需要 Phase1 smoke；采用 |
| C++ shared core | 推理生态与 native成熟 | 字符串/span/并发内存错误成本高；仅用于窄推理封装 |
| 原生重复实现 | 各平台易接系统 API | 四份规则会漂移；否决业务规则复制 |
| WASM everywhere | 单产物理论复用 | 手机额外 VM、系统 API/线程/模型不直接可用；仅浏览器 |
| schemas + 各端实现 | 协议共享容易 | 同 schema 不保证相同决策；仅用来生成 DTO，不能替代共享 Core |
| local service | 桌面隔离 GPU crash | 手机/iOS 不能假定 daemon；只用于 Windows/desktop companion |

Rust Core 内所有逻辑需平台无关；UniFFI 同步 API 缩小 Swift6 并发绑定风险。[UniFFI 官方说明](https://mozilla.github.io/uniffi-rs/latest/swift/overview.html)

## OCR 候选对比

| 候选 | 英语/小字/UI/混合文本 | CPU/GPU、框/置信度 | 体积/移动 | 结论 |
|---|---|---|---|---|
| Windows.Media.Ocr | 系统支持语言；旧代码可接；小字指标未测 | OS provider，词框；标准旧接口没有统一置信度 | 系统组件，不打包模型；Windows专用 | 可选 fallback；不自动装语言包 |
| Windows AI OCR | 官方文本边界/置信度；未测 screen corpus | NPU限定；polygon | 系统部署依赖；Windows硬件路径 | 可选 accelerator |
| PP-OCRv6 tiny/small/medium | 当前候选，tiny与多语覆盖不同；小字/暗色/混排须测 | Paddle/ONNX路径，det+rec；confidence需要校准 | 原始文档提供单模块大小，最终 bundle另测；native/mobile验证 | Phase5 与 v5同场比测，质量达标后优先较小档 |
| PP-OCRv5 mobile/server | 冻结对照，避免只追新模型 | CPU为最低路径，GPU为可选；词/行 postprocess由adapter负责 | 要包含检测+识别+字典，不只报recognizer大小 | v6导出/质量失败时替代 |
| Tesseract 5 系列 | 成熟可研究备选，UI小字不预设优秀 | CPU、box/confidence依版本 | 语言数据独立许可/大小 | 未入默认短名单，重新查证后才纳入 |

候选来自 [PaddleOCR 当前官方 pipeline](https://www.paddleocr.ai/main/en/version3.x/pipeline_usage/OCR.html)。网页上的推理毫秒数不含完整前后处理，不能作端到端承诺；“ONNX-based OCR”是 runtime 格式，不是模型名称。确定 det、rec、字典、pre/postprocessing、量化一整套才可比较。

## AI runtime 与字幕/翻译模型

桌面 CPU NMT 起步用 CTranslate2 原生 API + SentencePiece；ORT负责 portable OCR/移动 NMT；llama.cpp 是上下文 LLM 可选worker。Rust 原生推理库若缺算子不替换成熟 runtime；Python仅做受控 benchmark/转换，不作为主部署。CTranslate2 当前文档为4.8.2，但生产必须精确 pin SDK/ABI/转换器。[官方支持模型表](https://opennmt.net/CTranslate2/guides/transformers.html)

ASR 比较真流式 Zipformer/sherpa、Nemotron English和3.5、多语 Whisper turbo 的滚窗路线。Whisper.cpp 和 faster-whisper 是不同 runtime，不是同一种速度质量的独立模型。翻译比较 OPUS-MT（CPU启动基线）、MADLAD3B（多语NMT）、Qwen3-4B（上下文）、TranslateGemma4B（专门翻译，自定义许可）。细项和实验表见 [模型策略](12-ai-model-strategy.md)。选择默认的输入是可复现质量、资源、许可和包装 Gate，不是模型知名度。

所有决定都有明确替代：Core FFI失败缩小边界而不复制规则；移动大模型不可行则小型本地NMT；NMT token对齐不可靠则结构降级并计失败；OS禁止capture就停止/换受支持入口，不尝试hook。
