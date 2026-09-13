# ZCODE_EXECUTION_PLAN — Ambient Translate

版本 Planning 1.1.1；研究核查日2026-09-11。**这是从 Phase 0 到 Phase 13 的完整实现任务，不是当前产品已经完成。** ZCode读取本文件即可开始，不需要用户重述产品。所有引用文档在同一交付包。

## 产品目标

建设Web Translate、Global Screen Translation、Live Subtitle三个一级能力的同一个翻译系统。首发English→简体中文，协议BCP47支持未来任意受模型支持的语言对。理解内容再翻译：代码、命令、URL、标识符、版本/数字、公式完整保护，混合段翻译自然语言部分；上下文、三级术语、TM与QualityGuard统一。

## 架构原则与技术栈

Rust共享无平台IO的Translation Core；browser WASM、Windows C ABI、Android/Swift UniFFI同步facade。Windows WPF/.NET10 shell +用户级Rust broker +私有C++ inference worker；浏览器Chrome/Edge MV3+TS/Vite、DOM优先、native messaging companion；Firefox随后，Safari独立adapter。Android Kotlin/Compose/WebView；iOS SwiftUI/WKWebView/Safari。基础推理本地CPU先用CTranslate2 OPUS NMT，portable OCR用Paddle/ORT候选，ASR用真流式与Whisper基线比测；准确模型、版本与许可在相应Gate确定。

当前Android手机Play提交政策要求targetSdk≥36（2026-08-31起）；minSdk29是产品兼容基线，compileSdk≥targetSdk。P0锁工具版本，P12重查target要求、发行地区的开发者身份验证/App注册规则；来源与范围见[Android计划](10-android-plan.md)和[发布策略](19-release-strategy.md)。

Core拥有decision/context/glossary/quality/cache key/session合法性；platform仅采集、显示、储存/时钟/transport适配；provider不决定权限与是否替换。数据契约以[05](05-translation-segment-contract.md)为准，raw UTF8字节offset、session/documentEpoch/revision、geometry space不能省略。详见[03架构](03-system-architecture.md)、[ADR目录](adr/ADR-002-shared-core.md)。

## 目录

```text
ambient-translate/
  apps/{windows,android,ios}/
  extensions/browser-extension/
  core/{contracts,translation-core,bindings/{wasm,cabi,uniffi}}/
  engines/{translation,ocr,asr,vad}/
  runtime/{broker,native-host,worker,ipc}/
  adapters/{dom,windows-uia,windows-audio,android-accessibility,screen-capture,audio-capture}/
  renderers/{dom,windows-overlay,android-overlay,subtitle}/
  packages/{settings-schema,design-tokens}/
  models/{manifests,licenses}/
  tests/{golden,fixtures,integration,e2e,performance,privacy}/
  tools/{gate,benchmark,model-convert,release}/
  docs/adr/
  research/{evidence,legacy-validation,work}/
```

当前只有规划/seed/隔离旧测试证据，按阶段创建源码；研究副本NOT PRODUCTION CODE不得被产品import。旧项目位于D:\\AIProjects\\桌面实时翻译，保持原位reference。

## 禁止事项

不得覆盖/移动/删除旧项目，不得绕过DRM/secure fields/音频capture policy，不得默认读取屏幕/开启mic/保存音频截图，不得默认上传内容或以免费API自动fallback，不得将Key写配置/日志/页面。不得整体重写innerHTML破坏事件/表单，不得复制四套语义规则，不得下载未知许可权重进入产品。产品本地Gate不需要登录/支付/订阅/云DB/商业后端。未测性能不得作宣传。

## Git 规则

每阶段开始先git status --short --branch；有变动再git diff和git diff --staged并分类，保留用户原有stage状态，不自动备份提交不明/敏感/临时文件。本轮没有初始化Git。后续ZCode必须使用[章程初始化规则](00-project-charter.md)：最终授权中明确给出的新根目录git init许可持续有效，不得再次询问；仅未知worktree、目录归属不符、影响旧库或意外Git元数据时暂停。未授权才请求一次。授权范本如下：

> 我授权 ZCode 仅在新建 `ambient-translate` 项目根目录执行 `git init`；不得修改、移动、reset、clean 旧 DeskTranslate 仓库；不得自动 push、force-push；重要 tag 仍需单独确认。

干净HEAD就是回退点；不脏则无需备份commit。阶段稳定且验证通过后检查status/diff，只暂存本Phase文件，检查git diff --staged，创建清晰feat/fix/test/build/docs/chore本地commit。不得git add -A/覆盖现有stage/提交models/cache/env/未确认用户文件。每阶段记录hash与message。重要版本tag先询问；任何push/force-push/上传商店/部署均需用户明确授权，本计划不授予。

## 质量标准和证据

优先级Correctness > Privacy > Stability > Translation Quality > Latency > Resource Usage > UI Beauty。Protection Accuracy必须覆盖所有标注span，不能只统计检测出的span；硬保护与敏感0泄露为stop-ship。量化门槛、盲评及benchmark方法分别见[测试](15-testing-strategy.md)、[性能](16-performance-benchmarks.md)、[许可](13-license-matrix.md)。

每个Phase/子Gate生成唯一时间戳docs/evidence/phase-NN-SCOPE-TIMESTAMP-evidence.json，禁止覆盖历史证据，包含phase、scope、gitCommit、dirtyPaths、toolchain、modelDigests、commands[{command,exitCode,logPath}]、automated/manual/performance/security各分项、artifacts+sha256、risks、gateStatus、externalBlockers。工程状态只有PASS/FAIL/BLOCKED_EXTERNAL/NOT_RUN；P12/P13平台发布状态用READY_TO_REVIEW/BLOCKED_EXTERNAL/NOT_READY；UNKNOWN、stub、未安装测试工具不能算PASS。日志只记录合成/许可测试内容，真实用户文本不进入repo。

Gate runner必须按nodeId与scope消费实际已验证输入，记录consumedArtifactIds及revision、engineeringStatus、releaseStatus；不能把缺OEM或真人的Phase整体状态作为无关代码的前置。依赖JSON中的P8/P9等工程节点代表其已验证技术产物，真实设备/人工/签名子Gate仍在该平台required release清单中，见[测试命令约定](15-testing-strategy.md)。

## 执行状态机

先完成P0→P1→P2共享主干，再按[Dependency DAG](17-roadmap.md)选择就绪任务，可以串行调度分支，不按编号强制等待无关平台。P3-DOM是P3内可独立验收的共享DOM契约/renderer子成果；P7A-Mobile是7A内移动所需共享子能力。P8依赖P2+P7A-Mobile；P11依赖P2+P3-DOM。未通过的技术输入不得消费，但同Phase无关外部子Gate不会成为全局锁。

Phase失败：status/diff→定位→小范围修复→相关回归→受影响scope完整Gate。编译、依赖、测试、UI缺陷由ZCode持续解决。缺runtime/browser/SDK先修环境，临时工具/缓存优先D盘，不能静默降级验证。已明确的Git初始化授权不再请求；真正缺少的Apple设备/签名、Android OEM/商店、系统同意、必要人工质量审阅只暂停依赖它的子Gate。7D缺真人不阻塞7A/7B/7C或移动工程。准备具体包/界面/证据后再请求必要外部动作；无回复不是同意，可选BYOK缺Key继续本地profile。

