# 需求追踪矩阵

编号对应用户原始请求的0–69节；原始请求副本见 [用户任务](../research/evidence/user-request.md)。这里记录规划覆盖与实现验收责任，**不是实现已经通过**。所有Gate细节在[执行计划](ZCODE_EXECUTION_PLAN.md)，Phase列0,13表示起点和最终聚合验收，不能理解为跳过中间阶段。

| Request section | 规划证据 | 实现Phase | 验收主题 |
|---|---|---|---|
| 0 | [00-project-charter.md](00-project-charter.md) | 0 | 根目录、代号、名称研究 |
| 1 | [02-product-requirements.md](02-product-requirements.md) | 1,2,13 | 产品三场景与多语言 |
| 2 | [02-product-requirements.md](02-product-requirements.md) | 3,5,6 | 三级核心场景 |
| 3 | [06-translation-decision-engine.md](06-translation-decision-engine.md) | 2 | Decision规则/保护/渲染条件 |
| 4 | [05-translation-segment-contract.md](05-translation-segment-contract.md) | 1,2 | 正交语义类型与UNKNOWN |
| 5 | [06-translation-decision-engine.md](06-translation-decision-engine.md) | 2,3 | Mixed spans及结构恢复 |
| 6 | [06-translation-decision-engine.md](06-translation-decision-engine.md) | 2,7 | 上下文分组与预算 |
| 7 | [06-translation-decision-engine.md](06-translation-decision-engine.md) | 2,7 | 三级术语优先级和冲突 |
| 8 | [05-translation-segment-contract.md](05-translation-segment-contract.md) | 2,7 | 缓存key/失效/隐私 |
| 9 | [07-web-translation-plan.md](07-web-translation-plan.md) | 3 | MV3模块及视口队列 |
| 10 | [07-web-translation-plan.md](07-web-translation-plan.md) | 3 | DOM身份/输入/模式恢复 |
| 11 | [07-web-translation-plan.md](07-web-translation-plan.md) | 3 | 增量mutation/框架/节点重用 |
| 12 | [08-windows-plan.md](08-windows-plan.md) | 5 | DOM/UIA/OCR优先级 |
| 13 | [04-technology-research.md](04-technology-research.md) | 5 | OCR候选多维比较 |
| 14 | [08-windows-plan.md](08-windows-plan.md) | 5 | frame/dirty/stable/track |
| 15 | [08-windows-plan.md](08-windows-plan.md) | 4,5 | overlay/DPI/点击透传 |
| 16 | [09-live-subtitle-plan.md](09-live-subtitle-plan.md) | 6 | 完整字幕pipeline |
| 17 | [09-live-subtitle-plan.md](09-live-subtitle-plan.md) | 6 | WASAPI/process tree音源 |
| 18 | [09-live-subtitle-plan.md](09-live-subtitle-plan.md) | 6,10 | DRM边界及显式换源 |
| 19 | [12-ai-model-strategy.md](12-ai-model-strategy.md) | 6,7 | 当前ASR与真流式比测 |
| 20 | [09-live-subtitle-plan.md](09-live-subtitle-plan.md) | 6 | PARTIAL/FINAL状态与revision |
| 21 | [09-live-subtitle-plan.md](09-live-subtitle-plan.md) | 6 | Fast/Refine和显示期限 |
| 22 | [06-translation-decision-engine.md](06-translation-decision-engine.md) | 6 | 字幕context预算 |
| 23 | [12-ai-model-strategy.md](12-ai-model-strategy.md) | 2,7 | Provider与本地/云模式 |
| 24 | [13-license-matrix.md](13-license-matrix.md) | 0,2,5,6,12 | 模型/库/SDK/数据许可证准入 |
| 25 | [06-translation-decision-engine.md](06-translation-decision-engine.md) | 2 | QualityGuard失败保原文 |
| 26 | [10-android-plan.md](10-android-plan.md) | 8 | Kotlin/Compose技术栈 |
| 27 | [10-android-plan.md](10-android-plan.md) | 8 | Reader URL/WebView/DOM |
| 28 | [10-android-plan.md](10-android-plan.md) | 9 | Accessibility只读/授权/overlay |
| 29 | [10-android-plan.md](10-android-plan.md) | 9 | MediaProjection单app/生命周期 |
| 30 | [10-android-plan.md](10-android-plan.md) | 10 | PlaybackCapture/mic条件 |
| 31 | [10-android-plan.md](10-android-plan.md) | 9,12 | Play当前披露/声明政策 |
| 32 | [11-ios-plan.md](11-ios-plan.md) | 11 | Swift/Safari能力边界 |
| 33 | [11-ios-plan.md](11-ios-plan.md) | 11 | ScreenCaptureKit/ReplayKit/新旧路径 |
| 34 | [07-web-translation-plan.md](07-web-translation-plan.md) | 3,7,11 | P3 Chrome/Edge；P7C Firefox与P11 Safari独立消费共享DOM成果 |
| 35 | [05-translation-segment-contract.md](05-translation-segment-contract.md) | 1 | Unified Segment与各输入 |
| 36 | [03-system-architecture.md](03-system-architecture.md) | 1,2 | 统一Core与平台adapter |
| 37 | [adr/ADR-002-shared-core.md](adr/ADR-002-shared-core.md) | 1 | Rust/C++/WASM/重复/service比较 |
| 38 | [adr/ADR-008-ipc.md](adr/ADR-008-ipc.md) | 2,4 | runtime与IPC比较/决策 |
| 39 | [00-project-charter.md](00-project-charter.md) | 2,7 | local-first无Key基础能力 |
| 40 | [14-security-privacy.md](14-security-privacy.md) | 2,7,12 | 默认数据生命周期/opt-in |
| 41 | [14-security-privacy.md](14-security-privacy.md) | 2,7 | 敏感Gate和最小云context |
| 42 | [16-performance-benchmarks.md](16-performance-benchmarks.md) | 2,5,6,7,13 | 实测方法、实验目标、不虚构KPI |
| 43 | [15-testing-strategy.md](15-testing-strategy.md) | 1,3 | Golden各类语料/字段 |
| 44 | [15-testing-strategy.md](15-testing-strategy.md) | 2,13 | 不该翻指标/分母定义 |
| 45 | [15-testing-strategy.md](15-testing-strategy.md) | 6,10 | 11类音频与WER/稳定性 |
| 46 | [02-product-requirements.md](02-product-requirements.md) | 4,8,11 | 统一导航与Quick Control |
| 47 | [02-product-requirements.md](02-product-requirements.md) | 2,7 | General/Technical等模式 |
| 48 | [12-ai-model-strategy.md](12-ai-model-strategy.md) | 2,7 | Models Manager全生命周期 |
| 49 | [12-ai-model-strategy.md](12-ai-model-strategy.md) | 7 | 硬件检测与推荐档 |
| 50 | [03-system-architecture.md](03-system-architecture.md) | 1 | monorepo目录和依赖方向 |
| 51 | [01-legacy-audit.md](01-legacy-audit.md) | 0 | 旧项目实证/分类/隔离测试 |
| 52 | [research-sources.md](research-sources.md) | 0,5,6,11 | 官方当前技术/日期/限制 |
| 53 | [ARCHITECTURE_DECISION_SUMMARY.md](ARCHITECTURE_DECISION_SUMMARY.md) | 0,1 | 10项ADR比较/风险/fallback |
| 54 | [17-roadmap.md](17-roadmap.md) | 0,13 | Phase0–13管理编号与Dependency DAG（Planning 1.1修订） |
| 55 | [ZCODE_EXECUTION_PLAN.md](ZCODE_EXECUTION_PLAN.md) | 0,13 | 逐阶段Entry/Exit Gate |
| 56 | [ZCODE_EXECUTION_PLAN.md](ZCODE_EXECUTION_PLAN.md) | 0,13 | 可执行输入/模块/测试/失败 |
| 57 | [ZCODE_EXECUTION_PLAN.md](ZCODE_EXECUTION_PLAN.md) | 0,13 | 持续修复与外部阻塞规则 |
| 58 | [00-project-charter.md](00-project-charter.md) | 0,12 | 不提前建账户/支付/云DB |
| 59 | [ZCODE_EXECUTION_PLAN.md](ZCODE_EXECUTION_PLAN.md) | 0,13 | Git安全/阶段commit/禁止push |
| 60 | [00-project-charter.md](00-project-charter.md) | 0 | 规划阶段范围与PoC隔离 |
| 61 | [PLANNING_CONSISTENCY_REVIEW.md](PLANNING_CONSISTENCY_REVIEW.md) | 0 | 要求文档清单及检查 |
| 62 | [ZCODE_EXECUTION_PLAN.md](ZCODE_EXECUTION_PLAN.md) | 0,13 | 完整开头说明与14阶段 |
| 63 | [ZCODE_EXECUTION_PLAN.md](ZCODE_EXECUTION_PLAN.md) | 13 | ZCode16项最终报告 |
| 64 | [00-project-charter.md](00-project-charter.md) | 0,13 | 正确/隐私/稳定质量优先级 |
| 65 | [15-testing-strategy.md](15-testing-strategy.md) | 3,5,6,8,9,10,13 | 最终行为验收与真实环境 |
| 66 | [02-product-requirements.md](02-product-requirements.md) | 3,5,6,9,10,11 | Supported/Partial/Unsupported |
| 67 | [PLANNING_CONSISTENCY_REVIEW.md](PLANNING_CONSISTENCY_REVIEW.md) | 0 | 决策摘要/文档/一致性修正 |
| 68 | [PLANNING_CONSISTENCY_REVIEW.md](PLANNING_CONSISTENCY_REVIEW.md) | 0 | 最终规划报告/精确verdict |
| 69 | [ZCODE_EXECUTION_PLAN.md](ZCODE_EXECUTION_PLAN.md) | 0,13 | 验证、测量、复用、不越界执行原则 |

