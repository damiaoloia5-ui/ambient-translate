# Android 产品路径 P2 计划 —— 对齐 Windows P0 的干净安装标准

日期：2026-10-01。前置：Windows P0 完成、鸿蒙 P1 完成（设备 Gate 全 PASS）。
纪律同前：分阶段独立 commit、每阶段真 Gate、诚实记录。

## 目标（唯一）

普通 Android 用户干净安装 APK → 打开 App → 播放英文内容 →
点击"开始字幕" → 屏幕出现实时中文字幕 → 正常停止、重新开始、切换内容。
无 IDE、无 adb 依赖（测试驱动可用 UIAutomator/adb 但不替代产品组件）、无 fake。

## 现状盘点（2026-10-01 代码审查）

**已有（P8-P10 资产，全部可复用）**：
- 引擎全链：MicrophoneSource/PlaybackCaptureSource → SileroVad →
  KaldiFbank → ZipformerAsrEngine（int8）→ SubtitleStateMachine →
  PartialTranslationScheduler → OnnxNmtEngine（Rust core UniFFI 分词）
- SubtitlePipeline 编排（注入式，全链 JVM/instrumented 已验）
- 两个 FGS（SubtitleCaptureService=mediaProjection 内录 /
  MicrophoneSubtitleService=麦克风）+ 通知停止
- 模型打包在 assets（干净安装即可用，首次拷贝到 filesDir）
- OverlayWindowController / SubtitleOverlayRenderer

**差距（对照 Windows P0E 标准）**：
1. 主页是 Reader（URL 输入框为主角），字幕是二级入口
2. SubtitleStartScreen 只有"播放内录"按钮：麦克风模式的服务存在
   （MicrophoneSubtitleService）但**没有接 UI**，且该服务**只起前台
   通知，没有接 SubtitlePipeline**（不采集不识别）
3. UI 有工程措辞（"实时字幕 (P10)"）
4. 无应用内"停止字幕"回路（只能通知栏停）
5. Overlay 渲染器与服务的连接未确认
6. 干净安装 E2E 从未做过（P10 用的是 instrumented 注入腿）

## 阶段

- **P2A 产品主页**：实时字幕一键直达（主页第一按钮"开始字幕"），
  双源选择（设备播放内录 / 麦克风），人话状态，去工程措辞；
  应用内停止。UI 面向"看视频加字幕"的普通人。
- **P2B 麦克风产品路径接通**：MicrophoneSubtitleService 真正接
  SubtitlePipeline（MicrophoneSource → pipeline → overlay renderer）；
  RECORD_AUDIO 运行时请求在 UI 层完成（服务保持拒绝即停）。
  Gate：**ANDROID-MIC-E2E-01**（模拟器：主机外放英文 → 麦克风模式 →
  overlay 出中文 → 停止 → 重开）。
- **P2C 内录产品路径**：现有 playback 路径 + 主页入口；模拟器上
  由 App 内播放英文（MediaPlayer）验证自有播放可录。Gate：
  **ANDROID-PLAYBACK-E2E-01**（App 播英文 → 内录模式 → overlay 中文）。
- **P2D 干净安装收口**：release APK（debug 签名本地可装）、
  uninstall→install→冷启动→权限授予→E2E；回归（JVM 36+instrumented）
  Gate：**ANDROID-PRODUCT-E2E-01** + APK 清单（路径/大小/SHA256/vcs 一致）。

## 风险登记

1. 模拟器麦克风是否转发主机音频（Android qemu 通常转发——与鸿蒙
   不同；实测定论）
2. targetSdk 36 FGS 语义（API 36 模拟器）——麦克风 FGS 需 RECORD_AUDIO
   先授；内录需 MediaProjection 同意对话框（UIAutomator 可驱动）
3. 模拟器 x86_64 上 int8 NMT 性能（P10 记录 RTF 0.172 JVM——够）
4. overlay 权限（SYSTEM_ALERT_WINDOW）需要设置页授权——产品路径
   需处理（首次引导）；若模拟器拒绝则用应用内字幕视图兜底并如实记录

## Git 纪律：同 P0/P1。Fake 只允许存在于测试（InjectedPcmSource 是
instrumented 测试腿，不进生产路径）。
