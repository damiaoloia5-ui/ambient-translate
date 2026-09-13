# Planning 1.1.1 Consistency Review

完成审查日期：2026-09-12；平台研究基线仍为2026-09-11，不把本轮文档修订当成新的SDK验证。对象为规划文档、10份ADR、Phase0–13与DAG、golden及校验工具。只判定是否可交接，不判定产品完成。

## A–I 执行安全审查

| 检查 | 结论与具体依据 |
|---|---|
| A Git既有授权 | 章程、ADR001、P0、路线图、风险与追踪一致：消费明确目录限定的最终ZCode授权，不重复询问。仅未知worktree、归属/路径不符、影响旧库或意外Git元数据暂停。无授权才询问；本轮未init。 |
| B 共享主干 | P0→P1→P2；P3-DOM先交付共享契约/renderer；P3-DOM分出P3 Chrome/Edge与P4 Windows；P4分出P5 Screen和P6 Subtitle，P6另要求P2与自己的runtime/model/license/audio corpus前置。管理编号不隐含前一Phase整体PASS。 |
| B P7拆分 | 7A共享管理/benchmark/profile、7B桌面工程质量、7C Firefox、7D真人发布质量分别记录scope。7D缺审阅者只阻断对应desktop release。7A-Mobile已验证共享子能力可先供移动使用。 |
| B Android | P8只依赖P2+7A-Mobile，然后P8→P9→P10消费工程输入。Firefox/Desktop盲评、Apple资源不成为Android工程屏障。OEM/人工/商店缺失保留相应Android Gate。 |
| B iOS | P11只依赖P2+P3-DOM，不依赖P10/Firefox；Mac/Xcode/iPhone/签名不足只阻塞Apple子Gate，不阻止其他平台发布准备。 |
| B 发布/加固 | 五个P12和P13平台分支独立，状态READY_TO_REVIEW/BLOCKED_EXTERNAL/NOT_READY；汇总报告总是生成，统一版本Aggregate Gate仅明确选择后计算。 |
| C 可移植 | artifact-only以脚本路径定位包，不读取旧库；workspace-full需参数或环境变量。无路径返回BLOCKED_EXTERNAL_LEGACY_ROOT；错误身份返回LEGACY_ROOT_INVALID，不批量误报源码缺失。 |
| D 历史证据 | 默认时间戳+唯一后缀；--output独占创建，已有文件拒绝写入。mode/cwd/路径摘要/timestamp/validator版本与hash/Git revision入证据。原Planning1.0的8份历史证据与修改前快照hash相同。 |
| E 规范权威 | User hard constraints → Legal / Security / Privacy boundaries → Verified platform capability facts → Core contracts → ADR → Execution Plan → Platform implementation details。数据契约不能覆盖password/secure、DRM、OS capture、consent、store、privacy与permission。 |
| F Safari | 只共享schema、DOM概念、Segment、Core WASM及Provider契约；独立Extension Adapter、Containing App / Native Handler Bridge、lifecycle、entitlement、App Group/Keychain。P11用当前Apple SDK验证API与availability。 |
| G 门槛保持 | 原Protection100%、Sensitive 0-egress、ProtectedSpan exact restore、stale rejection、secure/DRM/license HOLD、真机、性能、签名全部保留。15中量化指标段及10个功能Acceptance Gate与1.0文本相同；核心契约/质量/隐私/seed文件hash不变。 |
| H 负向回归 | 原20项覆盖临时副本、正确/错误/缺失旧库、两次运行、指定已有输出、旧证据损坏、Markdown/ADR/Phase/需求/UTF8 span/DAG/许可/来源/字幕破坏；故意损坏时必须FAIL；1.1.1增加A–E隔离及自身前置/release保持共7项。 |
| I 最终判定 | 以最终双模式校验、回归报告和[完成报告](PLANNING_COMPLETION_REPORT.md)为准；规划READY不代表产品release READY。 |

## 验证及可复现证据

[文档保真与门槛检查](../research/evidence/planning-consistency-audit-20260912T082305427008Z.json)记录12份核心/seed文件、量化质量段、10个功能Gate及8份历史输入的逐项比对。校验器检查14 Phase/182字段、10 ADR、70原需求+A–I、52 seed/26 spans、8字幕序列/11音频类别、42来源/35许可条目、16工程节点/5发布分支。

运行方式见[研究说明](../research/README.md)；完整原始报告在[证据目录](../research/evidence/)。新证据带validatorSha256，最终版本交付清单绑定当前文档、脚本和选定报告。旧delivery-manifest只描述Planning1.0，不拿它的旧文档hash误判1.1损坏。

审查依据包含文本与依赖数据检查及故意失败fixture；并未运行产品OCR/ASR/浏览器/移动采集，也未新核验Apple SDK。workspace-full只读核对旧库31文件、HEAD/status及历史3/3 TRX，未重跑旧.NET测试；NU1900/TLS漏洞查询仍未验证。

## 剩余外部 Gate 的精确作用域

- 7D：缺独立双语审阅者时对应桌面发布质量BLOCKED_EXTERNAL；工程7A/B/C和移动可继续，移动发布仍需自己的质量证据。
- Android：缺真实OEM、人工测试、商店身份/账号时对应Android Gate BLOCKED_EXTERNAL，不能以模拟器抵真机；不影响P11。
- Apple：Mac/Xcode执行节点、iPhone/iPad、SDK availability、签名/商店资源按Apple子Gate记录，缺失不影响已就绪其他分支。
- 签名、模型/测试音频确切许可、品牌/发行材料需要相应责任人及资源；未知许可HOLD，不等于已准入。

缺资源状态在对应任务开始时核实，未执行的产品工程仍为NOT_RUN/NOT_READY，不能把所有未开发项一概归为外部阻塞。共享Core安全失败仍沿受影响分支传播。规划阶段没有产品或发布Gate被免除。

## Planning 1.1.1 最终依赖回归

| Case | 条件（其余自身前置均PASS） | 工程进入结果 |
|---|---|---|
| A | P3-DOM PASS，完整P3 Chrome/Edge FAIL | P4 READY |
| B | P5 OCR Gate FAIL | P6 READY |
| C | P6 ASR Gate FAIL | P5 READY，不受影响 |
| D | P7D真人审阅BLOCKED_EXTERNAL | Android P8 / iOS P11 READY |
| E | Android真实设备Gate BLOCKED_EXTERNAL | iOS P11 READY，不受影响 |

[27项回归报告](../research/evidence/planning-validator-regression-20260912T083648971725Z.json)全部PASS，无跳过；额外反例确认P6缺P4/P2、ASR/VAD runtime/model/license或audio corpus时NOT_READY，Windows release缺P5或P6仍不能通过。A/B测试重新加入旧依赖时会重现阻塞。

[修改范围保真检查](../research/evidence/planning-1.1.1-dependency-correction-20260912T083925878635Z.json)确认产品需求、技术栈、模型策略、质量/性能/安全/许可/发布策略等范围外文件hash不变，14个Phase Acceptance Gate文本完全相同。JSON仅更正两条工程依赖、表达P6原有前置，并显式保留Windows release的P5依赖；其他发布Gate及证据要求不变。P5 overlay improvement仅可选复用，P6使用P4已验证的基础overlay。

工程READY仅为假设输入状态下的依赖判断，不代表实际产品功能通过，更不代替release READY_TO_REVIEW。Planning1.0/1.1历史证据和版本清单保留原字节，最终双模式校验另存时间戳证据。

## Verdict

**READY FOR ZCODE EXECUTION** — Planning 1.1.1，仅修正dependency，不进入正式产品开发。