规划外部限制有具体处置：Git初始化须明确同意（P0）；模型许可/质量/资源由相应Phase冻结；iOS SDK/真实设备/签名与商店审核按P11/P12外部Gate处理。不存在被遗漏后交给用户重新解释的模块。

## Planning 1.1 revision mapping

新请求以[原文](../research/evidence/planning-1.1-user-request.md)A–I为准；上表0–69保留原始需求覆盖，顺序措辞由本轮DAG要求更新。

| Revision | 规范文件 | 验收依据 |
|---|---|---|
| A | [章程](00-project-charter.md)、[ADR001](adr/ADR-001-monorepo.md)、[风险](18-risk-register.md)、[执行计划](ZCODE_EXECUTION_PLAN.md) | 消费已有明确init授权；仅路径/worktree/旧库/元数据异常暂停，不重复询问 |
| B | [路线图](17-roadmap.md)、[依赖数据](execution-dependencies.json)、[发布](19-release-strategy.md) | P8←P2+7A-Mobile；P11←P2+P3-DOM；P12/P13按平台 |
| C | [validator](../tools/validate_planning.py)、[用法](../research/README.md) | artifact-only无旧库PASS；workspace-full明确路径/env；缺路径BLOCKED_EXTERNAL_LEGACY_ROOT |
| D | [历史证据目录](../research/evidence/evidence-catalog-planning-1.0.json)、[validator](../tools/validate_planning.py) | 独占创建输出、时间戳及版本元数据、原证据hash不变 |
| E | [章程](00-project-charter.md)、[架构](03-system-architecture.md) | 用户→法律/安全/隐私→已验证平台事实→Core→ADR→计划→实现细节 |
| F | [iOS](11-ios-plan.md)、[ADR010](adr/ADR-010-ios-architecture.md)、[IPC ADR](adr/ADR-008-ipc.md) | Safari独立adapter/bridge/lifecycle/entitlement/storage，实际API在P11 SDK核验 |
| G | [测试](15-testing-strategy.md)、[发布](19-release-strategy.md) | 原质量/保护/隐私/设备/签名门槛不降；工程继续不是发布通过 |
| H | [回归测试](../tools/test_validate_planning.py) | 临时目录、正确/错误/缺失旧库、重复证据及各类损坏fixture |
| I | [一致性](PLANNING_CONSISTENCY_REVIEW.md)、[完成报告](PLANNING_COMPLETION_REPORT.md) | 新双模式证据+回归测试全通过后才READY |

## Planning 1.1.1 dependency correction

只覆盖本轮最终依赖修正；原0–69需求、1.1 A–I及全部质量/安全/release要求继续有效。

| Correction | 规范与验收 |
|---|---|
| DEP-1 | [路线图](17-roadmap.md)、[执行计划](ZCODE_EXECUTION_PLAN.md)、[DAG](execution-dependencies.json)：P4只要求P2+P3-DOM；P3-DOM包含DOM contract/renderer/TranslationSegment/CAS/revision/epoch，完整Chrome/Edge Gate独立 |
| DEP-2 | P6要求P4+P2与自己的ASR/VAD runtime/model/license、audio corpus；P5/P6平行，P5 overlay improvement仅可选复用 |
| DEP-3 | [回归](../tools/test_validate_planning.py) Case A–E：Web失败不阻塞P4；OCR失败不阻塞P6；ASR失败不阻塞P5；7D与Android设备外部阻塞不传播至无关移动工程 |
| DEP-4 | P12-Windows显式要求P5+P6，补回原由链条隐含的P5发布依赖；其余发布/加固Gate、质量标准及证据要求不变 |
