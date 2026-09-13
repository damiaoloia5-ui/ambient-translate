# 17 — Planning 1.1.1 Dependency DAG

Phase 0–13 是管理编号，工程按真实依赖调度。可以一次只执行一个就绪节点，不要求同时开发所有平台。任务明细见[执行计划](ZCODE_EXECUTION_PLAN.md)，机器可检查的边集合见[依赖数据](execution-dependencies.json)。

```mermaid
flowchart TD
  P0 --> P1 --> P2
  P2 --> DOM["P3-DOM: reusable contract / renderer"]
  DOM --> P3["P3 Chrome / Edge"]
  P2 --> P4
  DOM --> P4
  P4 --> P5
  P4 --> P6
  P2 --> P6
  AUDIO["ASR / VAD runtime + model + license; audio corpus"] --> P6
  P2 --> M["P7A-Mobile shared subcapabilities"]
  M --> A["P7A model manager / benchmark / profiles"]
  P2 --> A
  A --> B["P7B desktop engineering quality"]
  P3 --> C["P7C Firefox"]
  B --> D["P7D human release quality: per desktop scope"]
  M --> P8 --> P9 --> P10
  P2 --> P8
  P2 --> P11["P11 iOS / Safari"]
  DOM --> P11
```

## 工程依赖与子 Gate

| Phase / 子 Gate | 必须具备的工程输入 | 保留的验收证据 |
|---|---|---|
| P0 | 用户指令、目录核验 | 按章程消费既有明确init授权，不重复询问；无授权才询问；异常目录暂停 |
| P1 | P0 | Core契约、native/WASM一致、≥400独立标注段 |
| P2 | P1 | Decision/Context/Glossary/Quality/Privacy/TM、CPU NMT及最小installer真实离线闭环 |
| P3-DOM | P2 | P3内共享DOM contract/renderer/TranslationSegment、schema、CAS/revision/epoch稳定成果先通过；不是整个Chrome/Edge验收 |
| P3 | P3-DOM | Chrome/Edge真实扩展、native companion、动态DOM/原文恢复 |
| P4 | P2 PASS + P3-DOM PASS | WPF/IPC/设置/托盘/崩溃恢复；完整P3 Chrome/Edge Gate不阻塞本阶段 |
| P5 | P4 | UIA优先、授权OCR、DPI/多屏/安全字段拒绝 |
| P6 | P4 PASS + P2 Core PASS；ASR/VAD runtime/model/license与audio corpus前置满足 | 合法音频、流式ASR、双阶段字幕、CPU fallback；与P5平行 |
| P7A-Mobile | P2 | 7A可提前完成的共享manifest/license/hash、原子安装/回滚、provider capability/profile格式、benchmark输入输出schema；不要求桌面UI或移动真机成绩 |
| P7A | P2 + P7A-Mobile | 完整Shared Model Manager / Benchmark Infrastructure / Runtime profiles；模型及平台profile按scope记录，不等真人评审 |
| P7B | P2 + P7A；被测功能已有实现 | Desktop Translation Quality工程测试；Web scope消费P3，Windows screen/subtitle scope消费P5/P6。未实现scope是NOT_RUN，不能伪造P7B全范围PASS |
| P7C | P3 | Firefox独立真实浏览器Gate，不依赖7B/7D或Windows字幕 |
| P7D | 相应P7B profile及被测平台功能 | ≥100段+50字幕句独立双语盲评、发布质量证据，按Windows/ChromeEdge/Firefox适用profile分别记录；相同revision/model可引用共享评审，不冒充覆盖其他profile |
| P8 | P2 + P7A-Mobile | Android Reader + native Core/Provider；不依赖Firefox或Desktop人工盲评 |
| P9 | P8工程输入 | Android全局文本/OCR；OEM真机、政策与权限子Gate单列 |
| P10 | P9工程输入 | Android字幕；真实捕获/拒绝、mic同意、thermal性能Gate |
| P11 | P2 + P3-DOM | iOS/Safari，不依赖P10；Mac/Xcode/iPhone/签名/SDK availability按Apple子Gate记录 |
| P12 | 下表对应平台输入 | 每个平台独立release review |
| P13 | 对应P12平台包/证据 | 每个平台独立hardening，再汇总报告 |

