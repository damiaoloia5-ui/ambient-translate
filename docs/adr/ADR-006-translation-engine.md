# ADR-006 — Translation Engine

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

本地无Key可用，技术/上下文质量还要提高。

## Options

OPUS NMT；MADLAD；Qwen；TranslateGemma；Cloud NMT/LLM；BYOK。

## Decision

P2先CPU CT2+OPUS-MT真实闭环与最小模型安装，P7比较context模型；统一TranslationProvider路由。

## Reasons

小基线验证接口、tokenizer、离线保障；模型切换独立于DOM/字幕。

## Trade-offs

句级NMT上下文弱；结构保护可能降低自然度，不能假装质量已合格。

## Risks

模型许可证/目标简体token/量化回归；cloud是独立同意范围。

## Fallback

对齐失败safe subspan+原文；质量不达标换已许可模型并重测，offline不转云。

## Verification / Sources

Phase 2、7、8、11；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。

