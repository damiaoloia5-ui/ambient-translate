现有 `ambient-translate` Planning 1.0 总体架构通过人工终审，但在正式交给 ZCode 前需要完成一次 **Planning 1.1 Execution-Safety Revision**。

不要重做产品架构，不要开始正式产品代码开发。保留当前 Rust Translation Core、TranslationSegment、Decision Engine、DOM/UIA/OCR/ASR、Provider、QualityGuard、Privacy 等核心设计。

本轮只修复以下执行级问题。

# A. 修正 Git 初始化阻塞

当前 `ZCODE_EXECUTION_PLAN.md`、ADR-001、roadmap 等把新项目 `git init` 设计成人工阻塞。

将规则调整为：

最终交给 ZCode 的执行授权中，如果用户明确写出：

“我授权 ZCode 仅在新建 `ambient-translate` 项目根目录执行 `git init`；不得修改、移动、reset、clean 旧 DeskTranslate 仓库；不得自动 push、force-push；重要 tag 仍需单独确认。”

则 Phase 0 不得再次询问 Git 初始化。

只有以下情况才暂停：

ambient-translate 实际位于已有未知 Git worktree 内；
目录归属和预期不一致；
初始化可能影响旧仓库；
发现用户未预期的已有 Git 元数据。

更新：

`docs/00-project-charter.md`
`docs/adr/ADR-001-monorepo.md`
`docs/17-roadmap.md`
`docs/18-risk-register.md`
`docs/ZCODE_EXECUTION_PLAN.md`
以及相关 requirement traceability。

# B. 将严格线性 Phase 改成 Dependency DAG

保留 Phase 0–13 编号作为项目管理编号，但禁止再规定“任意一个无关平台 BLOCKED_EXTERNAL 就阻止整个后续工程”。

定义共享主干和平台分支。

共享主干：

Phase 0
→ Phase 1
→ Phase 2

Web/Windows 路线：

Phase 2
→ Phase 3 Chrome/Edge

Phase 2/3
→ Phase 4 Windows Foundation
→ Phase 5 Windows Screen Translation
→ Phase 6 Windows Live Subtitle

Phase 7 中拆分逻辑 Gate：

7A Shared Model Manager / Benchmark Infrastructure / Runtime profiles

7B Desktop Translation Quality

7C Firefox

7D Human bilingual quality review / release-quality evidence

其中工程上可独立执行的 7A/7B/7C 不得因为 7D 缺真人审阅而停止。

缺真人审阅时：

`7D = BLOCKED_EXTERNAL`

但 Android/iOS 工程开发可以继续。

该阻塞只能阻止相应 Release Readiness，不得阻止没有技术依赖的代码实现。

Android：

Phase 8 依赖 Phase 2 + 移动 Core/Provider 所需的 7A 子能力，
不依赖 Firefox，
不依赖 Desktop 人工盲评。

Phase 8
→ Phase 9
→ Phase 10

Android 某个真实 OEM、商店账号或人工测试缺失时，只阻塞对应 Android Gate，不阻塞 iOS。

iOS：

Phase 11 依赖：

Phase 2 shared Core
+
Phase 3 可复用 DOM contract/renderer concepts

不得依赖 Phase 10 Android Subtitle PASS。

缺 Mac/Xcode/iPhone/签名时：

P11 对应真实 Apple 子 Gate `BLOCKED_EXTERNAL`，

但不得阻止已经通过的 Windows/Web/Android 分支继续发布准备。

Phase 12 改成 per-platform release gates：

P12-Windows
P12-ChromeEdge
P12-Firefox
P12-Android
P12-iOSSafari

每个平台独立得到：

READY_TO_REVIEW
BLOCKED_EXTERNAL
NOT_READY

只有用户明确选择“全平台统一版本”时，才另外计算 Cross-platform Aggregate Gate。

Phase 13 同样按平台完成 hardening，然后生成 aggregate report。

更新：

`docs/17-roadmap.md`
`docs/ZCODE_EXECUTION_PLAN.md`
`docs/requirements-traceability.md`
`docs/PLANNING_CONSISTENCY_REVIEW.md`
和受影响 ADR / release strategy。

# C. 修复 planning validator 可移植性

当前 `tools/validate_planning.py` 将旧项目绝对路径：

`D:\AIProjects\桌面实时翻译`

硬编码在脚本内，这是不可接受的。

修改成支持：

`--legacy-root <path>`

或环境变量：

`AMBIENT_TRANSLATE_LEGACY_ROOT`

