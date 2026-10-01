# HarmonyOS NEXT (ArkTS 纯血鸿蒙) 移植路径 P1 计划

日期：2026-09-30。前置：Windows P0 已完成（E2E PASS，HEAD e0901e4）。
本计划沿用 WINDOWS_PRODUCT_PATH_P0_PLAN.md 的执行纪律：分阶段、独立 commit、
每阶段真实 Gate、诚实记录（不隐藏失败与未完成项）。

## 执行状态（2026-09-30 checkpoint）

- **P1A HOS-SKELETON-01 PASS**（commit 4b01f75）：手写工程 + hvigor headless
  （本地插件 tgz）+ 模拟器装未签名 HAP + uitest 树验证。模拟器为
  HarmonyOS 6.0.0.130 / API 22（用户经 DevEco 下载启动）。
- **P1B HOS-CORE-01 PASS**（commit bf4963b）：Rust core NAPI 双目标交叉编译，
  分词与桌面逐 id 一致。两个加载根因：.so 缺 DT_NEEDED libace_napi.z.so；
  napi_set_named_property 需要 NUL 结尾 C 串。
- **P1C 转换链全通**（commit 4e58311，tools/harmony/convert_nmt_models.py）：
  zipformer 三件套一次转换成功（fp32 源，hf-mirror k2-fsa）；opus-mt 经
  IsNaN→Not(Equal)（极性修复）+ decoder 三项手术 + 内联后 onnxsim 定形
  （外挂数据会被 onnxsim 损坏）。桌面三重验证：动态协议 == 填充协议 ==
  汇编者发布未使用变量的警告。（与 CT2 broker 逐字一致）。Silero VAD v5
  嵌套 If 不可转 → EnergyVad 降级（P2 项）。
- **P1C 破局（commit 8df8a59）**：20+ 轮设备判别实验定位——@ohos.ai.mindSporeLite
  ArkTS 绑定层的 predict() 对真实生产图永不返回（缺陷在其错误路径；1 算子
  小模型正常）。**MindSpore NDK C API（libmindspore_lite_ndk.so）从 Rust NAPI
  库直调完全可用**：手术版 fp32 encoder build 364ms + 全 130 算子推理
  ok:true 9081ms。wq8 量化 .ms 在 C API build 即败（转换器量化 bug，暂用
  fp32）。算子电池/尺寸/深度/onnxsim 全部无罪。最后一个 decoder 探针触发
  应用冻结看门狗被杀（主线程同步推理）→ 推理必须放 Rust 工作线程（下一步：
  napi async work + nmtTranslate 全量移植已验证的填充协议 + HOS-NMT-SMOKE，
  zipformer 同路线）。


## 目标（唯一）

普通华为设备用户安装 Ambient Translate HAP → 打开 App → 播放英文内容 →
点击"开始字幕" → 屏幕出现实时中文字幕 → 可以正常停止、重新开始、切换内容。
全部推理在本机离线完成（不联网、不配服务、无 fake）。

## 环境盘点（2026-09-30 实测）

- DevEco Studio 6.0.2.670 @ D:/Huawei/DevEco Studio（含 jbr、tools）
- HarmonyOS 6.0.2 SDK，**API 22**（ets/js/native/toolchains/previewer 齐全）
- Native SDK：llvm 工具链 + musl sysroot（aarch64/arm/x86_64-linux-ohos 三目标），
  **libmindspore_lite_ndk.so + C 头文件随 SDK 附带**，另有 libneural_network_runtime.so
- hvigor + hvigor-ohos-plugin、ohpm、bundled node v18.20.1（headless 构建可行）
- 本地手机模拟器镜像（Huawei_Phone，x86_64）已部署 @ D:/Huawei/Emulator
- ArkTS 侧 Kits：MindSporeLiteKit(@ohos.ai.mindSporeLite)、multimedia.audio
  (AudioCapturer 支持 SAMPLE_RATE_16000 直采)、media(AVPlayer)、window、
  backgroundTaskManager
- 本机无 rust ohos target（rustup add 可补，tier 2 官方支持）
- 缺：mindspore converter_lite（需 pip mindspore-lite 或独立包）；真机（无华为手机）

## 参考实现（apps/android，P10 已验证）

字幕栈 ~1300 行 Kotlin：PcmRing / KaldiFbank(201) / ZipformerAsrEngine(177) /
SileroVad(115) / SubtitleStateMachine(121) / PartialTranslationScheduler(96) /
SubtitlePipeline / AudioSources×2(麦克风+回放采集) / overlay。NMT 引擎
OnnxNmtEngine(157 行，decoder 无 KV-cache 重喂前缀，协议简单)。Rust core
(translation-core + spm) 经 UniFFI 供 Kotlin 调用（分词/决策/会话，纯 Rust 无 C++ 依赖）。
模型资产 183MB：zipformer int8(71MB) + opus-mt ONNX fp32(110MB) + silero(2.3MB)。

## 架构决策

| 决策点 | 选择 | 理由（含放弃项） |
|---|---|---|
| 应用形态 | ArkTS UIAbility + 声明式 UI | 纯血要求；Compose→ArkUI 映射直接 |
| 推理运行时 | **MindSpore Lite**（首选；ArkTS Kit 或 native .so 双路） | 一方支持、随 SDK 附带；放弃 onnxruntime-ohos 源码构建（重、非官方包）作为 B 线 |
| 模型格式 | ONNX → converter_lite → mindir | 三个模型全部转换 + SMOKE 验证；zipformer 控制流是最大风险 |
| Rust core 接入 | cargo --target *-unknown-linux-ohos + 手写 NAPI 胶水（sysroot node_api.h） | spm/决策逻辑不重写（保证与桌面一致性）；UniFFI 不支持 ohos |
| 音频源 | AudioCapturer 16k 单声道麦克风（首版） | Android 同款路径；系统内录(AVScreenCapture 内录)列为 P1E 增强验证项 |
| 后台/常驻 | ContinuousTask(麦克风) + 应用内字幕条 | 悬浮窗(SYSTEM_FLOAT_WINDOW 需 ACL)列为增强 |
| 打包 | hvigor CLI headless + 调试证书(hap-sign-tool) + 确定性 staging（复用 P0F 模式） | 不依赖 IDE GUI |

