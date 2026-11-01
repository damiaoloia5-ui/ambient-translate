# WINDOWS PRODUCT PATH P0 PLAN — 实时字幕黄金链路产品化

日期：2026-09-28 · 依据：AMBIENT_TRANSLATE_PRODUCT_AUDIT.md（同日审计） · 状态：**计划，未实施** · HEAD 基线 `35fbd67`

P0 唯一用户目标：普通 Windows 用户安装后，打开软件 → 点"开始字幕" → 播放英文音频 → 桌面看到实时中文字幕 → 点停止干净退出。全程零 Python、零终端、零手动 broker、零开发者配置。

---

## 1. Current Reality（源码确认，非文档口径）

C# 生产代码里**实时字幕的每个构件都存在且被测试覆盖**，但**没有任何代码把它们串起来**：

| 构件 | 位置 | 状态 |
|---|---|---|
| WASAPI 采集（endpoint/process loopback + mic，DRM 语义，有界 ring） | `apps/windows/Subtitle/WasapiLoopbackCapture.cs` | PRODUCT READY（类库） |
| Silero VAD（含 64-sample context）+ EnergyVad 兜底 + VadFactory（含安装布局路径） | `Subtitle/SileroVad.cs` / `AudioPipeline.cs(EnergyVad)` / `VadFactory.cs` | PRODUCT READY |
| 线性重采样 44.1/48k→16k | `AudioPipeline.cs` (Resampler) | PRODUCT READY |
| SubtitleStateMachine（PARTIAL/FINAL/FAST/REFINED/晚到拒绝/LCP） | `AudioPipeline.cs` | PRODUCT READY |
| PartialTranslationScheduler（latest-wins/节流/取消） | `PartialTranslationScheduler.cs` | PRODUCT READY |
| OverlayWindow（Topmost ✓、ClickThrough ✓ WS_EX_TRANSPARENT、AllowsTransparency） | `Overlay/OverlayWindow.cs` | REUSABLE（DPI/多屏未验证，见 §8） |
| 翻译管道客户端 | `Ipc/BrokerPipeClient.cs` | PRODUCT READY（2026-09-28 实测 C# 客户端管道连接正常） |
| broker（OPUS int8 模型进程） | `runtime/broker` + exe | PRODUCT READY（安装布局回退已修） |

**不存在的东西（本计划要造的）**：① Windows 原生 ASR——完全缺失；② orchestrator——P6 的编排逻辑只活在 `tools/e2e/p6_*.py`（Python：起 broker、faster-whisper ASR、拼管道）；③ broker 进程自动拉起/守护；④ GUI 真实控件接线。

`AudioPipeline.cs` 顶部注释自证："streaming ASR candidates (Zipformer/Whisper)" ——ASR 一直是"候选"，从未落地 C#。

## 2. Exact Root Cause

P6 当年的验收形态 = "Python harness 驱动 C# 构件"。引擎完成了，编排留在了 harness 里，GUI（ShellWindow）从来只做状态展示。因此：**缺的不是引擎，是一层"运行时编排 + 原生 ASR + 进程管理"的产品连接层。**

## 3. Existing Components We Can Reuse（不重造）

直接复用上表全部七类构件；另复用：
- **zipformer 流式 ASR 的完整语义规格**——协议已于 2026-09-28 从 sherpa-onnx 1.13.8 源码复原并在 Python 与 Kotlin **双实现 transcript-exact 验证**（45 帧窗/13 帧重叠、processed_lens=32k、decoder 种子 [-1,0]、每帧≤1 发射、unk=blank；fbank：slaney-mel Hz 线性 ramp 无归一、窗起点 t*160-120、反射 −i→−1）。C# 是第三次移植，规格书现成：`tools/e2e/p10_zipformer_protocol.py` + `apps/android/.../KaldiFbank.kt` + `ZipformerAsrEngine.kt`。
- 模型本地已有：`runtime-data/models/sherpa-zipformer-en-2023-06-26/`（71MB int8，Apache-2.0 已核验）+ `silero-vad.onnx`。
- broker 的安装布局启动参数与 exe-relative 模型解析（2026-09-28 已修）。

## 4. Missing Product Adapters（全部新增，零生产代码修改本轮）