并实现两种验证模式：

`artifact-only`

只验证规划包本身：

文档完整性
Markdown links
ADR结构
Phase结构
requirements mapping
golden seed
UTF-8 spans
subtitle sequences
license/research metadata
证据文件完整性/hash

不得因为旧 DeskTranslate 当前不在机器上而 FAIL。

`workspace-full`

在显式提供 legacy root 后额外验证：

legacy source hashes
legacy Git HEAD/status
legacy test evidence
legacy workspace unchanged

如果 workspace-full 没有 legacy root：

返回明确：

`BLOCKED_EXTERNAL_LEGACY_ROOT`

而不是产生几十个 Missing legacy source 并误判规划文档损坏。

# D. 禁止覆盖历史 Evidence

当前 validator 每次运行直接覆盖：

`research/evidence/planning-validation.json`

修改为 immutable evidence。

至少支持：

`--output <path>`

默认生成类似：

`research/evidence/planning-validation-artifact-<timestamp>.json`

或：

`planning-validation-workspace-<timestamp>.json`

原始 Codex Planning 1.0 PASS evidence 保留，不得被后续外部审计运行覆盖。

Evidence 必须记录：

mode
workingDirectory
legacyRoot（仅记录是否提供及安全化后的定位信息，不泄漏敏感路径时做相对/摘要处理）
timestamp
validatorVersion
git revision if available

# E. 修正 Project Authority Order

将项目章程中的规范优先级调整成：

User hard constraints
→ Legal / Security / Privacy boundaries
→ Verified platform capability facts
→ Core contracts
→ ADR
→ Execution Plan
→ Platform implementation details

任何 Data Contract 都不得覆盖：

password / secure field
DRM
OS capture policy
user consent
store policy
privacy restriction
platform permission model

同步更新 Architecture / Consistency Review 中对此顺序的描述。

# F. 明确 Safari messaging 边界

不要把 Safari 描述为直接复用 Chrome Native Messaging。

允许共享：

message schema
DOM adapter concepts
TranslationSegment
Core WASM logic
provider contract

但是 Safari 必须拥有独立：

Safari Extension Adapter
Containing App / Native Handler Bridge
lifecycle
entitlement
App Group / Keychain boundary

实际 API 名称和 availability 在 Phase 11 使用当前 Apple SDK 验证。

# G. 不降低现有质量与安全 Gate

不得因为上述 DAG 修改而降低：

Protection Accuracy
Sensitive 0-egress
ProtectedSpan exact restore
revision/epoch stale-response rejection
secure field rules
DRM restrictions
license HOLD
real-device requirements
performance evidence
release signing requirements

允许继续工程实现 ≠ 允许发布。

工程 Gate 与 Release Gate 必须清楚分开。

# H. Validator 回归测试

修改后至少验证：

Case 1：
规划包位于任意临时目录，
没有旧项目源码，
运行 artifact-only，
应 PASS。

Case 2：
提供正确 legacy root，
workspace-full，
应 PASS。

Case 3：
提供错误 legacy root，
workspace-full，
必须返回明确 legacy-root failure，
不能污染 Planning 1.0 evidence。

Case 4：
重复运行两次，
第一次 evidence 文件仍存在且内容不变。

Case 5：
Markdown/ADR/Phase/requirements/golden span 被故意破坏的临时 fixture，
validator 应 FAIL。

# I. 最终重新执行 Consistency Review

重点检查：

是否还存在无关 Phase 的错误串行依赖；

一个平台 BLOCKED_EXTERNAL 是否会错误阻断另一个平台；

真人质量审阅是否只阻断 release quality，而不是无关工程；

Git 初始化是否在已经存在用户授权时仍会重复询问；

validator 是否可以脱离原电脑路径运行；

历史 evidence 是否 immutable；

Safari 是否还错误套用 Chrome Native Messaging 模型。

完成后生成：

`Planning 1.1`

更新：

`PLANNING_CONSISTENCY_REVIEW.md`
`PLANNING_COMPLETION_REPORT.md`
`ZCODE_EXECUTION_PLAN.md`

最终 Verdict 只有在上述检查全部通过以后才允许：

`READY FOR ZCODE EXECUTION`

最后返回一个简洁的 revision report：

修改了哪些文件；
为什么改；
validator artifact-only 结果；
validator workspace-full 结果；
dependency DAG 摘要；
仍然存在的 BLOCKED_EXTERNAL 项；
Git 状态；
是否 READY FOR ZCODE EXECUTION。

不要开始正式产品功能开发。
