# 05 — Translation Segment Contract v1

这是规范设计；Phase 1 生成 JSON Schema 2020-12、Rust 类型及 TS/C#/Kotlin/Swift DTO，对照本文件和 golden corpus 验证。所有传输文本是 UTF-8；JSON 数字中时间/序号采用安全整数范围或十进制字符串，不依赖 JS 不安全的 u64 精度。

## 输入段

| 字段 | 类型/约束 | 含义 |
|---|---|---|
| schemaVersion | `1.0` | major 不兼容时拒绝 |
| id / stableKey | string / string | id 是本次段 UUID；stableKey 是会话内来源稳定键，不是 cache key |
| sessionId / documentEpoch / revision | string / uint32 / uint32 | 每次来源切换/导航/内容更新的失效边界 |
| sourceType | DOM / UIA / OCR / ASR / MANUAL | 不作为翻译语义类型 |
| sourceApp | object | adapter ID、可选进程树/应用包；云请求不得包含 |
| sourceDocument | object | opaque document ID、origin scope、frame ID、window/source ID；完整 URL 查询参数不进入日志 |
| sourceLanguage | `{tag, status, confidence}` | BCP47，tag 可 `und`；DETECTED/EXPLICIT/UNKNOWN；短文本不强猜 |
| targetLanguage | BCP47 | 初始 zh-Hans，adapter 自行映射 provider tag |
| rawText / normalizedText | string / string | 原文不变；normalization 仅分析视图，不回写原文 |
| normalizationMap | ranges[] | normalized UTF-8 offsets → raw UTF-8 ranges，多对多；无可靠映射则禁止局部替换 |
| semantic | `{kind, role, entityType?, confidence, evidence[]}` | 正交枚举见下 |
| protectedSpans | ProtectedSpan[] | 以 rawText 的 UTF-8 字节半开区间为唯一 offset 规范 |
| contextRef | `{groupId, version, beforeIds[], afterIds[]}` | 同 privacy scope 的受限邻段；不重复无界全文 |
| bounds | Geometry[] 或 null | 允许一段多框、跨行；ASR 通常 null |
| extractionConfidence | number 0..1 或 null | 原引擎没有置信度时绝不填 1.0 |
| transcript | `{state, utteranceId, revision, audioStartMs, audioEndMs, speakerId?, speakerConfidence?}` 或 null | PARTIAL / FINAL，仅 ASR 使用；未提供diarization时speaker未知，不根据声音猜身份 |
| observedAtUtc / capturedAtMonoMs | ISO UTC / number | 日志时钟与延迟时钟分开，后者为 session-relative |
| renderHint | ORIGINAL / REPLACE_TEXT / BILINGUAL / BUBBLE / OVERLAY / SIDE_PANEL / SUBTITLE | 提示，最终由 guard 决定 |
| sensitive | `{status,reasons[],scope}` | SAFE / SENSITIVE / UNKNOWN；UNKNOWN 不能自动上云 |
| metadata | namespaced, size-bounded map | 禁止任意文本/原图/凭据；64 个 key、总计 8 KiB |

原始段上限 16 KiB，超过按安全语义边界分段；跨段代码 token、URL、公式不可切断。DOM TextNode、AutomationElement 等 live handle 仅存本地 adapter registry，协议只传 opaque handle。`sourceApp` 和 bounds 不是模型必要输入。

## 语义拆分

`kind`：PROSE / MIXED_CONTENT / CODE / IDENTIFIER / LOCATOR / NUMERIC / FORMULA / NAMED_ENTITY / UNKNOWN。

`role`：BODY / HEADING / NAVIGATION / BUTTON / LABEL / TOOLTIP / FORM_TEXT / ERROR_MESSAGE / TABLE_CELL / CAPTION / SUBTITLE / NONE。

`entityType`：INLINE_CODE / COMMAND / PATH / URL / EMAIL / IP_ADDRESS / DOMAIN / VERSION / HASH / UUID / API_NAME / FUNCTION_NAME / CLASS_NAME / VARIABLE_NAME / PACKAGE_NAME / LATEX / PERSON_NAME / BRAND / PRODUCT_NAME / OTHER。

角色和保护类型不能混为同一个 flat enum；表格单元格可同时是 MIXED_CONTENT + TABLE_CELL，标题也可包含命令。DOM 与 parser 的强证据高于词汇猜测；UNKNOWN 是真实状态。

## ProtectedSpan 与恢复