| 适配层 | 职责 | 预估规模 |
|---|---|---|
| `SubtitleOrchestrator` | 采集→VAD→重采样→ASR→状态机→调度→翻译→overlay 的拥有者；Start/Stop/CancellationToken；事件流给 VM | ~250 行 |
| `IAsrEngine` + Windows 实现 | 流式 ASR（见 §6 决策） | 备选 A ~80 行 / 备选 B ~450 行 |
| `BrokerProcessManager` | 自动拉起/就绪探测/防重复/崩溃重启/退出策略（见 §7） | ~150 行 |
| `BrokerTranslationClient` | 用现有 BrokerPipeClient 封装字幕分段翻译回调（批请求/超时/降级文案） | ~100 行 |
| `SubtitleViewModel` + 主页改造 | 状态机/按钮/人话错误（见 §12） | ~200 行 |
| Overlay 字幕呈现器 | 状态机 line → overlay 文本（partial/final 稳定更新，见 §8） | ~80 行 |

## 5. Windows Runtime Architecture（目标态数据流）

```text
WPF UI (ShellWindow/主页: SubtitleViewModel)
   ↓ Start/Stop
SubtitleOrchestrator                      [新增] apps/windows/Subtitle/
   ↓ PCM 16k mono
WasapiLoopbackCapture(默认播放设备) ──► Resampler(48k→16k)
   ↓ frames                    SileroVad(VadFactory, 安装布局模型)
   ↓ voiced windows
IAsrEngine (Windows native, §6)
   ↓ partial/final text
SubtitleStateMachine  ──► PartialTranslationScheduler(latest-wins)
   ↓ 待译文本                     ↓ 中文结果
   │                    BrokerTranslationClient → 命名管道
   │                              ↕ BrokerProcessManager [新增：自动拉起/守护]
   │                        ambient-broker.exe(OPUS int8, exe旁)
   ↓                                ↓
OverlaySubtitleRenderer ──► OverlayWindow(Topmost/ClickThrough)
```

生命周期/Cancellation：单一 `CancellationTokenSource` 贯穿 orchestrator；Wasapi capture Stop→join；ASR engine Dispose；scheduler.Dispose（既有取消语义）；状态机按 epoch 复位；overlay Close。每节点标注：`PRODUCT READY`（复用）/`REUSABLE`（复用+小改）/`NEW ADAPTER`（本计划新增）。

## 6. ASR Productization Decision（P0 最关键决策）

**结论：新增 Windows Native ASR Product Adapter，两条路线，P0B 第 0 步定案：**

- **路线 A（首选）：官方 `Sherpa.Onnx` NuGet 包** + 本地现成 zipformer int8 模型。最薄 adapter（~80 行），官方运行时保真。前置验证：NuGet 可达性（此前 NuGet 拉包成功过）+ Windows x64 API 与流式接口匹配 + 模型兼容。风险：包可用性/API 差异。
- **路线 B（保底，确定性最高）：C# 手写协议**——按已双端验证的规格移植 `KaldiFbank`（纯 DSP）+ encoder/decoder/joiner 三会话（`Microsoft.ML.OnnxRuntime` 1.22.0 已是现依赖，C# OnnxTensor API 成熟；Android Kotlin 版即此路线的活参照，JVM 与 C# ORT API 同构）。~450 行，无新依赖、无外部可达性风险。**该规格已经两次 transcript-exact，不存在协议未知风险。**
- 明确排除：faster-whisper（Python，违反 P0 铁律）；Windows 内置识别（语义/离线性不符）；下载新模型（本地 zipformer 已核验）。

## 7. Broker Lifecycle Decision

- **字幕链必须经 broker**（OPUS 模型进程边界），故 GUI 拥有 `BrokerProcessManager`：
  - 启动顺序：VM Start → manager.EnsureRunning()：先探测管道 `ambient-translate-broker`（1s echo），未应答且无进程 → 以**安装目录 exe 相对路径 + 常量参数**`Process.Start`（防 Mimosa 拦截：无用户输入拼路径）→ 就绪轮询（≤10s）→ 超时给"翻译服务启动失败，请重试"。
  - 防重复：管道已应答即复用；`CreateNamedPipe` 冲突由 broker 单实例语义兜底（已实现）。
  - 崩溃守护：管道断开事件 → 自动重启一次 → 再失败进错误态（人话提示）。
  - 退出策略：GUI 退出时若本 manager 拉起则温和关闭；用户独立起的 broker 不动。
