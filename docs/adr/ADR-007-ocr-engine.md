# ADR-007 — OCR Engine

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

旧OS英语包使普通用户卡在OCR安装，OCR不该是唯一文本源。

## Options

Windows.Media.Ocr；Windows AI OCR；Paddle v6/v5 +ORT；其他native OCR。

## Decision

OcrProvider抽象；P5 v6与v5小模型比测；OS OCR为能力检测后的可选路径。

## Reasons

普通CPU可移植fallback与NPU加速并存；UIA/DOM优先。

## Trade-offs

要维护预后处理、det/rec/字典、许可；OCR confidence并非天然可跨模型比较。

## Risks

小字暗色UI质量、转换算子、下载包大小、浮层自反馈；尚未测。

## Fallback

OS OCR已可用可暂时对照；不存在通用离线候选则P5 Gate保持失败，不强装语言包宣称完成。

## Verification / Sources

Phase 5、9；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。

