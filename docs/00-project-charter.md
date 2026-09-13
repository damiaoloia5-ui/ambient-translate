# 00 — 项目章程

版本：Planning 1.1；核查日：2026-09-11；状态：可供实现的规划，不是产品完成声明。

## 目标与成功定义

将网页、桌面软件、屏幕图像和可合法捕获的语音转换为用户能理解的目标语言。三个一级场景是 Web Translate、Global Screen Translation、Live Subtitle。共享的判断与质量逻辑优先于 UI：Correctness → Privacy → Stability → Translation Quality → Latency → Resource Usage → UI Beauty。

首次交付语言对 `en → zh-Hans`；界面显示“英语 → 简体中文”。兼容输入 `zh-CN`，规范化为脚本和地区分离的语言配置；API Provider 的 `zh`、`zho`、`cmn_Hans` 等映射由适配器负责。新增语言不修改业务分支。

成功需要同时证明：自然语言可翻译；代码、URL、技术标识符不被破坏；动态页面原文可恢复；UIA 可读时不重复 OCR；合法系统音频可产生稳定中文字幕；Android Reader、可访问文本、授权 OCR 和允许捕获的音频可运行。iOS 首先交付 Safari/Reader，系统限制以能力矩阵公开。

## 当前任务边界

允许审计、现有安全测试、官方研究、文档、ADR、测试语料设计。禁止实现完整 UI、浏览器扩展、字幕系统、移动 App；不下载大模型、不安装 AI runtime、不改旧仓库。此次只在新目录写规划、原创建议语料和隔离测试证据。

新系统不以旧系统为主干。不建立登录、付费、订阅、云数据库或商业后端作为本地 Gate 的前置依赖。基础功能在本地模型准备完成后可无网络、无账户、无付费 Key 运行；模型首次下载与内容上传必须分开描述。

## 事实、决策与待验证项

使用四类证据：`VERIFIED_LOCAL`（本次命令/源码）、`VERIFIED_SOURCE`（官方资料）、`DESIGN_DECISION`（工程选择）、`EXPERIMENT_REQUIRED`（后续需要测量）。待测项目必须有 Phase、测试、失败分支，不能用猜测补值。

规划唯一权威顺序：User hard constraints → Legal / Security / Privacy boundaries → Verified platform capability facts → Core contracts → ADR → Execution Plan → Platform implementation details。修改核心契约时同时修复相关 ADR、语料、绑定和 Gate；禁止通过降低 Gate 来消除失败。

## 名称研究

2026-09-11 对 `"Ambient Translate"`、`"Ambient" translation app translator` 进行了网页及 GitHub/App Store/Play/Chrome 商店定向检索。本次结果未确认一个可明确核对的同名软件条目；这不是无冲突证明。相近语境已广泛使用 ambient，例如 [Voqa 官方产品页](https://www.thisisvoqa.com/) 使用 ambient voice 场景描述，名称显著性有风险。

保持工程目录不变，商业名处于 `UNCLEARED`。公开品牌/商店提交前，Phase 12 按拟销售地区检索 [WIPO Global Brand Database](https://www.wipo.int/en/web/global-brand-database) 及当地商标注册机关，对软件/翻译服务相关商品服务类别、近似拼写、读音和商店显示名留截图与查询日期；必要时由专业人员清查。此次未登录商标检索系统、未验证域名注册/续费价格、未作可注册判断，不购买域名。

任何 Data Contract 都不得覆盖 password / secure field、DRM、OS capture policy、user consent、store policy、privacy restriction 或 platform permission model；遇到冲突先拒绝受限操作并修正文档，不用 schema 合法性代替权限。

## Git 初始化授权与目录核验

后续交给 ZCode 的最终执行授权若明确包含以下文字，即为有效的预先授权：

> 我授权 ZCode 仅在新建 `ambient-translate` 项目根目录执行 `git init`；不得修改、移动、reset、clean 旧 DeskTranslate 仓库；不得自动 push、force-push；重要 tag 仍需单独确认。

ZCode 在 P0 记录授权原文及来源、核对真实项目根路径与旧仓库隔离后，直接在获准的新根目录初始化，不得再次询问。已获该授权时，仅在发现未知 Git worktree、目录归属/预期路径不符、可能影响旧仓库、或用户未预期的 Git 元数据时暂停并说明具体异常。检查父目录 worktree、`.git` 文件/目录与 junction/symlink 解析后的边界，不能仅凭目录名判断。明确属于本项目的已知 repo 正常检查 status/diff 后继续，不重复 init。

若执行时尚无明确授权，才请求一次目录限定的授权；本轮引用该授权范本不构成当前 Codex 的初始化指令。本轮只修订规划，不执行 git init。重要 tag 单独确认，不自动 push 或 force-push，旧 DeskTranslate 始终原位只读。
