# 18 — 风险登记

风险负责人为后续执行该Phase的ZCode/发布责任人；本表给出触发证据、动作和残余边界，不用“以后研究”占位。

| ID /级别 | 风险/触发 | 处置与fallback | Gate /残余限制 |
|---|---|---|---|
| RISK01 高 | DOM mutation打断React/Vue状态 | transactional Text.data、稳定窗口、冲突计数后side panel | P3事件/状态/恢复测试；不能覆盖所有页面 |
| RISK02 最高 | 代码/标识符被改 | parser/EXACT span、恢复多重集、guard fail保原文 | P2硬保护100%有限golden |
| RISK03 最高 | 云fallback静默泄露 | offline阻断egress、独立cloud同意、敏感context过滤 | P2/P7隐私0secret egress |
| RISK04 高 | NMT混合占位符损坏/上下文弱 | structured provider或safe subspan，换已许可context模型 | P2/P7质量Gate；不能把安全降级当流畅翻译成功 |
| RISK05 高 | UIA卡死/自绘不可读 | worker deadline、局部授权OCR | P5；权限拒绝不能OCR绕过 |
| RISK06 高 | overlay识别自身/位置错 | source tracking、capture exclusion实测、side panel | P5 DPI/自反馈；exclusive fullscreen受限 |
| RISK07 高 | ASR滚窗延迟/幻觉/中文闪烁 | 真流式比较、VAD、稳定/否定回归、deadline | P6/P7；不保证所有口音/噪声 |
| RISK08 高 | 无可靠DRM拒绝信号 | NO_AUDIO_OR_UNKNOWN提示；明确换源 | P6/P10；不探测/破解保护机制 |
| RISK09 高 | Android Accessibility政策拒绝 | 正确披露/只读/声明；Reader限定商店构建 | P9/P12；侧载不能消除同意规则 |
| RISK10 高 | 手机热/内存导致退化 | 本地小模型、预算、暂停refine、停止capture | P10真机，未测设备不标Supported |
| RISK11 高 | iOS新API发布/availability不明 | P11 SDK编译/feature probe；保持基础minOS | 现代capture默认关闭，不依赖其出基础版本 |
| RISK12 高 | Safari不能承载本地模型 | 先native request/worker预算spike；Reader明确降级 | P11 Safari内联子Gate仍未过 |
| RISK13 高 | 模型license与数据来源不完整 | exact artifact白名单/SBOM；不明模型HOLD，换许可明确候选 | P2/5/6/12，不用代码license替权重license |
| RISK14 高 | 下载/IPC恶意输入执行 | hash/signature、boundedparser、archive path安全、无remote code | P7/P12供应链测试 |
| RISK15 中 | FFI/WASM四平台offset漂移 | UTF8统一、映射、cross-binding golden | P1/P8/P11；不native重复实现 |
| RISK16 中 | TM错误命中/跨站泄露 | context/glossary/profile/version/privacy scope key | P2/P7；hash不当匿名化 |
| RISK17 中 | 工具/SDK缺失导致虚假通过 | 修验证环境；external明确BLOCKED | 本次.NET路径已修，NuGet TLS未修 |
| RISK18 中 | 名称冲突/旧代码版权不明 | 不改工程名；商用清查、旧代码复制前权属确认 | P0/P12；内部代号不等于商标许可 |
| RISK19 高 | 未初始化Git无回退点 | 本轮只写规划；P0消费明确目录限定预先授权，不重复询问 | 未授权才询问；已授权仅目录/worktree/元数据异常或旧库风险暂停，旧库独立 |
| RISK20 中 | 多模型同时抢GPU阻塞字幕 | broker单预算/admission，取消预取，降级Lite | P7并发负载与OOM恢复 |

风险升级规则：硬保护、敏感外传、权限越界、身份错配为stop-ship；吞错/无界重试/把原文替换为错误译文不能接受。商店/签名/设备外部限制只冻结依赖它的发布分支，能独立开展的已有平台加固继续。

新增执行风险：7D人工审阅、Android OEM/商店、Apple设备/签名均需按子Gate标记 BLOCKED_EXTERNAL，禁止把管理编号解释为全局锁。P7A-Mobile→P8、P2+P3-DOM→P11允许独立调度；P12与P13按平台判定。所有受同一Core安全回归影响的分支仍必须停止相应操作/发布，详见[路线图](17-roadmap.md)。