工程子Gate状态与P12/P13的per-platform release状态分开记录，见[发布策略](19-release-strategy.md)。允许继续工程实现 ≠ 允许发布。保留所有未过Gate及对应scope，不能把前置Phase整体虚报PASS。聚合报告总是生成；Cross-platform Aggregate Gate只在用户明确选择全平台统一版本时计算。

首次检查和最后报告必须区分“计划可执行”“本地产品通过”“已签名”“已上架”。不可把后续正常benchmark任务当规划缺口，也不可把未做benchmark写成已经达标。

## Phase 0 — Repository / Legacy / Research Freeze

### Goal

把本规划转为可安全开发、可复现验证的工作起点；不提前实现产品功能。

### Prerequisites / Entry Conditions

读完本文件、README、用户AGENTS.md与项目内后续AGENTS.md。当前已知ambient-translate非Git仓库，DeskTranslate为独立main/b07a348；全部重新检查。

### Files / modules involved

README.md；docs/；docs/adr/；.gitignore；tools/gate/；research/evidence/；未来toolchain-lock与CI配置。

### Implementation tasks

- P0.1 检查真实根路径、父worktree及Git元数据，执行git status --short --branch。已有明确目录限定ZCode初始化授权则记录并直接使用，不得重复询问；只有未知worktree、归属/路径不符、影响旧库或意外元数据暂停。尚无授权才请求一次；本轮授权范本不是当前Codex初始化指令。已有改动先diff/staged并保护原状态。

- P0.2 重核旧仓库HEAD/status及源码hash，读取01-legacy-audit；旧源码只作reference。依据已存在或本次明确取得的初始化授权，新repo只在ambient-translate建立；不移动、复制进生产或提交旧repo改动。

- P0.3 固定目录蓝图、ADR及contract版本；建立toolchain-lock记录Rust stable及WASM target、Node活跃LTS/pnpm、CMake/MSVC、.NET10、候选SDK来源。当前只安装本阶段需要的工具；手机SDK在对应Phase安装，D盘优先。

- P0.4 核查动态官方政策/模型候选许可；记录source URL、checkedAt、version、risk、fallback。明确Mac/Apple signing、Android真机、商店账户与BYOK是后续外部资源，不阻塞当前本地工作。

- P0.5 生成tools/gate/run.ps1的规划/环境检查入口与docs/evidence/phase-00报告模板；命令不存在返回NOT_RUN/失败，禁止stub返回成功。将research隔离副本、cache、模型大文件、keys排除版本控制。

### Architecture rules

旧项目不可写；许可证未知不得加入release白名单；品牌研究不改变根目录。已明确的初始化授权持续有效，tag仍单独确认；不自动push/force-push。

### Tests

运行python tools/validate_planning.py --mode artifact-only校验规划包；旧库复核时运行workspace-full并显式传--legacy-root或环境变量，不能假定原电脑路径。两种模式输出新证据。工具链version与最小编译烟测记录stdout/exitCode。

### Manual tests

核对旧项目路径与所有source hashes；阅读03/04/12/13/15及本计划；检查用户改动分类和初始化许可记录。

### Performance tests

只记录环境及工具版本，不下载大模型或填造latency数字。

### Security checks

不读取用户旧App实际配置/凭据；检查计划暂存内容不含env、keys、node_modules、build和测试副本。

### Acceptance Gate / Exit Gate

规划验证0错误；旧库检查按workspace-full提供的明确根目录核对，缺路径为BLOCKED_EXTERNAL_LEGACY_ROOT；已消费有效初始化授权且目录安全、新Git初始化成功，或尚缺授权时P0该子Gate BLOCKED_EXTERNAL(init consent)。既有授权不能再次形成同意阻塞。真实验证入口与版本锁策略齐备才P0 PASS。

### Failure handling / Fallback

图MCP不可用按规则文件回退；缺工具修环境；TLS问题查证书/网络不禁校验。授权已有则不重复请求；只有目录/worktree/元数据/旧库边界异常暂停初始化。缺legacy root只请求精确位置，不把文档判损坏。

### Deliverables / Artifacts

phase-00-evidence.json、toolchain inventory、许可/风险差异、初始化许可记录、本地docs基线commit（仅在Git已获准后）。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 1 — Architecture / Contracts / Golden Corpus

### Goal

以可编译最小骨架证明同一Core能够被native与browser使用，建立独立真值。

### Prerequisites / Entry Conditions

P0 PASS；拥有新repo可回退HEAD与明确目录边界。

### Files / modules involved

