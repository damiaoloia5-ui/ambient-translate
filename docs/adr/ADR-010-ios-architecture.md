# ADR-010 — iOS Architecture

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

Safari可提供DOM体验，但第三方系统采集/显示能力不等于Android。

## Options

SwiftUI+Safari/WKWebView；把Android全局方案照搬；全App要求最新iOS。

## Decision

基础min iOS17，Safari/Reader优先；iOS27示例对应Modern capture独立实验flag。

Safari 只共享 message schema、DOM adapter concepts、TranslationSegment、Core WASM logic 与 provider contract；独立实现 Safari Extension Adapter、Containing App / Native Handler Bridge、lifecycle、entitlement、App Group / Keychain boundary。不得直接复用 Chrome Native Messaging 的 host 注册、transport 或进程常驻假设；实际 API 名称及 availability 在 P11 使用当前 Apple SDK 编译、权限和真机验证后确定。

P11只依赖P2与P3-DOM已验证可复用契约/renderer成果，不依赖P10或Firefox；Apple资源缺失只阻塞对应Apple子Gate及P12-iOSSafari。

## Reasons

不让新API提高基础最低OS，不把capture误作global overlay。

## Trade-offs

Safari native request/extension内存可能不能承载本地模型，需早spike。

## Risks

SDK availability/发布状态/签名/真机未验证；不得从搜索片段标全功能Supported。

## Fallback

保留Reader接力与旧系统功能；现代capture或Safari内联子Gate未达时分别报告限制。

## Verification / Sources

Phase 11、12；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。
