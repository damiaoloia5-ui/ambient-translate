# 02 — 产品需求与边界

以下是设计支持范围；只有通过对应 Phase Gate 才能在产品 UI 标为 Supported。运行时能力按当前 OS、授权、来源和模型动态计算。

| 场景 | 设计状态 | 用户行为/成功结果 | 明确边界 |
|---|---|---|---|
| Chrome/Edge 常规网页 | Supported | 按站点启用，视口自然语言翻译；原文/译文/双语无刷新切换 | 不改代码、输入值和 URL |
| SPA、虚拟列表、open Shadow DOM | Partially Supported | 增量发现、节点 revision 校验；测试通过的站点进入兼容列表 | 持续冲突时改 side panel |
| cross-origin iframe | Partially Supported | 分 frame 授权、独立 document epoch | 不用父页面权限假定任意 frame 可读 |
| closed Shadow DOM、canvas、PDF viewer、浏览器内部页 | Partially Supported / Unsupported | DOM 无法获取时解释；用户可选 Windows 截图 | 内部页禁止注入；不穿透隔离机制 |
| Windows UIA | Partially Supported | 选窗口后优先读可访问文本、框和语义 | 自绘控件、权限较高的窗口可能不可读 |
| Windows OCR | Partially Supported | 用户选窗口/区域，脏区识别，浮层跟随 | 密码/安全桌面/受保护窗口禁止采集；不保证游戏覆盖 |
| Windows 系统/进程音频 | Partially Supported | 用户选择来源后实时字幕 | 进程树不等于浏览器 tab；保护音频不能捕获 |
| Android Reader | Supported | 分享或粘贴 HTTP(S) URL → WebView → DOM Core | 登录态由 WebView 自己管理，不搬运浏览器 Cookie |
| Android 全局文本/OCR | Partially Supported | 显式启用 Accessibility 或单次 projection，显示状态 | OEM、secure windows、Play 审核限制 |
| Android 字幕 | Partially Supported | 可捕获 UID 音频或另行同意的麦克风 | 目标 app 可拒绝，不保证所有视频 |
| iOS Safari/Reader | Supported | Safari extension、分享/Reader | 需 Safari 权限，extension 后台生命周期有限 |
| iOS 系统捕获 | Partially Supported（实验） | 按现代 SDK/runtime 能力启用受控 capture | 不等于任意 App 悬浮显示 |
| iOS 任意 App 全局 overlay、DRM bypass | Unsupported | 清楚提示并提供受支持入口 | 不用 PiP、后台播放等伪装系统权限 |

## 用户流程

首次打开：说明本地处理 → 硬件检测 → 推荐 Lite/Balanced/Quality 模型包（大小与许可可见）→ 下载前确认，或导入已校验离线包 → 选择 Web/屏幕/字幕 → 仅在调用能力时请求权限。没模型时提供安装入口，不能悄悄转云。断网不影响已经安装的基础模型。

桌面信息架构：Home / Web Translation / Screen Translation / Live Subtitle / History（默认关闭）/ Glossary / Models / Settings / Diagnostics。Quick Control 提供翻译与字幕独立开关、来源/目标语言、模式、暂停及立即关闭全部采集。状态区区分下载、授权、排队、模型预热、来源不可读、保护阻止、无声音、过载。

| 模式 | 改变的策略 |
|---|---|
| General | 常规自然语言，句/段上下文 |
| Technical | 命令/标识符保护、Software/CS/Networking 术语 |
| Academic | 公式引用保留、章节上下文、严谨文体 |
| News | 人名组织名一致性、日期数字保护 |
| Subtitle | speaker/session 上下文、长度与显示截止时间 |
| Game | 短 UI/对白优先；anti-cheat 场景降级 side panel |
| Learning | 双语默认、可手动选词；不自动保存历史 |

默认 proper noun 保留或按术语表双语显示；“Settings”按钮是否双语由 UI label policy 决定，命令等硬保护不可被用户术语强制翻译覆盖。

## 必须拒绝的过度承诺

Structured text first；读取失败不自动扩大权限或采集范围。任何来源的密码框、支付/OTP/密钥内容不进入 provider/context/TM。云端困难句升级需已有独立同意。UIA 读取控件不意味着可以原位写控件值。实时字幕不等于录音保存。Supported / Partially Supported / Unsupported 与 Unknown（尚无设备证据）都要展示原因码。
