# ADR-005 — ASR Engine

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

低延迟字幕不能默认Whisper最佳或把stream示例当原生流式。

## Options

sherpa Zipformer；Nemotron English/3.5；Whisper turbo+faster-whisper；whisper.cpp小模型。

## Decision

统一AsrProvider与PARTIAL/FINAL契约，P6同语料比测；至少CPU fallback，NVIDIA候选不强依赖。

## Reasons

真流式/滚窗可在同state machine比较；质量/延迟/许可共同决定默认profile。

## Trade-offs

多runtime实验增加工作量，只有获准胜出/备用组合进入产品。

## Risks

Zipformer权重许可尚未清查；Nemotron新runtime/许可证不同；Whisper静音幻觉。

## Fallback

未清权候选不下载分发；用MIT Whisper小模型对照，RTF失败不能标实时完成。

## Verification / Sources

Phase 6、7、10；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。