## 阶段与 Gate（P1A–P1F）

- **P1A 骨架**：手写 DevEco 工程结构，hvigor CLI 构建 unsigned→signed HAP，
  模拟器安装并启动显示主页。Gate **HOS-SKELETON-01**：HAP 构建成功 + 模拟器
  `bm install` + 启动 + 页面出现"实时字幕"按钮。
- **P1B Rust core on OHOS**：rustup add 两个 ohos target；translation-core+spm
  交叉编译；NAPI 胶水暴露 tokenize/decide 接口；打进 HAP libs 并在模拟器上调用。
  Gate **HOS-CORE-01**：fixture 句子分词 round-trip 与桌面 Rust 输出一致。
- **P1C 推理 SMOKE**：converter_lite 转 silero/zipformer/nmt 三模型；模拟器上
  用 fixture PCM/WAV 喂推理。Gate **HOS-ASR-SMOKE**（transcript 与桌面
  transcript-exact 基线一致）与 **HOS-NMT-SMOKE**（fixture 英→中译文非空且与
  Android 基线一致）。任一失败 → 启动 B 线（onnxruntime ohos 源码构建）并如实记录。
- **P1D 字幕管线**：AudioCapturer→PcmRing→VAD→ASR→StateMachine→Scheduler→
  NMT→UI 事件流（纯逻辑从 Kotlin 逐文件移植 + ArkTS 单测）。
  Gate **HOS-PIPELINE-01**：fixture PCM 直喂全链，出现英文 partial 与中文行。
- **P1E 产品化**：主页开始/停止按钮 + 人话状态 + 字幕展示页；权限流
  （麦克风授权）；模拟器播放英文音频（AVPlayer）→ 采集 → 字幕。
  Gate **HOS-PRODUCT-E2E-01**：模拟器安装 → 播英文 → 点"开始字幕" → 出中文 →
  停止 → 重开 → 再出。（模拟器音频回路若不通，退而记录 host-mic 外放方案并
  把内录/真机标记为未完成。）
- **P1F 打包与回归**：确定性 staging（模型+libs+HAP，SHA256 清单）、
  全量回归（C#/Rust/JS/Android 不退化 + 新增 ArkTS 测试）、最终报告
  （对齐 Windows P0 报告格式，未完成项不隐藏）。

## 风险登记

1. **zipformer→mindir 转换失败**（流式控制流）→ B 线 onnxruntime-ohos；若 B 线
   也失败，P1 交付 VAD+NMT+管线 + ASR 用转换可行的更小流式模型，如实标记。
2. 模拟器 x86_64 的 NMT 性能（fp32 无 cache 重喂）可能慢 → 记录真实延迟不重构
   （对齐 PERF 纪律）；真机数字待真机。
3. hvigor headless 签名 → hap-sign-tool 自签调试证书；模拟器可能接受特定
   签名配置，实测后记录。
4. converter_lite 获取（pip mindspore-lite）网络风险 → 镜像/重试。
5. **无真机**：真机 Gate（音质、性能、悬浮窗权限）明确标记未完成。

## Git 纪律（同 P0）

每阶段独立本地 commit；禁止 push/tag/release/商店上传。Fake 引擎仅允许存在于
测试目标。最终报告含：每阶段 commit、各 Gate 逐步骤证据、真实延迟、HAP
路径/大小/SHA256/一致性、用户实际能做什么、未完成项、唯一下一阶段建议。


## 最终状态（2026-10-01，P1F 收口）

**设备 Gate 全部 PASS**（API 22 模拟器）：
- HOS-SKELETON-01 ✓（4b01f75）
- HOS-CORE-01 ✓ 分词逐 id 一致（bf4963b）
- HOS-NMT-SMOKE ✓ 译文=桌面=broker 逐字（6e9118f；本日复验 match=true）
- HOS-ASR-SMOKE ✓ 转写=桌面逐字（bf58724：根因 int64→int32 降维）
- HOS-PIPELINE-01 ✓ 音频→ASR→NMT→中文 全链（f2af326）
- 实时管线（P1D）代码完成：权限→采集→流式识别→按词增量翻译→字幕卡
  （1b4bd1c/befd1c6）——**被模拟器虚拟麦克风阻断**（不给应用音频输入；
  promise+callback 双形式验证）。真人 Gate 待模拟器音频输入设置/真机。

**HAP 记录（P1F）**：apps/harmony/entry/build/default/outputs/default/
entry-default-unsigned.hap；2,235,105 字节；
SHA256 76acfc028adcc5c031f595bcd341ca718ff243d9a69670411fa4372b0b7a8f58；
模型不打包（2.2MB 应用 + 首启 Range 分块下载，产品形态）。

**回归（2026-10-01）**：Rust 131/131（workspace 排除 ambient-napi-ohos——
该 crate 链接 OHOS-only 符号无法宿主测试，其逻辑由设备 Gate 覆盖）；
JS 20/20；Android JVM 36/36；C# 127/127（soak 除外）。

**未完成（不隐藏）**：实时麦克风 E2E（环境）、真机数字、签名、商店、
Silero VAD（EnergyVad 未接——实时链未启用 VAD，连续流式）、
NMT 166s 长句（模拟器 fp32；按词增量已缓解）。
