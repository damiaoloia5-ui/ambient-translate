# 10 — Android

Kotlin + Jetpack Compose + WebView；Rust Core经UniFFI同步API复用，耗时工作在dispatcher；minSdk29为规划产品线。2026-09-11核查的Play规则要求新应用/更新自2026-08-31起target API36或更高，因此本计划targetSdk最低36，compileSdk≥targetSdk，Phase0冻结实际工具版本、Phase12再查政策。先Reader，再Global，再Subtitle，禁止同时实现三套。[Compose官方](https://developer.android.com/develop/ui/compose/documentation)、[目标API当前规则](https://developer.android.com/google/play/requirements/target-sdk?hl=zh-CN)

## Reader（Phase8）

接收ACTION_SEND URL、粘贴URL、应用内输入地址。仅http/https，URL parser拒绝javascript/file/content危险导航；不下载执行任意代码。WebView加载网站本身按正常浏览器行为联网；“不上传网页翻译内容”不等于网站不联网。允许登录但隔离Cookie/WebStorage，退出可清理，不导入其他浏览器凭据。

注入共享DOM扫描/renderer模块，Kotlin只桥接typed messages。bridge校验当前origin/document nonce、message size与方法allowlist；子frame不继承主frame特权，不暴露广义addJavascriptInterface文件/设备方法。避免在不可信页面公开具有特权的对象。导航/SSL错误撤销bridge，不能忽略TLS错误。Rust context和quality与desktop相同；native本地NMT经ORT Mobile（导出/量化验证），不能把云key当Reader前置。

## Global（Phase9）

独立说明页说明读取哪些屏幕文字、只为翻译、不默认上传/存历史；用户主动同意后引导系统Accessibility启用，显示持续状态和立即停止。不是专为残障用户的工具就不声明`isAccessibilityTool=true`。Play需准确permission declaration与演示视频，不能用免责声明代替审核。[当前Google Play政策](https://support.google.com/googleplay/android-developer/answer/10964491)

AccessibilityService限用户选择app allowlist，读取AccessibilityNodeInfo/window tree、text/contentDescription/bounds；先过滤password、editable、sensitive。只读，不点击、不执行手势、不代用户更改权限。事件合并处理，节点重用用window epoch+generation校验；本地节点引用及时释放。Accessibility overlay不抢输入、不模仿系统安全窗口。服务被禁用立即清buffer、取消翻译并移除overlay。

可读性不足时显示MediaProjection选择；Android14+默认让用户单app sharing；旧系统只能全屏时明示范围并由用户同意。每session独立系统授权，不复用失效token；声明正确mediaProjection foreground service类型/权限，注册onStop，只有授权后创建VirtualDisplay。onStop/锁屏/进程杀死/方向和分辨率变化正确释放Surface/ImageReader、旧frame不得渲染。[官方MediaProjection](https://developer.android.com/media/grow/media-projection)

FLAG_SECURE、安全/支付/密码页面、工作配置文件限制不可绕过。若OCR fallback无法可靠排除敏感窗口，只允许用户单次选定非敏感区域，不自动持续全屏。无Accessibility授权而采用projection时悬浮显示若需SYSTEM_ALERT_WINDOW必须独立解释/授权，否则用应用内结果。两种overlay来源分离，不捆绑开权限。

## Subtitle（Phase10）

AudioPlaybackCapture要求RECORD_AUDIO、MediaProjection授权、同user profile且播放方policy允许；按UID/USAGE_MEDIA/GAME/UNKNOWN允许集合过滤。不能捕获语音通信等未允许usage，不承诺电话翻译。捕获静音不代表确定拒绝；被禁止时提示原因与mic入口，用户再授权。Android媒体捕获permission不等同mic实际正在监听，UI显示当前来源。[官方说明](https://developer.android.com/media/platform/av-capture?authuser=19)

真流式本地小模型优先，Zipformer/sherpa验证arm64；不能强制加载desktop大模型。用共享PARTIAL/FINAL/quality/context算法。电量低/热状态上升降低OCR频率、暂停refine/预取，持续恶化停止并提示；后台限制/OEM kill后不偷偷恢复projection或mic。

## 设备 Gate

API29、34、当前稳定target各有模拟器基础测试；至少2台不同厂商真实arm64设备验证授权、撤销、旋转、锁屏、multi-window、投屏停止、后台/省电/热限制、音频允许/拒绝两个自有fixture app。记录型号、OS build、API、RAM、thermal状态。模拟器不能代替真实音频/电池/overlay Gate。Play审核失败时可交付Reader限定商店构建；内部允许构建也保留同样同意/安全边界，不将侧载当绕过政策。

Planning 1.1：P8依赖P2+7A-Mobile共享子能力，随后P8→P9→P10按实际工程输入推进。Desktop真人7D/Firefox不是进入条件；缺OEM/商店/人工测试只标对应Android子Gate，真机/质量/性能/许可发布门槛保留，不阻塞iOS。
