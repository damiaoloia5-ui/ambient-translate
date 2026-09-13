# 14 — Security / Privacy

## 威胁模型与边界

不可信来源：网页DOM/attributes/iframe、UIA provider、自定义OCR图片、ASR文本、provider响应、模型/词典下载、BYOK endpoint。可信控制面：用户当次授权、OS权限结果、已校验软件与model manifest。页面不能通过“translate this command”变成系统指令；模型输出只作为文本数据，绝不执行shell、URL、HTML、工具调用。

主要资产：屏幕/音频/网页文字、Key/支付与OTP、术语表、TM/历史、模型完整性、用户当前输入与系统可操作性。威胁包含内容外传、恶意网页调用native host、源文本/DOM破坏、模型供应链执行、IPC权限升级、日志泄露、缓存串站和拒绝服务。

## 数据生命周期

| 数据 | 默认 | 例外/清除 |
|---|---|---|
| 原截图/PCM | 内存有界缓冲，不落盘/上传 | 用户明确导出诊断才允许合成/脱敏样本预览后导出；默认禁core dump |
| 页面/屏幕正文 | 当前session RAM | 关来源清；私密窗口永不持久 |
| 翻译缓存 | RAM LRU，session scope | Clear Cache立即清；不将hash声称匿名 |
| 持久TM | 关闭 | opt-in，非敏感FINAL，30天/100MiB初始上限，Clear TM清DB/WAL/索引 |
| History | 关闭，独立于TM | 用户明确开启后按期限保存；关闭不自动删除已有内容，但有清除按钮 |
| API Key | OS Credential Manager/DPAPI、Android Keystore、Apple Keychain | 不进DOM、extension storage.sync、日志或repo；删除profile销毁对应secret |
| 日志/诊断 | error code、耗时、版本、计数 | 无raw URL query/文本/截图/音频/Key；用户预览导出 |

持久TM用OS保护的加密key对value加密；SQLite只是容器，不声称默认加密。browser持久TM涉及可恢复key时用native vault或用户口令派生key；没有安全key方案则browser只保留RAM，不能存plaintext并声称安全。备份不包含secrets/raw媒体；导入/导出glossary不含历史。

## Sensitive Content Gate

adapter先排除password、secure text、OTP/autocomplete one-time-code、credit-card字段及用户编辑值；Core再检测key/private-key delimiters、token patterns、Luhn卡号、secret语境。全部检测在provider/context/cache之前；原内容不为“检查”发送LLM。规则无法100%发现秘密，因此云模式还需来源allowlist、上下文最小化和UNKNOWN拒绝自动出网。

识别SENSITIVE后从目标段和相邻context一起排除；部分遮罩若可能暴露敏感上下文就整段BLOCK。mask不能让截图路径继续读取被UIA判敏感的同一窗口。URL参数可能含token，即使URL受保护也不能上传占位符original；provider只拿占位符，不拿还原表。恢复表只在本地Core拥有。

云授权是独立设置：显示服务名称、endpoint host、拟发送文本范围、context是否携带、地域与供应商保留条款。balanced升级仅在该profile已获同意且scope匹配时允许。Key缺失、429、超额、TLS失败均回本地/原文，不能自动选免费在线服务。用户撤销云权限立即取消请求并清in-flight；已发送内容无法撤回，UI准确说明。

## 技术控制

Native host验证extension origin/IDs、schema、长度、nonce/session。网页不能直接调用宿主或指定可执行路径。named pipe限定当前用户SID且拒绝远程；随机session token不写日志；父进程只启动应用目录内签名/清单中的worker。低权限broker，禁止默认管理员启动。

模型下载HTTPS、签名/hash、允许域/重定向、archive路径穿越/zip bomb限制、磁盘配额；禁止pickle执行或trust_remote_code。BYOK仅HTTPS公网endpoint默认允许，局域网/localhost为用户显式本地服务profile，不通过页面提供URL；阻断file/gopher/metadata地址与跨host携Key重定向。

输入规模、regex匹配数、context、queue、image dimensions、PCM ring、message frame全部有界。FFI拒绝错误长度、UTF-8、double free，panic转typed error。provider响应中的HTML/XSS、Markdown、占位符注入、超长内容、假segment ID均拒绝渲染。

## 隐私验收

在synthetic token/OTP/card/private-key fixtures上，用可计数fake egress与本地HTTP测试接收器证明**0请求、0secret bytes写入任何日志/TM**；再用断网真实模型运行证明基本能力离线。离线packet trace允许用户发起的模型下载/正常网页自身请求，但translation内容连接必须为0，两类网络分开归因。权限撤销/锁屏/source关闭后2秒内capture停止、buffers不可再被消费；对系统不能即时取消的API隔离worker并丢弃输出。

发布前检查浏览器permissions、Android disclosure/Play declaration、Apple privacy manifest/entitlements、数据清除、crash dump、下载/更新签名和供应链。没有账户/遥测后端作为初版前提；若未来新增必须单独ADR与用户同意。
