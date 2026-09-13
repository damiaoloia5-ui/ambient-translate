# ADR-009 — Android

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

Reader与全局采集权限/分发风险差异大。

## Options

Kotlin/Compose；Flutter；ReactNative；Web-only；复制Core。

## Decision

Kotlin/Compose+WebView Reader先；UniFFI Core，native local provider；Global/Subtitle逐阶段。

## Reasons

原生service/projection/audio生命周期容易清晰表达，shared Core保一致。

## Trade-offs

两种overlay权限、OEM行为、mobile模型导出需要单独验证。

## Risks

Play Accessibility声明、user disclosure、投屏token每session、thermal。

## Fallback

Reader-only商店构建；投屏/音频不允许时明确禁用，mic须另行同意。

## Verification / Sources

Phase 8、9、10；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。

