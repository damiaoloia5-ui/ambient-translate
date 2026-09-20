# ADR-007 — OCR Engine

日期：2026-09-11；状态：架构决定 ACCEPTED；**2026-09-20 实测后更新 provider 决策**；模型/设备生产准入依 Gate。

## Context

旧OS英语包使普通用户卡在OCR安装，OCR不该是唯一文本源。

## Options

Windows.Media.Ocr；Windows AI OCR；Paddle v6/v5 +ORT；其他native OCR。

## Decision

OcrProvider抽象；P5 v6与v5小模型比测；OS OCR为能力检测后的可选路径。

## Measured Provider Decision (2026-09-20)

同一 36-fixture corpus（12/16/24px × light/dark × 1.0/1.5x × prose/technical/url）实测：

| Provider | mean CER | 成功 | Detection Recall | cold | warm p50 | warm p95 |
|---|---|---|---|---|---|---|
| **PP-OCRv4 mobile ONNX (ORT 1.22.0)** | **0.018** | **36/36** | **1.00** | 379ms | 258ms | 458ms |
| Windows.Media.Ocr | 0.067 | 30/36 | 0.83 | OS-side | 2ms | 3ms |

正式决策：

- **PP-OCRv4-mobile-onnx = DEFAULT**（准确率 3.7x、全覆盖、跨平台 portable、许可清晰）
- **Windows.Media.Ocr = FAST_PATH**（可用时低延迟重扫；语言包缺失时自动降级到 DEFAULT）

满足硬性要求：不依赖 Windows 特定 OCR 语言能力，portable path 是默认路径。
证据：`docs/evidence/p5/p5-ocr-provider-comparison-2026-09-20.json`（由
`apps/windows.tests/PortableOcrComparisonTests` 生成）；模型 provenance：
`models/manifests/ppocr-en-mobile-ocr.json`。

## Reasons

普通CPU可移植fallback与NPU加速并存；UIA/DOM优先。

## Trade-offs

要维护预后处理、det/rec/字典、许可；OCR confidence并非天然可跨模型比较；portable path 慢约 100x（2ms vs 258ms）但只发生在 OCR 兜底路径（DOM>UIA 之后）。

## Risks

小字暗色UI质量（实测 12px 全过）、转换算子、下载包大小（12.4MB）、浮层自反馈；已实测主 corpus。

## Fallback

OS OCR 已可用作 FAST_PATH 对照；portable 为 DEFAULT 后不存在"必须装语言包"路径。

## Verification / Sources

Phase 5、9；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。

