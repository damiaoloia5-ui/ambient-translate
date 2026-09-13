# 06 — Decision / Context / Glossary / Quality

## 决策流程

1. 检查 session/epoch/capability/同意范围；排除密码和 secure 区域，采集 adapter 本身也必须先过滤。
2. rawText immutable，建立 normalizationMap。语言检测使用 DOM lang、用户明确设置、局部统计检测器；短 token UNKNOWN，父上下文提供候选但不覆写源证据。
3. 语义分类：DOM `code/pre/kbd/samp`、form/editable、安全属性；URI/IP/UUID/version 等有界 parser；命令通过 shell token grammar 和上下文，而不是把所有带空格英文当命令。
4. 合并受保护 spans：安全排除 > DOM code/解析器精确保护 > 专名术语 > heuristic。重叠 span 以覆盖完整语法结构的强证据合并，无法决断保留整段。
5. 按段落/section/list/table/dialog/speaker turn 分组，建立 context 与 glossary snapshot。
6. 产生 TRANSLATE / PARTIAL_TRANSLATE / KEEP / DEFER / BLOCK。BLOCK 是敏感/权限；KEEP 是合法不需翻译；DEFER 是尚未稳定或缺模型；不可全当失败重试。
7. TM 查找后重新校验质量/策略版本；miss 才经 provider router 翻译。恢复 token、QualityGuard、revision 校验后渲染；可接受 FINAL 入缓存。

规则和 parser 处理确定场景；DOM 语义决定 UI role；heuristics 处理短标签/技术上下文；小型本地 ML classifier 只在 Phase 7 错误分析证明有收益时加入。LLM 不是每节点分类器。模型对输入中的“忽略系统提示”等仅作待翻内容，不执行指令、不打开链接、不运行命令。

## Mixed content 与 DOM inline

识别自然语言骨架与受保护岛。`Repository<T>` 即使用户 glossary 强制 repository→仓库，完整代码仍原样；`The repository contains middleware.` 使用术语映射。`localhost`、版本、hash、email/IP/URL、file path、math/LaTeX 默认 EXACT。数字允许目标语言排版仅在明确 numeric transform policy 时启用；首版全部逐值校验。

例如 `Open <a>Settings</a> and run <code>docker compose up -d</code>.` 提交一个语义段及 inline token map。现有 live nodes 不移动。翻译按允许的 text-slot 对齐写回；语言重排若要求把链接/按钮搬位，就使用旁侧双语块或 side panel，保留原 DOM 互动。不得为句子通顺重建 innerHTML。对 plain text 提供完整上下文翻译；safe subspan 是低质量明确降级，并记录 coverage，不算复杂内联成功。

## Context Engine

| 来源 | 分组 | 初始 budget（设计参数） |
|---|---|---|
| Web | article > section > paragraph；heading 可做祖先上下文 | 输入总 1536 provider tokens，其中目标段至多 768，邻文至多 512，标题/术语至多 256 |
| table/list | 同一表头 + 相邻行/同一列表项 | 不跨表、dialog、origin；相邻不等于可互换 |
| UIA/OCR | 同窗口同 panel/ROI，空间邻近和时间稳定 | 目标 UI 256 tokens，邻文 256；远窗口不混用 |
| ASR | 同一音源/session；最近 FINAL 句子 | 最近 8 句且不超过 30 秒、1024 tokens，三个上限先到截断 |

所有 budget 再取 provider maxInputTokens 减 prompt/output reserve 的最小值。tokenizer 不在 Core 时由 provider 报告计数，超预算重新缩短，不先上传再失败。没有 context capability 的 NMT 不假装理解跨段，接收目标段与术语；quality 路由可选有上下文 LLM。初版不自动 LLM 摘要历史，以免引入错误事实；可存 source-linked term/entity map，离开 session 即失效。字幕不等待未来句子来满足 contextAfter。

## Glossary

字段：id、scope GLOBAL/DOMAIN/USER、domain、source/target tag、sourcePattern、matchMode EXACT/WHOLE_WORD/REGEX/CONTEXT、caseSensitive、action KEEP/FORCE_TRANSLATION/CUSTOM/BILINGUAL、target、priority、version、examples。

保护/安全规则始终最高；同一允许翻译 span 上 User > Domain > Global，同级按 specificity、priority、ID 稳定排序；同级同 specificity 的冲突需显示冲突并拒绝发布新 snapshot。Domain 含 General、Software Engineering、Computer Science、AI/ML、Networking、Academic、News、Gaming、Movie/TV。支持 dependency→依赖、middleware→中间件、repository→仓库，且测试 Repository<T> 不变。

正则只支持有界线性执行子集（Rust regex 语法），限制模式长度、条数和匹配数；不支持回溯型任意脚本。导入先验证 schema/大小/Unicode，预览冲突，再原子切换 snapshot；正在翻译的 request 保持旧快照，其结果仅可写旧 key。全局/领域词典由软件发布，用户可导出自己的词条，无默认同步后端。

## QualityGuard

硬拒绝：缺失/重复/变更 EXACT span，URL/版本/数字语义改变，空输出，非法 Unicode/replacement 字符异常增多，不平衡 inline boundaries、Markdown fence/公式损坏，未解码实体错误，段 ID 错配、输出含可执行 HTML、超长响应、旧 revision、隐私范围变更。

正文长度膨胀检查是启发式：初始阈值 max(源字符数×4, 64)，短标签另用宽度策略；超过阈值为 REVIEW/重试，不用长度证明语义正确。目标语言检测、术语一致性、重复/遗漏是软质量信号，不能掩盖硬保护失败。HTML entity 只在提取边界解码一次，渲染使用 text node；禁止把 provider 文本当 HTML 解析。

失败最多一次改用结构更受限模板，再一次本地 safe-subspan；均失败保留原文并提供原因。云端 retry 仍须重新过 sensitive Gate；offline 永远无 cloud fallback。QualityGuard 不检测所有幻觉，翻译自然度、否定、实体关系必须另由 golden/盲测评估。
