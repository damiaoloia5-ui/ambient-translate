# 19 — 发布与运维策略

本地优先、无登录基础版；发布产品与模型包分开版本。软件semver、contract major、模型revision、glossary version、quality policy、compatibility manifest独立。版本tag需用户确认，禁止自动push/上传商店/部署商业后台。

## 构建与包

Windows先出win-x64可运行目录做内部验证，再选择MSIX或签名installer（Phase12根据native messaging注册/升级/用户范围实际验证，首选用户级installer）；WPF自包含runtime遵守分发条款。native host注册仅对应允许extension IDs，卸载移除本应用注册项，不动其他host。ARM64有独立产物和Gate。

Chrome/Edge MV3 ZIP、Firefox XPI、Safari含container/extension；build生成浏览器manifest，禁止远程代码。Android AAB/APK分Reader-only与允许的Global功能manifest，不能把敏感permission隐藏在未说明构建中。Apple使用Xcode archive，entitlement、App Groups、privacy manifest与实际数据流相符。

runtime/模型默认CPU可用，不要求开发者CUDA/Python；GPU可选包逐OS/driver测试，失败恢复CPU。模型第一次准备展示大小、许可证与用途，提供签名离线model bundle；标准发布包不偷偷塞数GB权重。离线能力在模型已安装时验证，说明初次安装网络需求。

## Per-platform release Gate

按[Dependency DAG](17-roadmap.md)分别维护 P12-Windows、P12-ChromeEdge、P12-Firefox、P12-Android、P12-iOSSafari。工程Gate与发布Gate分离：7D缺真人只阻断相应桌面quality/release；Android仍需移动真人评审/真实OEM；Apple缺设备/签名只阻断Apple子Gate。任何一个分支外部阻塞不阻止其他分支制作包、加固、提交发布审阅。

每个平台状态为 READY_TO_REVIEW / BLOCKED_EXTERNAL / NOT_READY；全部必需证据通过才READY_TO_REVIEW，已知失败/未实现/NOT_RUN为NOT_READY并保留externalBlockers，仅缺外部资源为BLOCKED_EXTERNAL。P13按平台加固后再更新最终状态，始终生成aggregate report。只有用户明确选择“全平台统一版本”时才另计算Cross-platform Aggregate Gate；未选择时汇总报告不充当全局发布屏障。

允许继续工程实现 ≠ 允许发布。Protection Accuracy、Sensitive 0-egress、ProtectedSpan exact restore、revision/epoch stale-response rejection、secure field rules、DRM restrictions、license HOLD、real-device requirements、performance evidence、release signing requirements及原数值阈值全部保留。声明scope事前冻结；不能事后移除失败功能来冒充完整平台通过。

## 必需发布证据

所有声称Supported的平台/功能必须附revision-specific证据：unit/integration/E2E、真实浏览器/设备、translation quality、性能profile、授权与隐私网络测试、SBOM/license/漏洞审查、安装/升级/卸载。未提供lint/typecheck/test/build脚本不得写通过。

供应链扫描联网不可用时不能报无漏洞；本次legacy NU1900只证明查询失败。正式release必须修TLS/证书链/访问配置再查或使用明确日期/来源的离线数据库并披露时效，不能关闭安全检查消除warning。

署名/模型许可/合法测试数据、商业名称清查、隐私声明、商店permission declaration、必要开发者签名均是外部Gate。缺账户/证书/真机时产物保持unsigned/internal，明确BLOCKED_EXTERNAL；不要求用户为普通编译错误反复确认。

Android手机新应用/更新按本次政策需target API36+（2026-08-31生效），发布时重查。另查[Android developer verification官方时间表](https://developer.android.com/developer-verification)：本次页面列2026-09-30起在巴西、印尼、新加坡、泰国参与商店实施、之后继续扩展。Phase12须按实际目标地区/商店核对开发者身份及App注册状态；不能把“侧载APK”当永远免注册或绕过验证的分发方案。该工作属于发行，不给本地翻译增加登录需求。

## 更新、回滚、清除

更新签名和hash双检、原子版本目录切换，保留上一已验证版本；DB migration先备份加密数据并有前向兼容/回滚测试，禁止reset/drop数据恢复。模型更新用兼容manifest切换，不在活跃session中替换权重；TM按modelVersion自然失效。

卸载询问是否删除用户glossary/TM/history/model下载，默认保留用户数据；删除路径只允许本应用root内验证过的路径。Clear Cache/TM/History立即生效，key清除后无法恢复内容应提前告知。诊断导出为脱敏包，用户预览才保存/分享。

Phase13做两小时soak、worker崩溃/磁盘满/断网/模型损坏/权限撤销/设备更换/旧版本升级恢复；所有critical/high风险关闭或作为受限能力明确拒绝。用户同意发布后才能上传/推送；本次规划阶段绝不push。
