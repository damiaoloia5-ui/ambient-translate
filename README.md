# Ambient Translate

跨平台、上下文感知的实时语言理解与显示层。工程目录固定为 `ambient-translate`，商业名称尚未确定。

**当前交付：Planning 1.1.1（2026-09-12）最终依赖修订包；尚未开发产品。** 英语到简体中文是首个验收语言对，协议使用 BCP 47，不把语言对写死。

从 [ZCode 完整执行计划](docs/ZCODE_EXECUTION_PLAN.md) 开始；先读 [架构决策摘要](docs/ARCHITECTURE_DECISION_SUMMARY.md)、[旧项目审计](docs/01-legacy-audit.md) 和 [系统架构](docs/03-system-architecture.md)。

## 规划索引

| 文档 | 用途 |
|---|---|
| [项目章程](docs/00-project-charter.md)、[产品需求](docs/02-product-requirements.md) | 目标、优先级、范围、能力边界 |
| [技术研究](docs/04-technology-research.md)、[来源登记](docs/research-sources.md) | 官方依据、核查日期与版本边界 |
| [数据契约](docs/05-translation-segment-contract.md)、[决策引擎](docs/06-translation-decision-engine.md) | 唯一跨平台语义规范 |
| [Web](docs/07-web-translation-plan.md)、[Windows](docs/08-windows-plan.md)、[字幕](docs/09-live-subtitle-plan.md) | 首发能力 |
| [Android](docs/10-android-plan.md)、[iOS](docs/11-ios-plan.md) | 移动能力与限制 |
| [模型](docs/12-ai-model-strategy.md)、[许可证](docs/13-license-matrix.md) | 候选评测与准入 |
| [隐私安全](docs/14-security-privacy.md)、[测试](docs/15-testing-strategy.md)、[性能](docs/16-performance-benchmarks.md) | 不可跳过的验收 |
| [路线图](docs/17-roadmap.md)、[风险](docs/18-risk-register.md)、[发布](docs/19-release-strategy.md) | Phase 0–13 与发布边界 |
| [需求追踪](docs/requirements-traceability.md)、[一致性审查](docs/PLANNING_CONSISTENCY_REVIEW.md) | 交付完整性 |

`research/legacy-validation/` 是旧项目 HEAD 的隔离验证副本，**NOT PRODUCTION CODE**，不属于新系统实现。旧项目仍在 `D:\AIProjects\桌面实时翻译`，未搬迁、修改、删除。

当前目录不是 Git 仓库，无法执行 Git 版本备份流程。本次未 `git init`、commit、tag 或 push；ZCode 按[章程](docs/00-project-charter.md)消费已有明确初始化授权，不重复询问；本轮不执行初始化。规划完整不代表软件已可用，也不代表任何模型已经通过本机性能测试。

校验和可移植运行方法见[研究证据说明](research/README.md)。路线使用[Dependency DAG](docs/17-roadmap.md)，Phase 编号不构成全平台串行屏障。
