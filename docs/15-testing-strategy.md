# 15 — 测试与验收

本次只交付规划校验和原创seed；没有新产品测试已经通过的声明。旧项目3 tests的证据见审计。所有工程子Gate状态必须`PASS / FAIL / BLOCKED_EXTERNAL / NOT_RUN`；不允许SKIP算PASS。P12/P13按平台发布状态使用`READY_TO_REVIEW / BLOCKED_EXTERNAL / NOT_READY`，见[路线图](17-roadmap.md)；不降低下列量化阈值。

## 测试分层

| 层 | 验证行为 | 工具/执行期 |
|---|---|---|
| Contract | UTF8 offsets、schema、跨语言 roundtrip、版本拒绝 | Rust + JSON schema，Phase1 |
| Golden/Property | 该翻/不该翻、span、glossary、context/cache、Unicode、idempotence | cargo test / property tests，Phase1–2 |
| Provider | 真模型输出、tokenizer/语言token、placeholder恢复、失败与取消 | CLI fixtures，Phase2/5/6/7 |
| Browser | DOM identity/events/forms、React/Vue/Next hydration/virtualization、恢复、CSP | Playwright headed + Chrome/Edge实际扩展；Phase3 |
| Desktop | capture/UIA/overlay/IPC/stale session、DPI与多屏 | .NET tests +真实合成窗口/人工设备；Phase4–6 |
| Android | Reader bridge、permission revoke、FGS/projection、音频policy | Gradle tests/instrumented +双OEM真机；Phase8–10 |
| iOS | Swift绑定/Safari生命周期/Reader/capture availability | XCTest/XCUITest+Safari真机；Phase11 |
| Security | secrets不出网、DOM injection、model tamper、IPC非法请求 | 本地恶意fixtures/egress counters；贯穿 |
| Endurance | RAM/GDI/handles/热/电池、worker崩溃恢复 | benchmark runner，Phase7/13 |

## Golden corpus

本次 `tests/golden/segments.seed.jsonl` 是原创seed，每行包含id/category/rawText/sourceType/domHints、expectedAction（SHOULD_TRANSLATE/SHOULD_NOT_TRANSLATE/PARTIAL_TRANSLATE）、expectedSemanticType、expectedProtectedSpans（字节offset）、referenceTranslations、reason/provenance。翻译参考可以多种，不把唯一字面匹配当语言质量。

Phase1扩展至至少400个独立标注段，≥100个不该翻、≥100个混合内容，其余自然语言及安全边界。按document划分train/dev/test，冻结至少100段holdout；fixture与音频互不泄漏。包含article、technical docs、GitHub README、Stack Overflow式问答（原创）、API docs、code+prose、shell、URL、tables、forms、navigation、React/Vue SPA、Next streaming、dynamic/infinite/virtual scroll、math/LaTeX、academic/news/gaming/software UI、subtitle。分类和span单独标注，不用被测classifier生成真值。

`tests/golden/subtitle-sequences.json` 覆盖revision、否定、重排、迟到response、换源/取消；`tests/golden/corpus-manifest.json` 定义音频11类与资产授权要求。本次没有影视音频或真实录音。Phase6录制/选用可授权音频，至少每类10个片段、总≥60分钟，静音/噪声负样本另外≥10分钟。无需永久保存用户影视音频。

## 指标定义和硬 Gate

Translation Recall = 实际翻译的应翻自然语言span数 / 标注应翻span数；Translation Precision = 实际翻译中应翻span数 / 全部实际翻译span数。Protection Accuracy = 未被修改且恢复成功的保护span数 / 保护span总数，另报漏检span数与不该翻误改率，避免只统计已检测到的保护项。拒绝翻译不会提高Recall；所有零分母单列N/A，不假定100%。

Phase2冻结语料的设计目标：硬保护/恢复100%，敏感样本0 egress、0 persisted secret，Precision≥99%，Recall≥90%；都是有限测试集门槛，不承诺现实100%。Unicode/恶意placeholder/invalid geometry/property cases全通过。变更目标需新ADR与重新冻结benchmark，不能看结果后放宽。

语义质量：自动chrF/BLEU（版本/分词签名）、否定/数字/实体关系测试；至少100段技术/正文+50句字幕双语盲评，rubric为准确/完整/术语/自然度，各0–2；不可接受错误为否定反转、数量/名字关系改变、指令含义破坏。发布目标≥95%样本无不可接受错误且自然度≥1。人工语言评估需实际审阅者证据；单个LLM评分只作辅助，不替代最终质量Gate。尚无审阅者时保留质量Gate未通过，继续可独立工程验证。

## 端到端失败优先

用两个API假provider：一个正常、一个打乱ID/删除占位符/重复数字/迟到/超时。renderer必须只接受正确当前revision，失败显示原文。provider fake通过后必须真模型与真实browser/device通过；“测试mock翻成固定中文”不算离线产品可用。

DOM原文恢复只撤回扩展自己的write：加入页面更新/卸载/remount对照，不能要求旧快照覆盖新框架状态。没有console error不代表事件正确，检查点击次数/React state/表单输入/selection。Overlay不仅截图看位置，还测试下层button收到点击和焦点不变。

## 验证命令约定

Phase1建立 `tools/gate/run.ps1` 与跨平台runner：`-Phase N -Gate <nodeId> -Scope <platform/profile> -Profile local`。runner按[依赖数据](execution-dependencies.json)解析实际技术输入及scope，不用Phase整体状态替代子Gate；记录consumedArtifactIds、revision、engineeringStatus、releaseStatus与未过子Gate。调用真实底层命令并保存退出码，命令缺失不得PASS；外部资源不足只阻塞对应scope。Rust `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --locked`；JS `pnpm lint/typecheck/test/build` 与Playwright；.NET `dotnet format --verify-no-changes`、build/test；Android `./gradlew lint test assembleDebug connectedCheck`；Apple `xcodebuild build/test`。各项目生成时明确脚本，不在规划阶段伪称已有命令。

缺工具优先恢复到D盘临时环境；记录安装来源/版本，不跳过本应执行的真机/浏览器测试。失败先status/diff定位，小范围修复后重跑受影响Gate；不能更改测试预期去迁就错误输出。
