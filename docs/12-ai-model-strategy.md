# 12 — AI / Model Strategy

状态：架构和候选已定，生产默认模型尚未获准；没有下载权重或跑推理。核查日期2026-09-11。模型ID而非family品牌是准入单位；main分支会变，Phase2/5/6获取前先记录exact revision及许可，再下载、转换、hash和测试。

## TranslationProvider 策略

`offline` 只选已安装本地模型；`balanced` 普通段本地，难句可使用已经单独授权的cloud profile，否则仍本地/原文；`quality` 在用户允许的执行位置选择较高质量模型，不能把quality等同必上云。三种策略都遵守敏感Gate/成本上限/截止时间。语言支持由model manifest给出。

| 模型/Provider | 适合的实验角色 | 上下文/技术中文/字幕风险 | CPU/GPU/移动与大小 | 当前决定 |
|---|---|---|---|---|
| [Helsinki-NLP/opus-mt-en-zh](https://huggingface.co/Helsinki-NLP/opus-mt-en-zh) | 英中CPU NMT可复现baseline | 句级、无可靠跨段指代；技术词和placeholder需测试；正确选择简体目标token | CT2 CPU INT8候选，移动ORT导出另验；下载字节以exact bundle manifest为准 | Phase2第一候选，不能因轻量就称最终质量合格 |
| [google/madlad400-3b-mt](https://huggingface.co/google/madlad400-3b-mt) | 多语NMT比较 | 不是任意长文context引擎；术语/混合内容另验 | 3B规模，CPU/RAM/移动成本高；desktop quality候选 | Phase7，与baseline同语料比 |
| [Qwen/Qwen3-4B-Instruct-2507](https://huggingface.co/Qwen/Qwen3-4B-Instruct-2507) | 段落/技术文档context LLM | 遵循结构、否定/专名/术语的质量待测，prompt injection需防 | 4B、llama.cpp量化；桌面GPU可选，移动非默认 | 固定历史对照，不宣称最新最佳 |
| [google/translategemma-4b-it](https://huggingface.co/google/translategemma-4b-it) | 2026专用翻译候选 | 官方model card输入2K，不能照搬Qwen长context配置；不同语言质量单测 | 4B，量化与模型runtime兼容需要Gate | 自定义Gemma许可review后才能默认分发 |
| [DeepL text API](https://developers.deepl.com/api-reference/translate/request-translation) | 显式云端质量对照 | context参数独立，batch条目不自动共享上下文；glossary/标签支持受语言/接口约束 | 网络/费用/地区/留存条件，非离线 | Phase7可选BYOK，无Key不阻断本地 |
| [Azure Translator](https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/overview) | 云NMT候选 | 按API能力传术语/上下文，不假设等同LLM | 账户、region、数据处理条款需用户选择后审查 | 可选，不开通账户/付费 |
| Generic Cloud LLM BYOK | 自定义endpoint/profile | schema输出和模型能力逐profile测试 | Key在OS vault；费用上限；兼容接口不等于隐私合规 | 独立同意后启用 |
| [NLLB-200 distilled600M](https://huggingface.co/facebook/nllb-200-distilled-600M) | 研究对照 | 不作商业基础依赖 | NC许可 | 商业发布排除 |

所有候选 translation latency、中文可读性、技术文档准确度和字幕一致性均为NOT_MEASURED。下载大小、RSS/VRAM不能从参数量直接填结果：例如4B四位参数理论约2GB只是权重位数下界，不包含量化元数据、KV、tokenizer、runtime和并发；本计划不据此宣传硬件要求。

## ASR 候选

| 候选 | Streaming/partial/final | 英语/未来语言 | 资源与部署 | 准入 |
|---|---|---|---|---|
| sherpa-onnx + streaming Zipformer（首试English小模型，双语2023-02-20作兼容对照） | 真流式state/cache，endpoint由adapter与VAD控制 | English或指定双语model，不能从runtime语言列表推定模型支持 | ORT native/CPU/Android路径；每个weight许可、大小、WER需独立核对 | Phase6 CPU fallback优先实验 |
| [Nemotron English0.6B](https://huggingface.co/nvidia/nemotron-speech-streaming-en-0.6b) | cache-aware RNNT，官方提供多档chunk | English，2026-03checkpoint | NVIDIA路径候选；chunk是算法输入块而非E2E延迟；VRAM/RAM实测 | 与Zipformer同audio比；自定义许可 |
| [Nemotron3.5 streaming0.6B](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b) | 真流式候选 | 多语言按transcription-ready/broad/adaptation分层，不能宣称每个locale生产就绪 | Windows原生可打包runtime是独立风险，先CPU/GPU PoC | OpenMDW-1.1，不沿用English旧license |
| Whisper large-v3-turbo + faster-whisper | 滚窗/重解码模拟流式，需要稳定算法 | 多语、离线；ASR不直接把Whisper翻译输出当中文字幕 | CT2 CPU/GPU；Windows CUDA依赖、模型大小/耗电需测 | GPU baseline，不锁死 |
| Whisper base/small + whisper.cpp | 同样是滚窗式，runtime有实时示例 | English与多语权重分别选择 | C++量化/CPU/mobile更易部署候选，准确性未测 | CPU fallback对照 |

比测English quality、WER/漏句/幻觉、首partial/句末final、RTF、CPU%、peak RAM/VRAM、冷启动、model package bytes、30分钟热稳定。每个候选至少相同11类音频、同样chunk/VAD/endpoint报告，不能直接拼接不同官方榜单。NeMo/Python runtime仅可放research benchmark；正式worker不能要求普通用户安装Python/CUDA开发工具。新原生runtime支持必须经过license、Windows packaging与API测试才可选。

## OCR / VAD

OCR shortlist：PP-OCRv6 tiny/small、PP-OCRv5 mobile基线、Windows.Media.Ocr、Windows AI OCR；det/rec/字典/后处理作为整体bundle。[Paddle官方](https://www.paddleocr.ai/main/en/version3.x/pipeline_usage/OCR.html) 的v6是当前研究对象，v5不是“当前最新”。测试英语小字、code/prose、深浅色、低对比、DPI、CPU/GPU、polygon/置信度校准、包大小/手机可移植性。VAD首试[Silero](https://github.com/snakers4/silero-vad)，静音/低声漏检和CPU占用必须测，不把VAD置信度当ASR置信度。

## Model Manager（最小能力Phase2，完整Phase7）

最小模型安装/校验不能拖到Phase7，否则Phase3没有离线基础。模型状态 `ABSENT → CONSENTED → DOWNLOADING → VERIFIED → READY`，另有FAILED/INCOMPATIBLE/QUARANTINED。manifest字段：ID、upstream URL/revision、files+SHA256+bytes、tokenizer、convert tool/revision/options、runtime/ABI/opset、languages、quantization、RAM/VRAM实测profile、licenseID/digest、provenance、minimum OS、supported EP、signature。

下载仅允许登记HTTPS host、限制重定向/长度、断点续传、校验hash与签名、磁盘预检、临时目录原子切换；不执行模型中的remote code。卸载在无活跃session时删除用户选定模型，路径必须在model root内；卸载失败不动其他模型。升级保留旧兼容模型和TM key版本，回滚不加载损坏包。允许离线包导入，同样验证manifest/license/checksum。

硬件检测CPU/指令集、GPU/driver/VRAM、RAM、OS/arch；推荐Lite/Balanced/Quality源自实测profile而非显卡品牌猜测。普通UI不显示beam_size/int8_float16/CUDA compute capability；高级页可选。OCR/ASR/NMT不能同时无限加载；全局memory budget和GPU admission控制，字幕优先于P2网页预取。

## 模型选择算法

先筛许可证、隐私、目标语言和部署兼容，再筛硬保护与质量门槛，再按指定硬件延迟/内存Pareto排序。无候选达标就回到对应Phase修prompt/tokenizer/转换/模型或降低覆盖范围并标未达Gate；不能把失败模型改名为Lite宣称完成。Phase7冻结正式profile和可测KPI，每次模型更新重跑golden、授权网络测试和资源测试。
