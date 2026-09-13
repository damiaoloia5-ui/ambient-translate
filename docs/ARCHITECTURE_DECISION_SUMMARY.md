# Architecture Decision Summary

日期：2026-09-11。研究后决定，产品尚未实现。

| 领域 | 决定 | 首次证明 |
|---|---|---|
| 工程 | 新ambient-translate monorepo；旧DeskTranslate原位只读；按已明确的目录限定授权init，不重复询问；本轮不init | P0 |
| 产品 | Web / Screen / Subtitle三个一级能力；en→zh-Hans首发但契约BCP47 | P1/2 |
| Core | Rust语义、WASM/C ABI/UniFFI复用，不含平台IO/GPU | P1 |
| 输入 | DOM→UIA/Accessibility→经授权OCR；敏感拒绝不可fallback绕过 | P3/5/9 |
| Translation | CT2 OPUS CPU基线先，context模型后比测；offline/balanced/quality与云同意分离 | P2/7 |
| OCR | v6与v5 portable候选，Windows旧OCR和NPU新OCR按能力可选 | P5 |
| ASR | 真流式与Whisper滚窗同场比较；partial/final和Fast/Refine分层 | P6 |
| Windows | WPF.NET10 + native HWND；用户级broker/worker隔离 | P4 |
| Browser | Chrome/Edge MV3、TS DOM + Rust WASM、native companion；Firefox后续 | P3/7 |
| Android | Compose/WebView +共享Core；Reader先，再全局/字幕 | P8–10 |
| iOS | SwiftUI/Reader/Safari，基础min17；iOS27官方capture示例为独立实验 | P11 |
| 隐私 | RAM缓存默认，持久TM/History分别opt-in；模型下载不是文本上云 | 所有Phase |
| 许可证 | 每个权重/字典/runtime/artifact独立准入；未知禁止发布，NLLB NC排除商用 | P2/5/6/12 |
| 发布 | 本地Gate先，无账户/支付依赖；真实设备/签名缺失如实标外部阻塞 | P12/13 |

模型性能与API设备能力仍待实现期实测，但每项都有明确候选、测试、失败处理和负责Phase。详见 [完整架构](03-system-architecture.md) 与 [ZCode执行计划](ZCODE_EXECUTION_PLAN.md)。