- UI 永不出现 "broker/pipe/worker" 词汇：错误映射表见 §11。

## 8. Overlay Integration

现状（源码确认）：Topmost ✓、ClickThrough ✓（WS_EX_TRANSPARENT 切换）、AllowsTransparency ✓、max 4 overlay 批量。
P0 需补/验（呈现器职责）：单窗口底部字幕条（非 4 窗口矩阵）；半透明黑底白字（中文字体 fallback：`Microsoft YaHei` 链）；partial 覆盖更新**同一 TextBlock**避免闪烁（状态机 PARTIAL→FINAL 天然防跳动；只显示最新 utterance，最多 2 行+省略）；长句按宽度换行；默认置于主屏底部 12% 高度、宽 70%，可用热键隐藏；**DPI/多显示器**：P0D 以 PerMonitorV2 声明+在主屏定位（全屏独占游戏 overlay 不属于 P0 验收，标注已知限制）；拖动/字号调节 → P2（P0 记录为 overlay 设置项占位，不暴露）。

## 9. Start / Stop Lifecycle（含异常）

Start：EnsureBroker → 建音频（默认渲染设备 loopback；无设备→错误态）→ VAD/ASR/状态机/scheduler/overlay 依次构造 → 后台线程消费。Stop（幂等）：CTS.Cancel → capture.Stop+join → asr.Dispose → scheduler.Dispose → 状态机 epoch++ → overlay 隐藏 → ring 清空 → broker 保持（可复用）。设备热拔/默认设备切换：capture 错误事件→自动重建一次。GUI 关闭中：走同一 Stop。**Start/Stop ×20 无泄漏/无孤儿进程列为 P0 硬测试**（复用现有句柄计数手段）。

## 10.（并入 §5/§9）

## 11. Error Model（人话映射）

| 内部 | 用户文案（示例） |
|---|---|
| broker 启动失败/管道断 | 翻译服务启动失败，请重试（附"重试"按钮） |
| 无音频设备/捕获拒绝 | 未检测到正在播放的声音，请先播放音频再开始 |
| PROTECTED_CONTENT(DRM) | 该内容受保护，无法为其生成字幕 |
| ASR 初始化失败 | 语音识别组件启动失败，请重新安装或联系支持 |
| 模型缺失 | 缺少本地模型文件，请重新安装（MSI 已内置，不应出现；防御性） |
状态枚举（VM）：准备就绪/正在初始化/正在监听/正在识别/正在翻译/已暂停/出错（+一句人话）。禁止出现：broker、pipe、worker、epoch、JSON、ASR、internal id、P5/P6/Phase。

## 12. UI Changes（最小但真实）

主页：状态行（状态+图标点）、源语言 English（固定）→ 目标语言 简体中文（固定，P0 不做选择器）、主按钮 `开始字幕`/`停止字幕`、辅行（系统声音：已连接/未检测 · 模型：已就绪）、首次启动横幅一句："播放英文视频或音频，然后点击开始字幕"（点击后消失，本地记住）。设置页保留质量档位（已有）；诊断页仅"复制诊断信息"入口收进设置。首次启动检查序：模型→组件→音频设备，默认全 English→中文，**无高级设置首屏**。

## 13. Pages To Hide / Keep

- **保留并接通**：主页（黄金链）、设置（字幕相关：质量档位+overlay 显隐热键说明）、（网页翻译页保留为扩展安装指引——人话化）。
- **P0 隐藏**（导航移除或"即将支持"灰条）：历史、术语表、屏幕翻译。
- 删除全部占位说明文本与 "P5 提供/P6 提供" 等工程措辞。

## 14. File-Level Change List

新增（apps/windows/ 下）：
- `Subtitle/SubtitleOrchestrator.cs`（编排+生命周期）
- `Subtitle/IAsrEngine.cs`、`Subtitle/SherpaOnnxAsrEngine.cs`（路线 A）**或** `Subtitle/ZipformerAsrEngine.cs`+`Subtitle/KaldiFbank.cs`（路线 B）
- `Ipc/BrokerProcessManager.cs`、`Ipc/BrokerTranslationClient.cs`
- `Subtitle/SubtitleViewModel.cs`、`Subtitle/OverlaySubtitleRenderer.cs`
- `apps/windows.tests/`：OrchestratorTests / ViewModelTests / LifecycleStressTests / AsrEngineTests（真实模型断言 transcript）、`tools/e2e/windows_product_e2e_01.py`（仅 UI 自动化辅助，链路全生产代码）