字段：`id, startByte, endByte, type, original, strategy, evidence, confidence`。策略 `EXACT`（代码/路径等逐字节保留）、`GLOSSARY`（允许术语映射）、`BILINGUAL_NAME`（专名可双语）。严格满足 `0 <= start < end <= utf8Length(rawText)`；必须位于合法字符边界、原文 slice 与 original 相同、span 不重叠。DOM element 边界在独立 inline token map 中记录。

tokenizer 输出带 nonce 的不可混淆 token IDs；provider 响应采用 segment ID → text/inline token sequence，不能靠行号或换行数量映射。nonce 只防碰撞，不当作安全认证。恶意原文中已有占位符必须 escape。恢复先检查 IDs 精确多重集与 HTML inline tag 配对，再恢复 bytes。重复/缺失/未知 ID 或模型改写保护内容均 `qualityRejected`，不接受“差不多恢复”。NMT 不可靠保留 token 时走 safe subspan translation + 原 token 拼接；显示 side panel，不能强行写复杂 DOM。

示例：`Run npm install before starting the project.` 的 `npm install` 是 `[4,15)`；恢复为“启动项目之前，请先运行 `npm install`。”允许自然语言重排，不允许命令变字。`Open Settings and run docker compose up -d.` 中命令 `[22,42)`，Settings 由 label glossary 决定双语。包含 emoji、组合字符的样本验证 JS UTF-16 → UTF-8 映射，禁止把 JS index 直接传 Rust。

## Geometry

每个框 `{space, sourceId, rect, polygon?, captureFrameId, transformVersion}`；space 只能 `DOM_CSS_PX`、`SCREEN_PHYSICAL_PX`、`WINDOW_PHYSICAL_PX`、`IMAGE_PX`。平台 transform snapshot 记录 window origin、monitor、scaleX/Y、rotation、crop、DPI；转化到 renderer DIP 只一次。页面滚动/缩放/窗口移动更新 transform，不必重翻译。旧 frame/transform 不可定位时隐藏浮层，不能显示于错误按钮。ASR 使用 audio timeline，禁止伪造屏幕坐标。

## 请求、响应、能力

`TranslationRequest = {requestId, profileId, segmentIds[], preparedRuns[], context, glossarySnapshotId, localePair, deadlineMonoMs, policyVersion}`。preparedRuns 包含文本、protected token 和 inline boundaries；不得包含截图/PCM/secrets。

`TranslationResponse = {requestId, providerId, modelRevision, segments:[{id,sourceRevision,textOrRuns,qualityEvidence}], error?}`；部分 batch 失败逐段表达，不整批误报成功。stream delta 还带 sequence 和 replacesRevision；FINAL response 可迟到但不可覆盖新 epoch。

`ProviderCapabilities = {languages, offline, supportsContext, supportsStructuredTokens, supportsPartial, maxInputTokens, maxBatchBytes, modelRevision, licenseStatus}`。ASR 的 `supportsPartial` 必须区分真流式与滚窗模拟。不支持语言回 `unsupportedLanguage`，绝不静默英中映射。

`RenderPlan` 含 segmentId、expected source revision/hash、mode、safe text runs、geometry version、restore token。Renderer 执行 compare-and-swap；发生冲突向 Core 返回 conflict，不修改当前页面文本。

## 缓存与持久化契约

key = SHA-256(canonical JSON `{privacyScopeId, normalizationVersion, normalizedSource, protectedOriginalDigest, sourceLanguage, targetLanguage, mode, contextFingerprint, glossaryVersion, providerId, endpointProfileId, modelRevision, decodingProfile, decisionVersion, qualityVersion}`)。privacyScopeId至少隔离普通/私密浏览、origin或应用范围；不跨授权范围共享缓存。硬保护原文摘要防止归一化合并不同代码。key 是索引，不是匿名化；持久化前仍需敏感过滤。

默认只有 session RAM LRU：10,000 段或 32 MiB 先到先淘汰；关闭来源/隐私页销毁。持久 TM 与 History 分开 opt-in；native SQLite、browser IndexedDB 是存储适配实现，均受同一 TTL/清除语义约束。FINAL 且通过 guard 才写 TM；partial、secret、UNKNOWN sensitive、过期 revision 不落盘。持久 TM 默认 30 天/100 MiB 可配置；关闭持久 TM 时提示是否清除已有项并立即停止写入。Clear Cache 清 RAM，Clear TM 清 DB/WAL/key/索引，Clear History 清历史；不删除 glossary。
