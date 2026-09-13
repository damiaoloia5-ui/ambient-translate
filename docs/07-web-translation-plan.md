# 07 — Web DOM Translation

路径 `extensions/browser-extension`；共享 `adapters/dom`、`renderers/dom`、Core WASM。P3 Chrome/Edge，P7C Firefox；P11 Safari独立消费P3-DOM共享成果，不等待Firefox。共享语义规则与schema，平台adapter负责manifest、permissions、message lifecycle、transport与storage。[官方 content script 边界](https://developer.chrome.com/docs/extensions/develop/concepts/content-scripts)

Safari独立实现Safari Extension Adapter与Containing App / Native Handler Bridge，并核对lifecycle、entitlement、App Group / Keychain boundary，不直接复用Chrome Native Messaging的host注册/进程模型。实际API与availability在P11按当前Apple SDK验证；见[iOS计划](11-ios-plan.md)。

## 模块职责

DOM Scanner 用 TreeWalker 提取可见段落与 attributes；Semantic Analyzer收集 lang/role/code ancestry；Viewport Scheduler 用 IntersectionObserver 排 P0 当前视口、P1下方2屏、P2其余；Mutation Observer维护脏子树；Queue支持取消/去重；Renderer负责原文账本和冲突回滚。Popup是快速开关，Settings配置站点、语言、模式、glossary、模型和云同意。Content Script不含Key，不直接调用任意网络；Background验证sender与调度，NativeHost只允许正式extension IDs。

初始化扫描分片（初始每片≤8ms）并按语义容器形成segment，不把每TextNode变请求。P0先完成，P1只空闲时处理；P2默认不翻，滚近后晋级。50,000字文档不能打开就全送。batch最多32段且服从provider token/256KiB协议上限；每frame队列有界，离开页面取消。

## DOM transaction

WeakMap储存 node→`{originalText, lastAppliedText, sourceRevision, ownerEpoch, inlineMap}`，本地强引用仅保留活跃交易并有上限。原文指用户页面当前源文本，不是永久锁定首次加载文本。

REPLACE只在 `node.isConnected && expectedRevision && node.data == lastKnownSourceOrApplied` 时写 `Text.data`。不得改 innerHTML/outerHTML、事件节点、输入value或selection容器结构；不搬动链接/按钮。`placeholder/title/aria-label` 独立attribute ledger，跳过editable内容值和password/OTP相关元素，ARIA必须通过读屏验证；不能把原ARIA与可视新中文重复播报。

切回 Original：当节点仍归本次transaction且值等于本扩展写入的文本时恢复original；页面已经自己更新的节点保持其新内容，建立新revision。承诺的是“恢复扩展自己的写入”，不是把React新状态改回旧页。双语块插在安全块级容器邻位，标记扩展ownership/独立样式；行内小按钮用tooltip/side panel，不能撑坏布局。保护 selection、光标与滚动锚点；选择正在进行时DEFER改动。

## 动态与难页

MutationObserver按 record.target 合并脏容器，区分扩展expected writes与页面writes；self-mutation不能再翻译。第三方异步更新必须作为新source处理。Virtual list node recycling依据document epoch+node generation+raw hash，不能依据DOM对象身份命中旧译文。SPA的navigation/popstate/hash/history变化使context epoch失效，结合document/内容变动处理不暴露router内部state。

React hydration和Vue patch期间先等待容器稳定（初值150ms、最大等待1s），不能假定稳定计时就彻底安全。每容器10s内3次patch冲突转bilingual side panel并记录compatibility原因；不反复与framework争抢。Next.js streaming块逐个跟踪。只扫描新subtree或变更段，禁止每次整页重新扫描。

open ShadowRoot独立observer、样式与账本；closed root不hook attachShadow，不支持内联。iframe由匹配到其origin的独立content script处理；frameId/documentId进入scope；无权限展示unsupported frame，不向父frame泄露内容。canvas/SVG path/浏览器PDF内部viewer不假定可读，用户可选择Windows ROI fallback。`translate=no`、用户站点禁用列表优先。

## MV3 / WASM / storage

WASM编译包随扩展交付，CSP按浏览器要求允许本地wasm；禁远程hosted code/eval。初版仅WASM语义，不塞大模型进service worker。worker恢复时用tab/frame/document状态摘要和generation重建任务，页面关闭即清理；storage.session仅限无原文状态ID。持久TM opt-in 用IndexedDB，私密模式只RAM。[native messaging官方协议](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging)

## 验收

至少24本地fixture覆盖原文需求类别，Chrome/Edge各跑一遍：事件click计数不变、React/Vue状态递增正确、表单值/caret/selection不变、原文恢复逐节点相等、code/pre/kbd/samp/URL/版本/公式哈希不变、动态只新段进入provider、框架冲突正确降级、无console/pageerror、拒绝权限不出网。至少5个授权公共页面live smoke，记录URL/浏览器版本/截图，不能把官网抓取静态HTML当真实浏览器通过。测scan long task/heap/context queue，必要时修环境安装浏览器，不以纯unit替代。
