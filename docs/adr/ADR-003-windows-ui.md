# ADR-003 — Windows UI

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

需要托盘、原生capture/UIA和可靠不抢焦点overlay。

## Options

WPF .NET10；WinUI3；WinForms；Tauri；Electron；Qt。

## Decision

WPF .NET10 shell，独立native HWND overlay，AI与UI进程分离。

## Reasons

成熟Windows互操作与测试；.NET10 LTS优于继续新建即将结束支持的.NET8产品。

## Trade-offs

WPF视觉现代化需design tokens；overlay透明/多DPI需要Win32验证，不能只依赖WPF窗口配置。

## Risks

当前机器只对旧.NET8测试；新.NET10 WPF SDK/runtime在P4精确安装/锁定，不宣称已验证。

## Fallback

overlay不可用保留side panel；WPF遇局部API问题加窄native bridge，不整体换Electron。

## Verification / Sources

Phase 4、5；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。