## 状态与阻塞传播

Planning 1.1.1只修正Windows工程依赖：P3-DOM分出完整P3 Web与P4 Windows Foundation；P4分出P5 Screen Translation和P6 Live Subtitle。P5的OCR/UIA/tracking/portable OCR license/screen-capture失败不阻塞P6；P6的ASR/VAD/audio capture失败也不阻塞P5。P6可选择复用已通过验证的P5 overlay improvement，但基础显示使用P4已验收overlay，不等待P5整体Gate。

机器数据的entryPrerequisites明确保留P6-ASR-VAD-RUNTIME-MODEL-LICENSE和P6-AUDIO-CORPUS：前者涵盖CPU可用runtime、准入模型和确切许可，后者涵盖合成/授权音频及测试环境。规划工具的engineering readiness=READY只表示依赖已满足，不代表该功能已PASS或release READY_TO_REVIEW。缺任一本阶段前置仍不可进入。

工程子Gate使用 PASS / FAIL / BLOCKED_EXTERNAL / NOT_RUN。消费具体契约/模块的任务必须等待该输入真实通过；不要求该模块所在Phase全部平台子Gate通过。例如P9可消费P8已验证的Core/Reader工程输入，但缺失的P8真实设备验收持续挂在Android发布必需清单中。每次证据须记录scope、revision、依赖证据ID、未过子Gate与受影响平台；不能把“允许编写后续代码”记录成前置Phase整体PASS。

7D缺真人→7D对应scope=BLOCKED_EXTERNAL，仅阻断相应桌面release quality；7A/7B/7C与Android/iOS无该工程依赖。Android某OEM/商店/人工测试缺失只阻塞对应Android子Gate，不阻塞P11。Apple资源缺失只阻塞对应Apple子Gate，不阻止Windows/Web/Android发布准备。共享Core出现硬保护/隐私回归则沿实际受影响依赖传播，不因分支自治而放行。

## Per-platform release / hardening

| Release Gate | 工程证据 + 必需发布质量 | Hardening |
|---|---|---|
| P12-Windows | P4、P5、P6、适用7A/7B、7D-Windows；JSON显式保留P5与P6，防止拆分工程依赖时漏掉屏幕发布验收 | P13-Windows |
| P12-ChromeEdge | P3、适用7A/7B、7D-ChromeEdge；companion按实际分发闭包验收，不强制依赖WPF/screen/subtitle | P13-ChromeEdge |
| P12-Firefox | P7C、适用7A/7B、7D-Firefox；native companion分发闭包 | P13-Firefox |
| P12-Android | P8–10所有声称功能、7A-Mobile、Android独立人工质量/真实OEM/政策证据 | P13-Android |
| P12-iOSSafari | P11所有声称功能、Apple独立人工质量/SDK/真机/entitlement证据 | P13-iOSSafari |

各平台还必须具有Protection Accuracy、Sensitive 0-egress、ProtectedSpan exact restore、revision/epoch stale-response rejection、secure field rules、DRM restrictions、license HOLD处理、真实设备/浏览器、performance evidence、release signing及供应链证据，原[测试门槛](15-testing-strategy.md)数值不变。

每个P12平台只取 READY_TO_REVIEW / BLOCKED_EXTERNAL / NOT_READY：全部必需证据合格才READY_TO_REVIEW；存在已知失败、未实现或NOT_RUN为NOT_READY（同时保留外部blockers）；仅缺外部资源为BLOCKED_EXTERNAL。READY_TO_REVIEW仍需发布者最终授权，不自动上传。受限版本必须事前冻结并公开scope，不能事后去掉失败项来美化成绩。

P13按平台执行hardening，更新该平台最终release状态；其他平台阻塞不影响它完成加固或提交发布审阅。始终生成aggregate report列出五个平台真实状态；只有用户明确选择“全平台统一版本”时才计算 Cross-platform Aggregate Gate，按同一状态规则合并，并记录选择及版本范围。汇总报告不是默认统一发布屏障。

本轮无产品Gate已通过。模型/设备/SDK/签名/真人评审按阶段获得实际证据后再判断；重要tag单独确认，不自动push。
