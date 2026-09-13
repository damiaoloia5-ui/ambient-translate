# 01 — Legacy Audit

审计日期：2026-09-11。范围：`D:\AIProjects\桌面实时翻译`，独立 Git 仓库 `main`，HEAD `b07a348`（稳定连续翻译会话与失败重试），上一个基线 `871cf19`。初检 `git status --short --branch` 输出 `## main`，无 staged/unstaged/untracked 变动。新目录初始为空且没有 Git。未发现旧项目级 AGENTS.md；遵循用户提供的全局规则。

代码图 MCP 列举索引被审批服务拒绝，报告额度耗尽；按规则退回 `rg --files` 与具名源码读取。没有把图不可用解释为代码不存在。

## 系统实际结构

| 项目 | 本次源码证据与结论 |
|---|---|
| 技术栈/入口 | `src/DeskTranslate/DeskTranslate.csproj:5` 为 .NET 8 / WinForms / Windows 19041；`Program.Main:11`，STA、单实例 Mutex、PerMonitorV2、托盘 |
| 截图 | `Capture/ScreenCapturer.Capture:8` 用 GDI `CopyFromScreen`；选屏幕矩形，非跟随窗口捕获 |
| OCR | `Ocr/WindowsOcrEngine` 构造器默认 `en`，检查系统 OCR 语言支持；`RecognizeAsync:41` PNG 内存往返、Gray8 转换、超尺寸缩放；`Map:106` 合并单词框为行框 |
| 语言包 | `scripts/install-ocr-en.ps1` 请求提权安装 `Language.OCR~~~en-US~0.0.1.0`；用于 OS OCR 英语识别，与离线翻译模型无关 |
| 连续机制 | `UI/ContinuousTranslationService:15` 每 700 ms 检查 24×24 平均亮度哈希，阈值 0.02；按整个区域重新 OCR；相同全文文本跳过翻译 |
| 翻译 | `ITranslator.TranslateBatchAsync:13` 逐行字符串；MyMemory/百度/LLM 均远端，前两者硬编码英中；没有本地 NMT、ASR、上下文 Core |
| 保护逻辑 | `Translation/TextUtil.NeedsTranslation:11` 只检测 `[a-zA-Z]`，`npm install`/URL/标识符均可能送翻 |
| 显示 | `OverlayWindow` WinForms 置顶、分层、鼠标穿透、不激活；每次重建 Label，按旧屏幕框放置；`ResultForm` 对照弹窗 |
| 缓存 | `TranslationCache:28` key 仅 engine name + source text；超过 2000 项清空，不含上下文/语言/术语/endpoint/模型版本 |
| 依赖 | 生产 csproj 无第三方 PackageReference；测试依赖 Test SDK 17.11.1、xunit 2.9.2、runner 2.8.2；WinRT/Windows 桌面 SDK 为实际平台依赖 |
| 未完成功能 | 没有 DOM scanner、UIA adapter、音频采集、ASR、三级 glossary、移动端或可复用语义 Core；README 的 UIA 等仍为 Roadmap |

## 已验证与未验证

在新目录 `research/legacy-validation/source` 解压旧 HEAD 的 `git archive`，不在旧目录 restore/build。本机 SDK 8.0.422、Windows 26200、.NET 8.0.28。初次测试因环境 `DOTNET_ROOT=D:\Tools\dotnet` 只找到 .NET 10 而中止；仅在测试子进程把 `DOTNET_ROOT` 与 `DOTNET_ROOT_X64` 指向现有 `C:\Program Files\dotnet` 后重跑。

**现有 3 项测试通过，0 失败、0 跳过**：旧会话结果不得进入新区域；翻译失败且帧未变仍重试；替换覆盖文字释放旧控件。证据：[TRX](../research/evidence/legacy-tests-verified.trx)、[完整输出](../research/evidence/legacy-test-verified.txt)。编译通过；NuGet NU1900 警告仍在，直接重试 NuGet TLS 失败，漏洞数据未核验，不能称供应链检查通过。

