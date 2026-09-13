# ADR-002 — Shared Core

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

规则/术语/隐私若分端实现会产生保护行为不一致。

## Options

Rust native+WASM；C++；全TS；全Python；native重复；schemas-only；local service。

## Decision

Rust无平台IO语义Core；浏览器WASM；Windows C ABI；Android/Swift UniFFI同步facade。

## Reasons

内存安全与一致性；平台可独立采集/渲染，模型不会绑定Core。

## Trade-offs

FFI、UTF8 offsets、工具链有成本；WASM不带GPU runtime；C++仅推理shim。

## Risks

Swift6 async支持和移动打包要实测，Phase1 native/WASM及后续移动golden是必过Gate。

## Fallback

绑定失败缩窄至同步UTF8 JSON facade与显式buffer ownership；仍同Rust Core，不复制业务。

## Verification / Sources

Phase 1、8、11；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。

