# ADR-004 — Browser Extension

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

Web质量需要DOM结构和可逆渲染，跨浏览器能力不同。

## Options

MV3+TS标准adapter；网页截图OCR；所有逻辑MAIN world；每浏览器独立。

## Decision

Chrome/Edge MV3，TS DOM/render + WASM Core；P7C Firefox adapter，P11 Safari；两者从P3可复用成果分支，Safari不依赖Firefox完成。

Safari 只共享 message schema、DOM adapter concepts、TranslationSegment、Core WASM logic 与 provider contract；独立实现 Safari Extension Adapter、Containing App / Native Handler Bridge、lifecycle、entitlement、App Group / Keychain boundary。不得直接复用 Chrome Native Messaging 的 host 注册、transport 或进程常驻假设；实际 API 名称及 availability 在 P11 使用当前 Apple SDK 编译、权限和真机验证后确定。

## Reasons

结构优先、共享语料/协议；原位写Text.data且CAS，冲突时side panel。

## Trade-offs

框架hydration/virtualization无法保证普适；native companion初版需安装。

## Risks

service worker重启、CSP/WASM、iframe权限、closed Shadow DOM限制。

## Fallback

frame无权限跳过；复杂框架改双语/side panel；companion缺失提示安装或原文，不转云。

## Verification / Sources

Phase 3、7、11；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。