现有测试使用 fake OCR/translator/overlay，不证明真实 OCR、云质量、DPI、捕获自反馈、游戏或 DRM 可用。没有运行会调用 MyMemory 的 `--selftest`，没有执行语言包安装、启动托盘或读取实际用户屏幕。README 的“任何画面”“60–90MB”“免费额度”属于历史自述，本次不予背书。

## 风险与迁移分类

| 分类 | 文件/模块 | 处理及理由 | 接收 Gate |
|---|---|---|---|
| KEEP | `tests/.../ContinuousTranslationServiceTests.cs` 的两个行为场景 | 保留为新契约回归意图；用新接口重建，不直接引用旧 assembly | Phase 1/2 等价会话回归 |
| KEEP | `tests/.../OverlayWindowTests.cs` 资源释放场景 | 保留验收用例 | Phase 4/5 GDI/handle soak |
| ADAPT | `Hotkeys/HotkeyManager.cs` | 狭窄 Win32 实现可移植到桌面适配器；补非法组合、冲突、释放测试；确认代码权属后才复制 | Phase 4 |
| ADAPT | `Ocr/WindowsOcrEngine.cs` 中缩放与框映射思路 | 实现 OcrProvider，把 confidence 缺失保留为 null，去掉语言包硬依赖和 PNG 热路径 | Phase 5 |
| REFERENCE | `ContinuousTranslationService` 会话编号/取消/重试 | 新任务统一 session/document/revision；原计时器和整区域哈希不可当架构核心 | Phase 2/5 |
| REFERENCE | `OverlayWindow` 的 window styles、`RegionSelector` | 验证鼠标穿透/不抢焦点；改窗口跟踪、DPI 变换、自排除捕获 | Phase 4/5 |
| REWRITE | `TextUtil`、`ITranslator`、`TranslationCache` | 缺语义、span、上下文、provider profile；必须按共享契约重建 | Phase 1/2 |
| REWRITE | `AppConfig`、`TranslatorFactory` | `AppConfig.Save:53` 把含 Key 的对象明文序列化；Factory 缺凭据自动 MyMemory。新系统 secrets 用 OS vault，离线模式绝不自动出网 | Phase 2/4 |
| REWRITE | 三个远端 translator | 仅参考 HTTP 适配，新增语言能力、严格 response IDs、敏感 Gate、endpoint 校验、限流/取消；禁止复用逐行协议 | Phase 7 |
| REMOVE | 新系统中的默认 MyMemory fallback、全量异常正文日志、必装英语包流程 | 从未来实现中排除；**不删除旧仓库文件** | Phase 0/7 安全检查 |

具体失败机制：`BaiduTranslator:88–93` 行数不匹配时向每个输入填整个结果，造成重复和错框；`LlmTranslator:64–66` 行数不符仍 Success，无实体校验；`LlmTranslator:55` 把 API 响应体放入错误，可能回显内容；`Logger.Error:17` 写完整异常，缺脱敏。连续翻译在 `key == _lastTranslatedKey` 时直接返回，文字相同但位置改变不会更新框。截图未看到覆盖层捕获排除逻辑，存在识别自身译文的风险，属于源码推断，须 Phase 5 真实复现。慢 OCR 调用不真正可中断时 `_busy` 会阻塞新会话，需 worker deadline。

未读取 `%APPDATA%\DeskTranslate\config.json`，没有断言现存凭据泄露。旧仓库未见 LICENSE，复用具体代码前确认归属与许可；使用思想和自写测试不等于取得重分发许可。

[修改前逐文件 SHA-256](../research/evidence/legacy-source-before.json) 与交付时重新比对证明被跟踪源文件未改；Git 状态再次核验。隔离副本为 NOT PRODUCTION CODE，已用新项目 `.gitignore` 排除。
