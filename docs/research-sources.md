# 官方研究来源登记

统一核查日期：**2026-09-11**。以下 URL 均在本次研究中通过网页工具打开或检索到官方正文；`滚动文档` 不表示已锁定发布版本。包的 patch、模型 commit SHA、tokenizer/权重 checksum 在对应模型准入 Phase 下载前记录，不以 main/latest 当生产版本。

| ID | 官方来源 | 本次可验证内容 / 版本边界 |
|---|---|---|
| R01 | [Application loopback sample](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/) | 文档 2026-02-19；process tree；最低 build 20348 |
| R02 | [WASAPI Loopback](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording) | shared-mode；受保护内容不可由可信驱动 loopback 捕获 |
| R03 | [UI Automation security](https://learn.microsoft.com/en-us/dotnet/framework/ui-automation/ui-automation-security-overview) | managed API 的权限边界；旧框架文档，不代替新 SDK 编译验证 |
| R04 | [Windows AI OCR](https://learn.microsoft.com/en-us/windows/ai/apis/text-recognition) | NPU 路径、词/行/polygon/confidence；小字仍可能不准 |
| R05 | [.NET support](https://dotnet.microsoft.com/en-us/platform/support/policy) | .NET 10 LTS；本次列表 patch 10.0.12；支持到 2028-11-14 |
| R06 | [Chrome content scripts](https://developer.chrome.com/docs/extensions/develop/concepts/content-scripts) | isolated world 仍共享 DOM；脚本隔离不保证 DOM 不冲突 |
| R07 | [Chrome native messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging) | 宿主许可、JSON 长度帧、extension allowlist |
| R08 | [Android MediaProjection](https://developer.android.com/media/grow/media-projection) | Android 14 单 app sharing、每 session 授权、onStop；15 QPR1 锁屏停止 |
| R09 | [Android playback capture](https://developer.android.com/media/platform/av-capture?authuser=19) | Android 10/API29、RECORD_AUDIO、projection、同 user profile、UID/usage filter |
| R10 | [Google Play Accessibility policy](https://support.google.com/googleplay/android-developer/answer/10964491) | prominent disclosure、affirmative consent、声明/审核；不能误报 isAccessibilityTool |
| R11 | [Jetpack Compose docs](https://developer.android.com/develop/ui/compose/documentation) | 官方原生 UI toolkit 与测试/语义/性能工作流 |
| R12 | [Safari 15 release notes](https://developer.apple.com/documentation/safari-release-notes/safari-15-release-notes?language=objc) | iOS/iPadOS 15 起 Safari Web Extensions |
| R13 | [Safari developer overview](https://developer.apple.com/safari/) | 跨 Apple 设备 extension，可由 Xcode 或 packager 转换；不等于免审核 |
| R14 | [iOS ScreenCaptureKit sample](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-on-ios?changes=l_7_5&language=objc) | 本次索引正文明确示例要求 iOS27+、system picker、background modes；发布成熟度未确认 |
| R15 | [SCStream](https://developer.apple.com/documentation/screencapturekit/scstream) | 页面 JS shell；Markdown 抓取不支持，SDK availability 尚需 Phase 11 编译核验 |
| R16 | [ReplayKit](https://developer.apple.com/documentation/replaykit) | 官方框架入口；不可从 framework 名推导跨 App overlay |
| R17 | [PaddleOCR pipeline](https://www.paddleocr.ai/main/en/version3.x/pipeline_usage/OCR.html) | 当前文档含 PaddleOCR 3.7 / PP-OCRv6 tiny/small/medium；v5 仍可选 |
| R18 | [PaddleOCR repository](https://github.com/PaddlePaddle/PaddleOCR) / [license](https://github.com/PaddlePaddle/PaddleOCR/blob/main/LICENSE) | 代码 Apache-2.0；单个模型及其转换产物须分别登记 |
| R19 | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) / [license](https://github.com/k2-fsa/sherpa-onnx/blob/master/LICENSE) | 跨平台离线/流式 runtime，代码 Apache-2.0，不覆盖所有模型 |
| R20 | [sherpa Android example](https://github.com/k2-fsa/sherpa/blob/master/docs/source/onnx/android/build-sherpa-onnx.rst) | zipformer bilingual 2023-02-20 的 native Android 路径；不是新模型质量证据 |
| R21 | [Whisper turbo model card](https://huggingface.co/openai/whisper-large-v3-turbo) | 多语 ASR 候选；滑窗实时需额外算法 |
| R22 | [faster-whisper](https://github.com/SYSTRAN/faster-whisper) | CTranslate2 实现、CPU/GPU 路径；vendor benchmark 不是本项目 KPI |
| R23 | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | 原生跨平台、量化与实时示例；非原生增量 ASR 模型证明 |
| R24 | [Nemotron English streaming 0.6B](https://huggingface.co/nvidia/nemotron-speech-streaming-en-0.6b) | 2026-03 更新；80/160/560/1120ms chunk；NVIDIA Open Model License |
| R25 | [Nemotron 3.5 streaming 0.6B](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b) | 当前多语候选，语言成熟度分层；许可证 OpenMDW-1.1 |
| R26 | [OpenMDW-1.1](https://openmdw.ai/license/1-1/) | 必须随精确 checkpoint 复核许可与 notice |
| R27 | [OPUS-MT en-zh](https://huggingface.co/Helsinki-NLP/opus-mt-en-zh) | 2020-07-17 原始模型；Apache-2.0；目标语言 token 与 SentencePiece |
| R28 | [MADLAD400 3B MT](https://huggingface.co/google/madlad400-3b-mt) | 多语 NMT；Apache-2.0 |
| R29 | [Qwen3-4B-Instruct-2507](https://huggingface.co/Qwen/Qwen3-4B-Instruct-2507) | Apache-2.0；固定历史候选，不声称当前最佳/最新 |
| R30 | [TranslateGemma 4B](https://huggingface.co/google/translategemma-4b-it) / [Gemma terms](https://ai.google.dev/gemma/terms) | 专用翻译模型；model card 输入 2K；自定义使用/分发条款 |
| R31 | [NLLB distilled600M](https://huggingface.co/facebook/nllb-200-distilled-600M) | CC-BY-NC-4.0，排除商业默认方案 |
| R32 | [CTranslate2 Transformers](https://opennmt.net/CTranslate2/guides/transformers.html) | 文档 4.8.2；MarianMT/T5/Whisper 等支持，转换需 tokenizer 正确 |
| R33 | [ORT C++](https://onnxruntime.ai/docs/get-started/with-cpp.html) | C/C++ 原生 CPU/GPU 可选、移动入口；转换和 EP 支持要实测 |
| R34 | [llama.cpp](https://github.com/ggml-org/llama.cpp) | 原生 LLM/GGUF 推理候选 |
| R35 | [Silero VAD](https://github.com/snakers4/silero-vad) | 本地 VAD；模型/runtime 具体版本仍需锁定 |
| R36 | [UniFFI guide](https://mozilla.github.io/uniffi-rs/latest/) / [Swift](https://mozilla.github.io/uniffi-rs/latest/swift/overview.html) | Kotlin/Swift bindings；Swift6 async/Sendable 有边界，使用同步 facade |
| R37 | [WIPO database](https://www.wipo.int/en/web/global-brand-database) | 名称清查入口；不代表完成全地域法律检索 |
| R38 | [Voqa](https://www.thisisvoqa.com/) | 名称语境对比：ambient voice，不是同名冲突认定 |
| R39 | [DeepL text API](https://developers.deepl.com/api-reference/translate/request-translation) | context与glossary等参数；batch文本独立翻译；服务条款仍按用户profile审查 |
| R40 | [Azure Translator](https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/overview) | 官方文本翻译服务概览；未开通账户/调用API，不作费用/留存承诺 |
| R41 | [Play target SDK](https://developer.android.com/google/play/requirements/target-sdk?hl=zh-CN) | 2026-08-31起手机新应用/更新target API36+；minSdk是不同概念 |
| R42 | [Android developer verification](https://developer.android.com/developer-verification) | 本次时间表列2026-09-30四国参与商店起实施，2027后扩展；发布地区/渠道另核 |

研究限制：没有下载权重、运行 OCR/ASR/NMT benchmark、获取 Apple SDK、实际测试手机/浏览器扩展或做商标法律清查。遇到 JS-only/TLS 的精确 availability/许可证快照留有 Gate，未改用非官方营销描述补足。实现时超过 30 天或跨新 OS/商店版本必须重查动态政策；冻结已验证版本后允许独立更新 Provider，不强制追逐最新模型。