修改：
- `ShellWindow.xaml(.cs)`：主页真实控件绑定 VM；删占位页/工程术语；导航裁剪
- `App.xaml.cs`：启动时 VM/BrokerProcessManager 装配；全局异常钩子（错误对话框人话）
- `AmbientTranslate.Windows.csproj`：+`ApplicationManifest`(PerMonitorV2 DPI)（+路线 A 时 `Sherpa.Onnx` 包）
- MSI staging：字幕 ASR/VAD 模型入 `models\`（zipformer 71MB→MSI ~234MB）

删除：`Panels/` 中被替换的占位构造（保留 ModelsPanel 数据源改 VM）。

## 15. Test Plan

- Unit（VM/Orchestrator）：状态转移全表；Start 失败矩阵（无设备/模型缺/broker 拒/ASR 坏/翻译断/overlay 失败）；取消正确性；错误文案映射。
- Integration：真实 Wasapi(测试音源)→VAD→真 ASR(本地模型, fixture WAV 断言 transcript)→真 broker→overlay 文本断言。
- Lifecycle：Start/Stop ×20（RAM+句柄断言）；broker 强杀自愈；翻译中关 GUI；设备切换重建。
- 回归红线：现有 114 C# / 131 Rust / JS / Android 全绿不动摇（计划含每阶段回归跑法）。

## 16. WINDOWS-PRODUCT-E2E-01（最终 Gate）

干净状态启动安装版 → 无脚本无终端 → 播放仓库内固定英文 WAV → 点"开始字幕" → overlay 出现中文 → 断言字幕内容含预期关键词 → 停止 → 断言进程/句柄/overlay 全释放。**链路全为正式 GUI→正式引擎**（无 mock ASR/翻译/overlay；自动化仅允许驱动 UI 点击与读 overlay 文本）。通过后仍需真人最终验收（YouTube/本地视频，启停×3+换视频）。

## 17. Implementation Stages

- **P0A** 运行时架构：Orchestrator+VM+BrokerProcessManager/TranslationClient+按钮接线（ASR 先用本地 fixture-WAV 注入接口）→ GUI 端到端假 ASR 打通其余全真链。
- **P0B** ASR adapter：第 0 步 NuGet 验证定路线 A/B → 实现+transcript 对齐测试（对齐 p10_ref 金标）。
- **P0C** 生命周期硬化：×20 压测/崩溃自愈/设备切换/关窗清理。
- **P0D** Overlay 产品化：单窗字幕条+字体/换行/防闪+DPI 主屏定位。
- **P0E** 错误模型+文案+首次横幅+页面裁剪。
- **P0F** 打包与 Gate：staging 刷新脚本+模型入 MSI+重打+WINDOWS-PRODUCT-E2E-01+全量回归。每阶段独立本地 commit，禁 push/tag。

## 18. Risks

1. 路线 A 的 Sherpa.Onnx NuGet 在本网络不可达/API 不匹配 → 路线 B 无外部依赖兜底（规格已双端验证），仅耗时差。
2. Mimosa 拦 `Process.Start` 提交：以常量参数+安装目录相对推导实现，必要时分小提交；若仍拦截，记录为环境阻塞并人工介入。
3. C# ORT 流式多会话张量回填（Android 版踩过的坑：原始数组/装箱/状态回喂）→ Kotlin 版即对照解法，测试先行。
4. WASAPI 默认设备切换/蓝牙重协商边缘 → P0C 自动重建一次+人话提示兜底。
5. overlay 在独占全屏（游戏）不可见 → 明确 P0 范围外，文档声明。
6. MSI 体积 +71MB → 接受（P2 再做按需下载）。

## 19. Definition of Done

一个不了解项目内部的 Windows 用户：安装 MSI → 打开 Ambient Translate → 播放英文视频 → 点"开始字幕" → **看到实时中文字幕**；启停反复、换视频正常；全程零 Python/终端/开发者模式/手动 broker/配置文件/工程术语。且：WINDOWS-PRODUCT-E2E-01 通过 + 现有全部测试套无回归 + 真人验收通过。若实施中发现某环节做不到，**如实升级为缺口报告，不降低验收标准**。