core/contracts/*.schema.json；core/translation-core/；core/bindings/{wasm,cabi,uniffi}；tests/golden/；packages/settings-schema/；Cargo.toml、rust-toolchain.toml、pnpm-workspace.yaml、lockfiles。

### Implementation tasks

- P1.1 输入05-contract规范，实现不可变TranslationSegment、ProtectedSpan、Geometry、ProviderCapabilities、Request/Response/RenderPlan及typed errors，JSON Schema验证严格UTF8字节边界/长度/ID/major版本。

- P1.2 创建纯Rust Core API analyze/prepare/accept的最小无业务骨架和同步bindings；WASM/CABI smoke roundtrip。CABI显式alloc/free，禁止FFI panic跨边界；UniFFI仅同步facade，不提前写手机UI。

- P1.3 以原创seed为基础扩成≥400标注段，≥100应保留、≥100混合段；document级holdout≥100。独立标注预期span与semantic，不调用被测引擎产真值。

- P1.4 建立虚拟时钟/ID generator、session epoch、geometry transform property fixtures；建立read-only旧会话取消/失败重试/释放资源等价回归。

- P1.5 建立CI和gate runner：Rust fmt/clippy/test、JS lint/typecheck/test/build、schema/golden校验；每条失败真实传播exitCode，依赖方向自动检查core不import平台/engines。

### Architecture rules

本阶段不接云/真实capture。JSON Schema与语言类型都从单一规范生成或对照验证；不能四端各自解释offset。

### Tests

native与WASM在同语料上roundtrip一致；emoji/组合字符/CRLF/RTL/超长/非法UTF8/重叠span/未知schema负测；CABI memory ownership与panic边界测试；schema生成无漂移。

### Manual tests

逐类检查标注及holdout隔离；抽查至少40段特别是命令/URL/公式/敏感负样本。

### Performance tests

记录WASM包尺寸与1000段contract parse/serialize时间，不加载模型；确保有界解析不会随恶意长度分配无界内存。

### Security checks

检查metadata可携带字段、原文上限/消息上限、没有secrets/媒体fixture来自用户；新依赖LICENSE证据与lockfile。

### Acceptance Gate / Exit Gate

所有已建立命令PASS；native/WASM同样本一致率100%；400段分类数量/holdout条件满足；无无界/不合法span可进入Core；依赖方向检查0违规。

### Failure handling / Fallback

绑定失败先缩窄同步JSON facade，修内存/字符边界；标注冲突由明确reason修正，不把classifier结果改为真值；未过Gate不进入P2。

### Deliverables / Artifacts

contract v1 schema、可编译Core/bindings、原创标注语料与provenance、真实CI/gate日志、phase-01证据、本地阶段commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 2 — Translation Core / Offline Provider Baseline

### Goal

实现同一语义Core与真实本地CPU翻译闭环，为浏览器提供可用worker，避免P3依赖尚不存在的P4 UI。

### Prerequisites / Entry Conditions

P1 PASS；OPUS-MT确切权重、tokenizer和CT2/SentencePiece许可完成本次artifact核验。

### Files / modules involved

core/translation-core/src/{decision,context,glossary,memory,quality,sensitive,session}；engines/translation/ct2/；runtime/{worker,broker,ipc}/；models/manifests/；tools/model-convert/；tests/integration/。

### Implementation tasks

- P2.1 实现敏感预过滤、normalizationMap、语言候选、DOM+parser保护、正交semantic与TRANSLATE/PARTIAL/KEEP/DEFER/BLOCK；不调用LLM做全节点分类。

- P2.2 实现context按article/section/list/table/dialog/speaker分组与budget，三级glossary规则/冲突/regex限制；immutable snapshot版本进入请求和cache key。

- P2.3 实现protected token化、响应ID映射、精确恢复、QualityGuard及CAS RenderPlan；实现pending state/deadline/cancel；旧epoch响应不得缓存。

- P2.4 实现RAM LRU与opt-in native持久TM存储接口，key按05规范，持久value加密/OS vault接口可fake，default不落盘；补clear/TTL/版本失效。

- P2.5 先实现最小model installer/importer：显示大小/许可、exact revision及SHA256、验证后原子可用；下载用户同意范围内的小型baseline。建立CT2 CPU worker与SentencePiece语言token正确性验证，Python转换仅tools环境。

- P2.6 用headless Rust broker/CLI把真实source→Core→本地NMT→guard→RenderPlan打通；framed worker私有channel、能力查询、超时/崩溃重启/熔断；当前无WPF依赖。

### Architecture rules

provider只见prepared最小文本与允许context，EXACT恢复表留本地Core；source/target不是硬编码英语。model安装缺失不能fallback MyMemory。

### Tests

400段决策/保护、same-text不同glossary/context/target/model cache miss、glossary热更新、重复/缺token、乱序batch、非简体目标与unsupportedLanguage；真实模型至少20段完整翻译离线smoke并评估否定/数字，不用mock代替。

### Manual tests

断网后CLI翻译合成技术段落，人工核对代码/数字/命令、简体输出与原文fallback；检查第一次模型准备和缺模型提示。

### Performance tests

建立256-token CPU warm/cold latency/RAM基线，记录未达实验预算原因；1000重复段只有首次实际provider调用；并发/队列上限与取消生效。

### Security checks

fake egress证明offline 0调用，sensitive输入/context/TM/log 0泄露；模型篡改/非法archive路径/oversize/remote code拒绝。

### Acceptance Gate / Exit Gate

P1全通过且Protection100%、Precision≥99%、Recall≥90%冻结golden，敏感负样本0egress/持久泄露；真实CPU本地模型能完成CLI闭环、20段关键语义smoke无否定/数量严重错误；worker崩溃不破坏state。性能如实记录，最终公开profile由P7冻结。

### Failure handling / Fallback

tokenizer/目标tag/placeholder失败先修adapter；NMT不能保token时safe subspan但不算完整mixed质量成功；若baseline严重错误换许可明确候选并重测。任何硬保护/隐私FAIL阻断P3。

### Deliverables / Artifacts

共享Core完整基本pipeline、CPU broker/worker、最小model installer、真实离线输出/指标、phase-02证据与本地commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 3 — Chrome / Edge DOM Translation

### Goal

交付在真实Chrome与Edge运行的DOM翻译，复用P2本地模型与WASM语义。

### Prerequisites / Entry Conditions

P2 PASS，本地worker已可用；Chrome/Edge测试环境可运行。

### Files / modules involved

extensions/browser-extension/src/{content,background,popup,settings,browser-adapter}；adapters/dom/；renderers/dom/；runtime/native-host/；tests/{fixtures,e2e}/web/。

### Implementation tasks

- P3.1 创建MV3 manifest与最小popup/settings；optional host permissions与站点启用；WASM随包加载，nativeMessaging sender校验。安装本地host连接P2 broker，不依赖P4 shell。

- P3.2 实现Scanner/Analyzer/ViewportScheduler P0/P1/P2、context segment batching和有界队列。提取正文/标题/nav/button/table/list/tooltip/placeholder/aria/link文本，保护editable与code family。

- P3.3 实现transaction ledger、Text.data compare-and-swap、Original/Translated/Bilingual；inline token无法安全对齐则side panel，不能重建innerHTML或移动事件节点。

- P3.4 实现mutation dirty subtree合并、自写过滤、route epoch、hydration稳定/冲突退避、virtual node recycling、open ShadowRoot独立observer、iframe per-origin能力。

- P3.5 worker/background重启恢复只依赖当前document状态摘要；私密模式RAM-only、断连原文可恢复、tab关闭清队列；加入可观测counter而不记录正文。

- P3.6 将共享DOM contract/renderer/schema及CAS/epoch/revision测试单独验收为P3-DOM并记录commit；iOS只消费这部分，不等待Chrome/Edge商店或桌面真人审阅。P3整体真实浏览器Gate仍全部保留。

### Architecture rules

DOM只负责提取/渲染，语义仍Core；翻译返回前页面更新则丢弃response；不使用MAIN world hook或浏览器调试端口获取特权。

### Tests

至少24本地fixture分别在Chrome+Edge真实扩展加载：click listeners/state、表单value/caret/selection、code/URL/公式hash、动态新段、SPA旧响应、same/cross-origin iframe拒绝、ShadowRoot/closed unsupported、原文精确撤销自写；全部无pageerror。

### Manual tests

至少5个公共授权页面live浏览（技术文档/代码托管/新闻/问答/动态页），逐一切三种模式、滚动和交互，记录浏览器版本与脱敏截图；确认companion未安装时提示准确。

### Performance tests

50,000字段首视口优先；记录scan p95/long tasks、增量20updates/s、heap与provider调用；P2远处内容0自动翻译，稳定页面无重复调用。

### Security checks

恶意HTML/provider response/伪造native message/无host权限/敏感fields fixture；离线翻译无外传，网页自身联网单独归因。

### Acceptance Gate / Exit Gate

Chrome和Edge均build/自动测试/live smoke PASS；硬保护100%，Original撤销扩展写入且不覆盖页面新状态；事件/表单未损坏；有真实本地模型译文；动态增量与权限拒绝正确。

### Failure handling / Fallback

framework冲突先限制节点写入、增加fixture并side panel；不能弱化事件断言或只跑chromium mock。浏览器缺失修环境；无法控制真实浏览器则Gate NOT_RUN而非PASS。

### Deliverables / Artifacts

可加载MV3包、native host开发安装说明、golden与浏览器报告、兼容性清单、phase-03证据与commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 4 — Windows Application Foundation

### Goal

为已有本地Core/worker提供可用Windows原生控制面与可靠进程管理。

### Prerequisites / Entry Conditions

P2 PASS + P3-DOM PASS；P3-DOM提供共享DOM contract/renderer/TranslationSegment/CAS/revision/epoch稳定成果。完整P3 Chrome/Edge Gate即使FAIL也不阻塞P4。WPF .NET10 SDK/runtime与MSVC/native prerequisites仍须精确安装并锁版。

### Files / modules involved

apps/windows/；runtime/broker/；runtime/ipc/；renderers/windows-overlay/；packages/settings-schema/；tests/integration/windows/。

### Implementation tasks

- P4.1 建立WPF Home/Web/Screen/Subtitle/History/Glossary/Models/Settings/Diagnostics导航和Quick Control最小行为；设计tokens统一，不做与核心无关视觉扩张。

- P4.2 接入用户级named pipe、capability handshake、settings schema与OS vault；broker唯一state owner，UI仅状态投影。单实例/托盘/显式开机自启，热键冲突/释放可观察。

- P4.3 独立native HWND overlay骨架与控制bar，实现no-activate/click-through/topmost、DPI transform；本阶段用synthetic RenderPlan。

- P4.4 建立worker生命周期、crash/restart/circuit breaker、取消与超时、UI退出释放；不让同步FFI/推理阻塞Dispatcher。

- P4.5 将P2最小模型安装与当前状态纳入Models入口；无模型、unsupported、privacy denied等typed error映射可理解文案。

### Architecture rules

Windows UI不可重新实现决策；不使用旧明文AppConfig设计；默认不管理员、不注册无关系统项。

### Tests

dotnet format/build/test与native/core全Gate；named pipe非法用户/session/major版本、worker crash/cancel、settings迁移、hotkey parse/conflict/dispose、overlay controls释放。

### Manual tests

启动退出/托盘/快捷开关/缺模型/断worker；实际点击overlay下方合成button，焦点与输入正确；检验100/150/200%DPI移动与副屏负坐标。

### Performance tests

shell冷启动/idle RSS、100次open/close后handles/GDI、UI交互期间推理负载不卡顿；日志分stage保存。

### Security checks

OS vault无明文key、pipe ACL当前用户、不能页面指定worker路径；诊断默认无source content；auto-start仅用户显式设置。

### Acceptance Gate / Exit Gate

WPF可构建运行；broker协议真实连通；worker被kill后shell可恢复且无旧译文；overlay不抢焦点并透传点击；设置/退出资源测试PASS，未进行真实屏幕采集时不声称P5已完成。

### Failure handling / Fallback

先status/diff定位IPC/UI线程问题，修窄bridge；overlay兼容失败保side panel并保持overlay子Gate失败，不整架构换壳。

### Deliverables / Artifacts

Windows原生基础App、状态/错误/隐私UI、IPC与overlay验证、phase-04报告与commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 5 — Windows UIA / OCR / Tracking Overlay

### Goal

实现DOM/UIA优先、合法OCR fallback、位置稳定且不遮挡交互的全局翻译。

### Prerequisites / Entry Conditions

P4 PASS；P5所选portable OCR det/rec/dict及runtime exact license准入；用户选择测试窗口。P5与P6为平行Windows能力，P6的ASR/VAD/audio capture失败不阻塞P5。

### Files / modules involved

adapters/windows-uia/；adapters/screen-capture/；engines/ocr/{windows,paddle-ort}/；renderers/windows-overlay/；tests/fixtures/windows/；tools/benchmark/ocr/。

### Implementation tasks

- P5.1 UIA MTA隔离worker只读取TextPattern/非editable ValuePattern/Name及control role/bounds；CacheRequest、事件debounce、遍历上限/deadline；IsPassword/sensitive先过滤。

- P5.2 与browser authorized session映射优先DOM，UIA已覆盖区域不OCR；UNREADABLE_NON_SENSITIVE才可进入用户选择的capture。实现Windows.Graphics.Capture与受限GDI fallback。

- P5.3 实现frame/tile diff、stable/dirty region合并、低频校验、text track/geometry分离、self-overlay exclusion；位移更新框不重翻，不能用hash漏掉稳定区域的新文本。

- P5.4 OcrProvider运行v6 tiny/small与v5 mobile、OS旧OCR/NPU可用路径，统一polygon/confidence/null与crop/scale映射；真实screen corpus测量选默认候选。

- P5.5 绑定target window移动/resize/minimize/monitor/DPI/lock生命周期；策略选择visual replacement/bubble/side panel，禁写目标UIA控件值。

### Architecture rules

安全/权限拒绝不可触发OCR绕过；没有通用portable OCR不得用必装OS英语包掩盖；不给游戏/独占全屏万能承诺。

### Tests

自有Win32/WinForms/WPF/WinUI/Electron fixture可读性；UIA timeout、敏感mask、空/黑图；8–24px文字、暗色/混排/多DPI/4K；旧frame/相同文字新位置/overlay自反馈/失去目标window。

### Manual tests

合成App真实UIA与OCR各一路，用不同DPI双屏移动/缩放100次；下层button点击、focus、关键UI避让；锁屏/最小化立即消隐。

### Performance tests

1080p ROI/4K分层OCR全链路p95、CPU/RSS、10分钟静止无重复translate、30分钟frame+overlay稳定；记录portable vs OS真实对比。

### Security checks

password/secure window capture禁止、只选目标窗口、截图不落盘；检查OS捕获排除实际有效，失效时side panel。

### Acceptance Gate / Exit Gate

UIA可读取样本OCR调用为0；普通不可读非敏感样本portable OCR真实输出且代码保护成功；geometry更新无旧位置残留；敏感样本0provider；多DPI/点击透传/原图不持久测试PASS；OCR性能/质量分层报告齐全。

### Failure handling / Fallback

小字失败先检查scale/preprocess/det/rec，换已许可候选并重测；self-feedback改捕获策略或side panel；不得降低敏感/定位Gate继续字幕阶段。

### Deliverables / Artifacts

Windows screen translate真实闭环、OCR候选报告、compatibility matrix、phase-05证据与commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 6 — Windows Live Subtitle

### Goal

使用户选择的合法音源经过本地ASR与Translation Core产生可修订、稳定字幕。

### Prerequisites / Entry Conditions

P4 PASS + P2 Core PASS；ASR/VAD runtime/model/license prerequisites与audio corpus prerequisites必须满足（CPU验证环境、确切许可、合成/授权音频均保留）。P6不依赖P5 OCR/UIA/tracking/portable OCR license/screen-capture整体Gate，其失败不得阻止P6开发。可复用已验证的P5 overlay improvement；未具备时使用P4已验收overlay，不形成P5前置。

### Files / modules involved

adapters/windows-audio/；engines/asr/{sherpa,whisper,nemotron}/；engines/vad/silero/；renderers/subtitle/；tests/golden/audio/；tests/integration/subtitle/。

### Implementation tasks

- P6.1 实现WASAPI endpoint与process tree loopback capability probe、音源选择/停止/microphone独立同意；保存source与sample clock，NO_AUDIO_OR_UNKNOWN状态与明确保护错误分开。

- P6.2 bounded PCM ring/binary channel、resample、VAD、discontinuity、device change；原音频不落盘；不同源不得共用context。

- P6.3 对真流式Zipformer/Nemotron与Whisper turbo+faster-whisper/whisper.cpp实际比测，先完成至少一个可商用许可明确CPU组合；未清权候选排除而不伪造支持。

- P6.4 实现PARTIAL/FINAL source machine、FAST/REFINED translation machine、revision/deadline/LCP stability、flicker control、negation修订、finalization/rollback；不冻结错误中文词序。

- P6.5 最近8句/30s/1024tokens context，显示≤2行、语义分句、手动位置/字号/原文；overload暂停refine/降低预取并显式gap，不丢句冒充实时。

### Architecture rules

不安装抓流/DRM hook；切到system/mic要用户明确选择。ASR finalize与translation refine不同状态；旧partial不能覆盖FINAL。

### Tests

11类≥60min合法语料与≥10min静音噪声；WER/否定/数字/实体、迟到/乱序/重复/截断、stop/restart、ring overflow、设备切换；字幕sequence golden全部通过。

### Manual tests

两个合成音源同时播放，选择其中一个进程树验证另一源不混入；系统通知混入风险在endpoint模式清楚展示；mic授权/关闭；目标播放拒绝capture时不越权。

### Performance tests

speech onset→partial、句末→ASR final/中文稳定、RTF、修订字符/秒、CPU/GPU/RAM/VRAM；30分钟后台稳定；CPU RTF<1必要。

### Security checks

内存PCM退出释放、默认无WAV、日志无音频/文本；授权停止后2s内不再消费音频，过时结果不能显示。

### Acceptance Gate / Exit Gate

至少一个真实本地CPU ASR+翻译+overlay闭环；状态/保护/隐私测试100%通过；源选择隔离正确；RTF<1；WER/latency/幻觉/重复/漏句报告非空且真实，1–2s中文仍按实测profile说明。

### Failure handling / Fallback

积压先定位VAD/ASR/翻译，选择更小已许可模型；无法达到实时则P6 FAIL，不能把文件转录叫实时。普通工程错误自动修，真实权限弹窗请求用户操作后再测。

### Deliverables / Artifacts

Windows live subtitle、模型对照/音频provenance/性能报告、phase-06证据与commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 7 — Quality / Performance / Model Management / Firefox

### Goal

分别完成7A共享模型管理/benchmark/runtime profiles、7B桌面工程质量、7C Firefox、7D真人双语发布质量；每个scope独立状态。

### Prerequisites / Entry Conditions

按子Gate进入：7A-Mobile依赖P2；7A完整共享管理/benchmark/profile依赖P2+7A-Mobile；7B依赖适用7A profile和已实现被测功能（Web=P3，Windows screen/subtitle=P5/P6）；7C依赖P3；7D依赖相应平台7B质量profile。7A/7B/7C不依赖真人7D，缺可选cloud Key保持本地。

### Files / modules involved

engines/translation/{llama,ort-mobile,cloud}/；models/{manifests,licenses}/；apps/windows/Models；core/glossary与memory对应模块；extensions/browser-extension/browser-adapter/firefox；tools/benchmark/；docs/evidence/。

### Implementation tasks

- P7.1 [7B工程 / 7D发布评审] 同一holdout比较OPUS、MADLAD、Qwen、TranslateGemma（后者许可先审），technical/article/subtitle分层；工程产出候选译文/冻结rubric；7D由真人完成≥100段+50句双语盲评，机器指标只是辅助。无真人仅7D=BLOCKED_EXTERNAL，不停止7B工程。

- P7.2 [7A/7B] 冻结CPU/GPU Lite/Balanced/Quality profile、正式KPI与model manifest；质量→隐私→稳定→延迟排序。调度共享memory/GPU预算，字幕抢占P1/P2预取。

- P7.3 [7A] 完整Models Manager download/update/delete/storage/hardware recommendation/licenses/offline import；atomic换版/rollback、损坏/quarantine、资源不足预检。日志/diagnostics仅code/耗时。

- P7.4 [7B] 完成TM/History分别opt-in、clear/TTL/加密key、glossary导入导出/冲突预览；用跨目标/模式/provider/context key回归验证不串译。

- P7.5 [7C] 实现Firefox adapter，manifest/background/native host权限按当前Firefox检查；共享所有DOM/golden测试。Standalone browser local inference在独立spike验证，未过不影响已通过companion，但不能宣传其可用。

- P7.6 可选BYOK provider实现前审地域/留存条款与endpoint；显式consent+sensitive Gate+budget；缺Key保local模式。

- P7.7 [7A-Mobile] 提前交付共享manifest/license/hash、原子安装/回滚、provider capability/profile与benchmark数据schema，单独测试/证据/commit。P8可消费其PASS，不等待完整桌面Models UI、Firefox或7D。移动模型转换与真机测量仍由P8完成。

### Architecture rules

不为了新model改Core schema私有分支；未知license不得默认下载；性能目标不通过事后放宽统计口径“通过”。

### Tests

按7A/7B/7C分别重跑本次变更所影响的已实现scope；共享Core回归覆盖所有受影响绑定，但无关外部子Gate不成为工程屏障。模型更新前后golden/量化漂移/质量；下载断点/损坏/磁盘满/回滚；Firefox真实扩展；cloud fake/proxy敏感0egress、撤销consent、429/费用限额。

### Manual tests

盲评者实际填写rubric（无真人则质量release子Gate BLOCKED_EXTERNAL）；Firefox live页面三模式；普通用户Models选包/离线导入/clear路径。

### Performance tests

按16规范5cold/30warm、50k文档+屏幕+字幕同时负载、2小时内存/显存稳定；GPU unavailable/OOM退CPU；手机模型仅提前转换smoke不宣称真机达标。

### Security checks

SBOM/license模型候选转APPROVED需具体artifact证据；下载archive穿越/签名/重定向、TM加密与清除、无遥测默认。

### Acceptance Gate / Exit Gate

7A-Mobile按P7.7共享能力独立PASS；7A按模型管理/回滚/benchmark/profile工程证据逐scope判定；7B必须有适用真实模型与功能KPI、Protection100%/敏感0泄露等工程结果；7C必须有Firefox真实Gate；7D按平台profile完成人工评审并满足原15/16数值门槛才PASS，无真人为BLOCKED_EXTERNAL。不得用7A/B/C PASS冒充7D或P7整体完成。7D未过只阻断对应桌面Release Readiness，不阻断Android/iOS工程；移动发布仍需自己的真人质量证据。

### Failure handling / Fallback

针对错误分层修context/术语/模型转换，重新同holdout验证；不要循环调holdout标签；license不明可选模型移出白名单。人工评分/资源缺失单列外部gate，继续已可独立验证的安全加固。

### Deliverables / Artifacts

7A-Mobile/7A/7B/7C/7D分别带scope及revision的证据、已准入model manifests、benchmark/quality report、Firefox包、阶段commit；人工缺失保留BLOCKED_EXTERNAL，不称桌面已可发布。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 8 — Android Reader

### Goal

首先在手机实现高质量、可本地运行的网页阅读翻译，并验证共享Core复用。

### Prerequisites / Entry Conditions

P2 + P7A-Mobile共享子能力PASS：manifest/license/hash、原子安装/回滚、provider capability/profile与benchmark schema已验证。不依赖P7整体、Firefox或Desktop人工盲评。Android SDK/NDK/Compose按需锁版，缺真实设备只标记相应设备子Gate，编译/契约工作仍可开展。

### Files / modules involved

apps/android/reader/；core/bindings/uniffi/；engines/translation/ort-mobile/；adapters/dom/；renderers/dom/；tests/e2e/android-reader/。

### Implementation tasks

- P8.1 Compose导航/分享URL/粘贴URL/WebView Reader，HTTP(S)校验、独立cookies、back/forward、来源状态和模型设置。

- P8.2 绑定Rust Core与共享DOM JS；origin/document nonce桥接、限方法/长度；navigation撤销会话；禁止页面获得文件/secret/permission能力。

- P8.3 从已许可NMT导出ORT Mobile encoder/decoder与SentencePiece，验证tokenizer及简体tag；CPU arm64基线，不依赖desktop daemon或API Key。

- P8.4 移动最小模型管理/离线包导入/取消/内存预算；页面暂停/退出及时取消；设置schema/术语/质量与桌面一致。

### Architecture rules

Reader不要求Accessibility/MediaProjection/microphone；不得因为将来Global需要就首次启动捆绑敏感权限。

### Tests

Gradle lint/test/assembleDebug/connectedCheck；Rust native/Kotlin与desktop相同golden；URL scheme/SSL/redirect/frame bridge attack；dynamic/three-mode恢复；process recreate。

### Manual tests

真机分享/粘贴网站、登录自有测试站、返回、旋转、离线缓存合成页翻译；原文与代码保护、模型首次安装；不访问用户其他app内容。

### Performance tests

移动CPU翻译latency/peakRSS/20min Reader电量差与thermal；WebView scrolling jank/长文viewport priority。

### Security checks

无多余sensitive permissions，secret不经bridge，cookies不向desktop/cloud同步；private browsing/RAM策略与clear有效。

### Acceptance Gate / Exit Gate

真机Reader真实本地翻译成功、Core golden跨端一致100%、DOM/bridge/权限/状态恢复测试PASS；没有API Key/desktop服务仍可用；资源测量记录且无持续OOM。

### Failure handling / Fallback

mobile模型导出先核tokenizer/opset/decoder，换小已许可模型；bridge问题关闭特权通道保原文，修后重测；不能以云API替代本地Gate。

缺真实OEM、商店账号或人工测试，标明具体Android子Gate=BLOCKED_EXTERNAL；已通过的工程输入仍可被本分支后续任务消费，iOS不依赖这些Gate。Android发布时不得免除缺失的真机/质量/性能/政策证据。

### Deliverables / Artifacts

Android Reader debug包、mobile model manifest、真机与instrumentation报告、phase-08证据与commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 9 — Android Global Translation

### Goal

在用户显式授权下读取可访问文本，并对合法不可读区域提供OCR与可关闭显示。

### Prerequisites / Entry Conditions

P8所消费的Core/Reader工程输入PASS；P8未通过的设备/人工子Gate保留在Android发布清单。两台不同OEM设备用于必需真机验收；理解并记录Play Accessibility政策，缺资源不影响iOS分支。

### Files / modules involved

apps/android/global/；adapters/android-accessibility/；adapters/screen-capture/android/；renderers/android-overlay/；engines/ocr/paddle-ort/；tests/fixtures/android/。

### Implementation tasks

- P9.1 prominent disclosure与独立用户同意、系统Accessibility启用流程；isAccessibilityTool按真实用途填写；app allowlist、只读node/window采集、敏感过滤。

- P9.2 Accessibility events增量跟踪/recycled node generation、source app/window bounds、Core segment一致；服务停用立即停止/移除overlay。

- P9.3 MediaProjection fallback：14+单app picker、29兼容全屏明示、每session token、FGS type/permission、onStop、VirtualDisplay/ImageReader生命周期。

- P9.4 接移动portable OCR与dirty regions/geometry；portrait/landscape、多窗口/缩放映射；SYSTEM_ALERT_WINDOW需要时独立授权，没有则应用内结果。

- P9.5 Play声明、录制合成流程演示与Reader-only构建变体；不进行自动点击/权限启用。

### Architecture rules

FLAG_SECURE/password/工作配置限制不能通过OCR绕过；用户不授权是正常关闭状态，不反复弹窗诱导。

### Tests

instrumented service/window fixtures、sensitive controls、失效token/new session、onStop/lock/process kill、旋转/resize、editable跳过、单app外部区域不得读取。

### Manual tests

双OEM在真实设置开启/关闭服务和projection；系统状态提示可见、停止按钮有效；保护测试App呈现正确unsupported状态；Reader-only无敏感权限。

### Performance tests

30min全局翻译CPU/RSS、电量/thermal、静态页面降频、scroll dirty区域；发现severe thermal停止/降级行为。

### Security checks

disclosure准确、无隐式收集/保存，only allowlist，0secret provider/TM/log；不声明虚假无障碍用途。

### Acceptance Gate / Exit Gate

双OEM真实可访问文本与合法OCR各闭环成功；停止/锁屏/撤权2s内取消并清队列；安全窗口无泄露；移动Core语义一致；政策材料齐全（商店实际approval在P12单独）。

### Failure handling / Fallback

OEM缺能力标device-specific unsupported，修可支持分支；Play政策不接受则Reader-only发布候选，Global内测不能绕过同意规则。

缺真实OEM、商店账号或人工测试，标明具体Android子Gate=BLOCKED_EXTERNAL；已通过的工程输入仍可被本分支后续任务消费，iOS不依赖这些Gate。Android发布时不得免除缺失的真机/质量/性能/政策证据。

### Deliverables / Artifacts

Android Global内部版本、device capability矩阵、permission/policy evidence、phase-09报告与commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 10 — Android Live Subtitle

### Goal

对目标允许的播放音频或用户另行授权麦克风生成本地字幕。

### Prerequisites / Entry Conditions

P9所消费的采集/生命周期工程输入PASS；Android未过子Gate持续记录。至少一个准入mobile ASR模型；真机和允许/禁止capture的自有fixture用于对应验收，不影响P11进入。

### Files / modules involved

apps/android/subtitle/；adapters/audio-capture/android/；engines/asr/sherpa/或已批准whisper适配；renderers/subtitle/；tests/e2e/android-audio/。

### Implementation tasks

- P10.1 AudioRecord+AudioPlaybackCaptureConfiguration，以UID和允许usage筛选；RECORD_AUDIO/projection权限正确，捕获范围与UI一致。

- P10.2 明确NO_AUDIO_OR_UNKNOWN与policy拒绝，提供mic单独入口；不可自动开启mic或录音保存。

- P10.3 接本地ASR与共享PARTIAL/FINAL、FAST/REFINED/context/guard，stream media clock与orientation/overlay窗口统一。

- P10.4 lifecycle/FGS/后台限制/耳机设备改变/音源退出、bounded PCM、热/省电降级；恢复时再次走需要的系统授权。

### Architecture rules

不捕获不允许usage/跨user-profile音频；不把Android系统字幕特权当第三方App能力。

### Tests

允许/拒绝target fixture、UID切换、mic权限否决、projection撤销、锁屏、process死亡、乱序result；subtitle sequence跨桌面/手机一致。

### Manual tests

双OEM真实播放器允许与拒绝各测；扬声器/耳机/静音、显式mic选择和停止；background kill后不自动恢复capture。

### Performance tests

真机WER/partial/final/稳定中文、RTF<1、30min电量/thermal/CPU/RAM；同时Global OCR时优先暂停OCR/refine防过载。

### Security checks

无音频落盘，无capture绕过，撤权2s后无消费/渲染；历史必须opt-in且受敏感策略。

### Acceptance Gate / Exit Gate

至少支持设备上的合法UID音频真实本地闭环、policy拒绝与mic consent正确；状态/隐私/资源测试PASS、RTF<1；未支持设备明确标出不计PASS。

### Failure handling / Fallback

mobile ASR太大换已批准小模型/降低refine；仍不实时保持该profile FAIL，不能把服务器转录标为本地实时；设备人工动作缺失仅冻结对应Gate。

缺真实OEM、商店账号或人工测试，标明具体Android子Gate=BLOCKED_EXTERNAL；已通过的工程输入仍可被本分支后续任务消费，iOS不依赖这些Gate。Android发布时不得免除缺失的真机/质量/性能/政策证据。

### Deliverables / Artifacts

Android subtitle包、设备/音频质量/资源报告、phase-10证据与commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 11 — iOS / Safari / Modern Capture Feasibility

### Goal

在Apple真实环境实现共享Core的Safari/Reader，并按API证据验证现代capture实验。

### Prerequisites / Entry Conditions

P2共享Core + P3-DOM可复用DOM contract/renderer概念与测试PASS；不得依赖P10 Android Subtitle PASS、Firefox或7D Desktop人工评审。Mac/Xcode/Apple SDK/iPhone/iPad/签名按Apple子Gate需要准备；缺失标BLOCKED_EXTERNAL，其他平台照其DAG继续。

### Files / modules involved

apps/ios/；extensions/browser-extension/browser-adapter/safari；core/bindings/uniffi/；engines/translation/ort-mobile/；research/work/ios-capture/；tests/e2e/ios/。

### Implementation tasks

- P11.1 基础min iOS17的SwiftUI/WKWebView Reader与Share extension，URL/bridge/App Groups生命周期和Keychain；native Core golden一致。

- P11.2 Safari 只共享 message schema、DOM adapter concepts、TranslationSegment、Core WASM logic 与 provider contract；独立实现 Safari Extension Adapter、Containing App / Native Handler Bridge、lifecycle、entitlement、App Group / Keychain boundary。不得直接复用 Chrome Native Messaging 的 host 注册、transport 或进程常驻假设；实际 API 名称及 availability 在 P11 使用当前 Apple SDK 编译、权限和真机验证后确定。 验证origin/extension身份、请求deadline/取消、进程终止、共享模型文件及Keychain隔离；再测真实Safari小模型内存/后台预算。

- P11.3 Safari inline在budget内则接本地模型；失败保Reader接力并明确Safari内联子Gate未过，不把替代入口计成功。cloud仅已有单独同意时作为可选profile。

- P11.4 检查实际SDK中ScreenCaptureKit/SCStream/SCContentSharingPicker/相关sample符号的availability和发布成熟度；记录官方iOS27示例与SDK差异，feature probe与条件编译；基础minOS不变。

- P11.5 Modern capture/ReplayKit只在官方许可路径下小实验，系统picker、锁屏/撤销/后台预算、no-file memory flow；不制作任意Appoverlay/DRM绕过。

### Architecture rules

本阶段在research的capture PoC标NOT PRODUCTION CODE；不从新capture API推导全局overlay；签名/权限/真实设备是合法外部阻塞。

### Tests

xcodebuild build/test、Swift/Core golden、WK bridge攻击、Safari mode/动态/恢复、extension terminate/restart、App Group任务清理；legacy OS build不链接不可用符号。

### Manual tests

iPhone/iPad Safari站点启用/撤销、低内存/锁屏、Reader离线；有modern OS时系统picker完整流程，记录每symbol/OS/设备证据。

### Performance tests

Safari native request p95/peak memory/后台终止率；iOS Reader翻译/thermal；现代capture只测已获授权合成画面。

### Security checks

Keychain/分组容器无原音频/截图、private数据无持久、entitlements最小化；禁止PiP/后台audio伪装跨App显示权限。

### Acceptance Gate / Exit Gate

基础Reader与Safari声称的功能实机通过、Core跨端一致；Safari内联离线若未达则子Gate FAIL/受限版本，不可称完整Safari翻译完成。modern path可按官方不支持标UNSUPPORTED并附证据；不让其假定阻塞基础minOS，但外部未测不能写UNSUPPORTED。

### Failure handling / Fallback

缺Mac/Xcode/iPhone或签名只标对应Apple子Gate BLOCKED_EXTERNAL；不能写P11整体PASS，也不阻塞其他平台P12/P13。API availability冲突保持modern flag关，基础Reader/Safari另验；Safari内联失败不能用Reader替代计成功。

### Deliverables / Artifacts

iOS/Safari构建、SDK availability表、真机报告、modern PoC结论、未签名/待签名状态、phase-11证据与commit。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 12 — Packaging / Release / Privacy / Documentation

### Goal

把已验证实现变成可审查分发物，并给出真实release readiness。

### Prerequisites / Entry Conditions

按P12-Windows / P12-ChromeEdge / P12-Firefox / P12-Android / P12-iOSSafari分别进入，输入见17-roadmap。各平台可提前准备其包与材料；未达本平台前置Gate不得判READY_TO_REVIEW。一个平台外部阻塞不限制其他平台发布准备，不默认要求全平台通过。

### Files / modules involved

tools/release/；models/{manifests,licenses}/；THIRD_PARTY_NOTICES；SBOM；apps各平台打包配置；docs/user/；docs/release/。

### Implementation tasks

- P12.1 reproducible Windows user-level installer/portable内部包、Chrome/Edge ZIP、Firefox XPI、Android AAB/APK、Apple archive；native host安装/卸载/升级权限按实际验证。

- P12.2 runtime与model manifest分版本、签名/hash/离线导入、原子更新、旧版本回滚；DB migration先加密备份、兼容恢复；不删除用户数据。

- P12.3 生成SBOM、license matrix精确artifact条目、NOTICE、依赖漏洞扫描；未准入模型/实验目录/SDK/cache不进入package。

- P12.4 文档说明Supported/Partial/Unsupported、offline首次模型准备、权限说明、clear三类数据、DRM/游戏/iOS边界、诊断/反馈；品牌商业名清查，不变根目录。

- P12.5 准备Google Play Accessibility声明/隐私、Apple privacy manifest/entitlements、浏览器商店permission说明；需要账户签名/人工点击时请求精准外部行动。发布/上传/付费操作单独获得用户授权。

### Architecture rules

禁止默认push、上传商店、部署；有Git tag建议须问用户。临时build产物不随手commit。

### Tests

对本次P12平台分别执行干净VM/设备安装升级卸载、无SDK用户运行、断网加载已安装模型、坏签名/断电/磁盘满/migration恢复、对应native host或Safari bridge授权、manifest permission扫描及smoke；未验平台独立记录状态。

### Manual tests

检查普通用户首次启动、模型大小/许可、隐私与数据清除；签名者核对文件/证书/包名；商店材料与真实行为一致。

### Performance tests

记录每平台app/runtime/model包字节、cold start与RAM、相对上一稳定包增量>20%逐项解释；不能把模型下载排除后宣传总占用很小。

### Security checks

SBOM闭包完整、UNKNOWN/NC/custom未接受0项进商业bundle；当前漏洞数据可查询且重大风险处理；包secret scan、签名校验、更新rollback。

### Acceptance Gate / Exit Gate

分别输出P12-Windows、P12-ChromeEdge、P12-Firefox、P12-Android、P12-iOSSafari状态 READY_TO_REVIEW / BLOCKED_EXTERNAL / NOT_READY。每个平台的签名、许可、隐私、真实设备/浏览器、质量、性能及安装升级恢复必需证据齐全才READY_TO_REVIEW；已有失败或未实现/NOT_RUN为NOT_READY并保留外部blockers，仅缺外部条件为BLOCKED_EXTERNAL。无自动发布授权；其他平台未过不阻塞本平台。Cross-platform Aggregate Gate仅用户明确选择全平台统一版本时计算。

### Failure handling / Fallback

打包/签名错误局部修并重测；漏洞查询TLS失败优先修环境，不关闭audit；缺账户保留待签包/说明，继续其他包验证。

### Deliverables / Artifacts

每个平台独立的可审阅包、sha256、SBOM/NOTICE、签名与升级卸载证据、商店/隐私材料及phase-12-platform证据；缺项保留真实状态，禁止把unsigned当release完成。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)；记录各scope真实状态，按[Dependency DAG](17-roadmap.md)选择满足输入Gate的后续任务。仅沿技术依赖传播阻塞，不因管理编号冻结无关分支；失败子Gate继续留在相应发布清单。
## Phase 13 — Production Hardening / Final Acceptance

### Goal

对最终revision完成长期稳定性、质量、隐私和恢复验证，形成完整可追溯结论。

### Prerequisites / Entry Conditions

按P13-平台消费对应P12-平台的待审包与证据。P12仍缺外部签名/评审时允许该平台内部加固，但最终发布状态保留阻塞；其他已就绪平台独立完成。仅用户明确选择统一版本才合并跨平台Release Gate。

### Files / modules involved

tests/{e2e,performance,privacy}/；tools/gate/；docs/evidence/；docs/release/；各已实现模块仅按定位修复。

### Implementation tasks

- P13.1 在冻结model/corpus/hardware/profile上对本次平台声明scope执行完整端到端，对应场景包括：浏览网页、Windows UIA/OCR/overlay、合法音频字幕、Android三场景、iOS/Safari已支持场景。

- P13.2 两小时并发/长页面/窗口切换/字幕soak、worker crash、断网、坏model、disk full、权限撤销、设备断开与内存压力；确认熔断/恢复不泄露/不重复/不串源。

- P13.3 逐条需求追踪表与risk register复核；Supported必须有真实证据，Partial写明范围，外部未测与系统不支持分开，deferred work不能隐去。

- P13.4 每次修复先status/diff、增加必要回归、运行受影响+本平台完整Gate（明确统一版本时另算聚合Gate）；重建最终包并更新hash，不复用旧revision成绩。

- P13.5 生成最终16部分报告、release readiness与用户操作清单；提出重要版本tag建议但等待确认；不push/不上传。

### Architecture rules

不新增长篇无关UI/商业后端；不删真实失败回归；不把模型质量不足当无法量化而略过。

### Tests

本平台所有约定lint/typecheck/test/build真实通过、跨绑定golden一致、硬保护/隐私0事故、revision恢复；真实浏览器/设备与性能记录覆盖该平台声明scope。其他平台结果单列，不免除本平台任何required Gate；未运行明确NOT_RUN。

### Manual tests

审阅者按实际发行包走首次启动、全部声明场景、撤权/停止/清除；质量盲评仍有效且有证据；确认最终包就是被测hash。

### Performance tests

重跑正式KPI，soak无持续泄漏/无限队列/重复翻译，移动无持续严重thermal；变更模型或runtime后重新评测。

### Security checks

最终package secret/license/permissions/SBOM核查、no-default-cloud、capture/DRM限制、诊断脱敏与清除。高严重度问题未关闭则stop-ship。

### Acceptance Gate / Exit Gate

P13-Windows/ChromeEdge/Firefox/Android/iOSSafari分别完成加固并更新本平台最终Release Readiness；本平台全部required Gates PASS、0未处理critical/high、质量/性能达冻结profile、签名和最终包hash对应被测revision才READY_TO_REVIEW。FAIL或NOT_RUN为NOT_READY，仅缺外部条件为BLOCKED_EXTERNAL。始终生成aggregate report如实列全部平台；只有用户明确统一版本时才计算Cross-platform Aggregate Gate，任一required平台未就绪则统一版本不就绪。

### Failure handling / Fallback

定位→小修→回归→重建→重测；外部阻塞列所需资源与已准备artifact，保留实际失败；不硬reset/clean/drop数据。

### Deliverables / Artifacts

完整16部分最终报告、phase-13-evidence.json、最终包hash/测试质量性能/隐私许可证据、明确release verdict、本地稳定commit及待用户确认tag建议。

### Known Risks / Next step

风险见[风险登记](18-risk-register.md)及本阶段失败分支；最终汇报全部实际结果；用户明确授权前不推送或发布。

## ZCode 最终汇报（必须包含16项）

1. Repository Status：根目录、分支、初检状态、旧项目是否保持原样。
2. Implemented Architecture：Core/adapter/provider/render实际结构与ADR差异。
3. Features Completed：按需求ID和Gate列完成/受限/未做，不能只写全部完成。
4. Windows Results：UIA/OCR/overlay、DPI、音源、支持OS设备。
5. Browser Results：Chrome/Edge/Firefox/Safari分别列真实测试与限制。
6. Subtitle Results：真流式/滚窗、PARTIAL/FINAL、中文质量与延迟。
7. Android Results：Reader/Global/Subtitle、设备/OEM/权限/热。
8. iOS Results：Reader/Safari与Modern路径、availability/签名/设备。
9. Test Results：每条lint/typecheck/test/build命令、退出码、artifact；没命令明确“项目未提供该验证命令，因此未执行”。
10. Performance Results：环境、model SHA、语料、p50/p95、失败率、RAM/VRAM/电池/thermal；不得只填目标数字。
11. Model / License Results：精确模型/runtime/tokenizer、SBOM、license状态、未纳入候选。
12. Security / Privacy Results：敏感0外传证据、权限停止、存储/clear、IPC/下载安全。
13. Known Limitations：Supported/Partially Supported/Unsupported/未测分清，DRM与iOS overlay边界。
14. Deferred Work：原因、缺资源、可复现命令、依赖；未过Gate不能藏在完成项。
15. Git Status：前后status/diff、备份/阶段commit及hash、tag是否获准、未提交文件、push是否执行（默认否）。
16. Release Readiness：逐平台按最终包hash与required Gates给READY_TO_REVIEW / BLOCKED_EXTERNAL / NOT_READY，附P12/P13与质量子Gate；始终汇总报告，只有用户明确选全平台统一版本才计算Cross-platform Aggregate Gate。缺签名/设备/质量证据如实列阻塞，READY_TO_REVIEW不构成发布授权。

最后同时满足用户全局开发总结字段：本次完成内容、修改文件及原因、验证结果、Git状态、风险与下一步。不存在Git时不能虚报工作区干净或已commit。报告中包含所有required Gate状态表和产物路径，让用户能独立审查。
