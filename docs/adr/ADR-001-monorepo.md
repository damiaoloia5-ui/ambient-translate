# ADR-001 — Monorepo

日期：2026-09-11；状态：架构决定 ACCEPTED；模型/设备生产准入依 Gate。

## Context

一个系统覆盖四种平台，旧项目单独保留。

## Options

新独立monorepo；复用旧repo；多个平台repo。

## Decision

选择新ambient-translate monorepo，旧DeskTranslate只读reference；按Phase创建源码目录。

## Reasons

契约、语料和跨平台修改可以同revision验证，避免旧云/OCR假设渗入。

## Trade-offs

多语言工具链和CI路径过滤更复杂；不建大型任务编排服务。

## Risks

P0遵循[章程初始化授权](../00-project-charter.md)：已有明确、目录限定的最终 ZCode 授权时不得重复询问；核验目录后直接执行。仅未知 worktree、目录归属不符、影响旧库风险或意外 Git 元数据暂停；未授权时才请求一次。旧代码权属另核，不自动导入。

## Fallback

跨平台build按path分job，保留统一contract Gate；按[Dependency DAG](../17-roadmap.md)调度就绪分支，外部阻塞只沿实际依赖传播，不拆出四份业务规则。

## Verification / Sources

Phase 0、1；详见 [执行计划](../ZCODE_EXECUTION_PLAN.md)、[技术研究](../04-technology-research.md)、[官方来源](../research-sources.md)。重新评估触发条件：正式Gate未达标、OS/API政策改变、许可证不可接受、部署目标变更；必须更新相关契约、测试及本ADR，不能默默改架构。
