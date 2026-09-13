# ADR-008 — IPC / Runtime

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

桌面模型崩溃不应拖死UI，也不能开启可被网页滥用的本地服务。

## Options

named pipe；stdin/stdout；HTTP；gRPC；shared memory；Python server。

## Decision

Windows shell/broker named pipe；worker私有framed pipe；Chrome/Edge native messaging（Firefox另验）；media独立二进制channel。

Safari 桥接单独按 [ADR-010](ADR-010-ios-architecture.md) 验证；仅复用schema及Core/Provider协议，不复用Chrome transport。

## Reasons

用户级ACL和继承句柄让授权范围清晰，初版没有监听端口。

## Trade-offs

JSON复制与多进程稍有成本，256KiB控制帧限额；跨浏览器host安装需测试。

## Risks

sender伪造、长度溢出、超时、旧revision、stdout日志污染。

## Fallback

先小ROI/PCM复制，benchmark证明瓶颈后shared memory；移动用进程内native库不模拟daemon。

## Verification / Sources

Phase 2、3、4、6；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。
