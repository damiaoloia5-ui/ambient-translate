# 08 — Windows 全局翻译

WPF/.NET10 shell，C#采集/UIA适配，Rust broker Core，C++推理worker，独立native HWND overlay。最低正式验证面为受支持Windows11 x64；老Windows10与ARM64分列兼容实验。技术依据见 [研究](04-technology-research.md)。

## Structured text first

用户先选窗口/区域。如果已安装扩展且对应浏览器页面参与当前session，用DOM结果（只通过已授权扩展映射，不从任意Chromium远程调试口读内容）。否则UIA：在独立MTA worker获取AutomationElement、FrameworkId、ControlType、BoundingRectangle、IsPassword、TextPattern可见范围；非editable ValuePattern与Name作补充。editable/password/secure区域先排除。UIA并非所有Win32、WinForms、WPF、WinUI、Electron、Chromium控件均提供完整文本。

UIA事件+有界树遍历+CacheRequest，500ms单轮deadline、最多2000节点；进程挂起用隔离worker watchdog而非阻塞UI线程。Timeout/empty/unsupported细分：只对无敏感疑虑的不可读区域走用户已授权OCR。权限拒绝/IsPassword不是OCR启动理由，不提权、不启用uiAccess越界。

## 捕获与增量 OCR

首选Windows.Graphics.Capture用户选择窗口，窗口/monitor capability检测；GDI屏幕矩形为受限fallback（会含遮挡窗口，不用于绕过保护）。背景捕获需可见状态、暂停/快捷关闭。黑帧/empty/受保护失败报告UNKNOWN_OR_PROTECTED，不能仅凭黑图认定DRM。

帧预处理mask自身浮层、敏感区域、光标；图像仅RAM。ROI分tile（初始128px），低成本差异→合并dirty rect→稳定150ms→局部det/rec→与track文本fingerprint比较。文字框移动但文字不变只更新geometry；内容改变增加revision。周期低频校验补偿均值哈希漏检（初始2s，仅活跃ROI），静止状态降低采样；不做100ms全屏OCR。

同一source window+text track保留source provenance/UIA覆盖mask；UIA/OCR不重复覆盖同一区域。不能只用文本hash判断位置，必须windowEpoch+trackId+geometryVersion。滚动/resize/move/DPI变化更新变换并丢弃旧frame结果。

Provider：portable Paddle OCR（v6与v5比较）为普通硬件候选；Windows.Media.Ocr仅已可用时选择；Windows AI OCR仅NPU/API探针通过时启用。OcrProvider输出line/word polygon、confidence或null、scale/crop，不能伪造confidence。识别精度、small text、暗色屏、混排分别评估，不用文档OCR总榜取代screen UI测试。

## Overlay

每monitor对应DPI-aware top-level HWND，WS_EX_NOACTIVATE/TOOLWINDOW、置顶、透明与鼠标穿透；需要交互的控制bar是独立窗口。使用DIP布局与物理像素transform，支持负坐标、多屏不同DPI、旋转、HDR/缩放的截图变换。目标窗口最小化/关闭/锁屏/切桌面立即隐藏。

策略：安全纯文本可视觉覆盖（不写目标App文本），复杂/窄UI用bubble/side panel；关键按钮/焦点/光标附近避让；译文宽度溢出换双语侧栏，不能缩到不可读字号。独占全屏、反作弊游戏可能不支持overlay；无注入/Hook，明确提供side panel或unsupported。

自身排除捕获在可用时使用官方window display affinity并验证；不把该flag当安全边界。失败时切换与overlay无重叠的side panel，不依赖隐藏/显示闪烁循环。局部遮挡时过期框隐藏，不能贴到不同App上。

## Gate / 证据

UIA测试矩阵包含自有Win32/WinForms/WPF/WinUI及可授权Electron/Chromium应用；每类型记录可读性、框与权限状态。屏幕fixture字号8/10/12/16/24px，100/125/150/200%混合DPI；移动/缩放/重选窗口100次无陈旧覆盖；鼠标穿透实际点击计数正确，无焦点抢占；10分钟静止ROI无重复翻译；30分钟GDI/handles/RAM不持续增长。真实捕获只用合成测试窗口，截图证据不得带用户私密画面。
