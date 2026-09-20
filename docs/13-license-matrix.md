# 13 — LICENSE_MATRIX

核查日期2026-09-11。此表区分许可证已由本次官方页面确认与精确分发物尚未冻结。`CANDIDATE` 不是生产许可。软件license不自动覆盖模型、数据、SDK、转换后的权重；所有UNKNOWN一律禁止进入release bundle。

列中“有条件”表示必须随pin后的原许可、NOTICE、修改说明及适用限制执行；不是法律授权结论。最终商用签核由发布责任人完成，计划不替其接受click-through条款。

| Name | Version / 状态 | License | Commercial use | Redistribution | Modification | Model redistribution | Attribution | Risk / Decision |
|---|---|---|---|---|---|---|---|---|
| Rust toolchain/std | Phase0锁stable+SHA | 常见MIT/Apache双许可，精确包复核 | 有条件 | 有条件 | 有条件 | n/a | 保留原许可 | CANDIDATE；工具链不全打入应用 |
| UniFFI | Phase1锁版本 | MPL-2.0候选，锁版时核对全文 | 条件准入 | 保留许可 | 修改覆盖文件需按MPL处理 | n/a | 文件级notice | 不把生成绑定与runtime许可混同 |
| .NET10 / WPF | 10 LTS，当前官方patch10.0.12；SDK另pin | MIT代码/微软二进制与SDK条款分别审查 | 条件准入 | 按自包含runtime许可 | 按源码许可 | n/a | third-party notices | Phase4签核，不能分发完整Windows SDK |
| Windows SDK / OS OCR / AI APIs | 功能probe后锁SDK | Microsoft专有组件条款 | 依条款 | 不复制OS模型 | 通常不适用 | 不自行重分发系统模型 | SDK/OS要求 | 系统能力adapter，不捆绑OS language pack |
| MSVC / VC runtime / CUDA可选依赖 | Phase2/6精确toolset及redist | 各厂商工具与redistributable协议 | 按协议 | 只分发明确许可redist | 不预判 | n/a | 对应notice | 完整开发工具包不打入产品；精确DLL闭包P12核验 |
| Kotlin / Compose / AndroidX | Phase8 BOM/lockfile | Apache-2.0候选，各依赖复核 | 有条件 | 有条件 | 有条件 | n/a | LICENSE/NOTICE | Android SDK/Play条款另列 |
| Android SDK / Play | Phase0/12当期 | 专有SDK/商店协议 | 按协议 | 不分发SDK本体 | 受限 | n/a | 商店声明 | policy review必过 |
| Swift / SwiftUI / Apple SDK | Phase11 Xcode版本 | Swift开源部分与Apple专有framework区分 | 按协议 | 按Apple分发协议 | 受限 | n/a | 相关notice | signing/entitlement外部Gate |
| TypeScript / Vite | Phase0 lock | Apache-2.0 / MIT候选 | 有条件 | 有条件 | 有条件 | n/a | 原license | transitive dependencies完整扫描 |
| ONNX Runtime | **1.22.0 锁定 (2026-09-20)**：NuGet nupkg 内 LICENSE.txt 实测=MIT，commit f217402 | **MIT 已从分发物核验** | 有条件 | 有条件 | 有条件 | n/a | notice | CUDA/DirectML/CoreML EP另核；当前仅CPU EP |
| CTranslate2 | 文档4.8.2；二进制pin待Gate | MIT候选 | 有条件 | 有条件 | 有条件 | 不授予模型许可 | notice | 转换器/运行时一致；候选 |
| SentencePiece | Phase2 exact commit | Apache-2.0候选 | 有条件 | 有条件 | 有条件 | tokenizer随模型复核 | notice | 字典也登记 |
| llama.cpp | Phase7 exact commit | MIT（官方repo） | 有条件 | 有条件 | 有条件 | GGUF继承原模型许可 | notice | 量化不消除模型限制 |
| faster-whisper | Phase6 exact version | MIT（官方repo） | 有条件 | 有条件 | 有条件 | 不授予Whisper之外模型许可 | notice | Python benchmark可用，发行包另审 |
| whisper.cpp | Phase6 exact commit | MIT（官方repo） | 有条件 | 有条件 | 有条件 | 权重另列 | notice | example不是所有依赖许可 |
| sherpa-onnx | Phase6 exact release | Apache-2.0，官方LICENSE已看 | 有条件 | 有条件 | 有条件 | 模型另列 | LICENSE/NOTICE | 候选准入 |
| Zipformer模型 | 明确English artifact或2023-02-20双语对照 | **UNKNOWN：具体权重未完成清查** | 未批准 | 未批准 | 未批准 | 未批准 | 查原训练/发布者 | HOLD；必须先清权，否则选许可明确Whisper小模型 |
| Whisper large-v3-turbo / base/small | exact HF revision待冻结 | MIT（官方model card/repo） | 有条件 | 有条件 | 有条件 | 有条件 | 原license | 通过质量/导出Gate后候选 |
| Nemotron English0.6B | 2026-03checkpoint | NVIDIA Open Model License | 官方card称可商用；按条款 | 有条件 | 有条件 | 有条件 | 原协议/notice | 自定义许可；HOLD until全文+artifact签核 |
| Nemotron3.5 streaming0.6B | 2026模型；exact revision待冻结 | OpenMDW-1.1，官方card+许可页已看 | 有条件 | 有条件 | 有条件 | 有条件 | license/notice | 不能沿用上一行许可证 |
| PaddleOCR代码 | 文档3.7/main观察 | Apache-2.0，官方LICENSE已看 | 有条件 | 有条件 | 有条件 | 不自动覆盖全部weights | LICENSE/NOTICE | 候选 |
| PP-OCRv4 mobile det+rec weights | **2026-09-20 准入 (un-HOLD)**：ch_PP-OCRv4_det_mobile.onnx (SHA256 d2a7720d…) + en_PP-OCRv4_rec_mobile.onnx (SHA256 e8770c96…) + en_dict.txt | 上游 PaddleOCR Apache-2.0，RapidAI/RapidOCR Apache-2.0 机械转换，modelscope.cn 分发 | 有条件 | 有条件 | 有条件 | 有条件（保留原许可+NOTICE） | LICENSE/NOTICE | provenance 完整记录于 models/manifests/ppocr-en-mobile-ocr.json；hash 双向核验(modelscope元数据+本地重算)一致；P5 DEFAULT provider |
| Tesseract 5 / traineddata | 未选入默认shortlist | 精确版本/语言数据未核验 | 未批准 | 未批准 | 未批准 | 未批准 | 需原repo与data许可 | HOLD，重新研究后才可替代已选OCR |
| Silero VAD | Phase6精确模型/commit | MIT（官方repo），artifact复核 | 有条件 | 有条件 | 有条件 | 有条件 | 原license | 转换ONNX/hash单列 |
| OPUS-MT en-zh | 原卡2020-07-17；HF revision待锁 | Apache-2.0，官方card已看 | 有条件 | 有条件 | 有条件 | 有条件 | card/license/数据来源说明 | baseline候选；OPUS训练数据权利风险独立记录 |
| MADLAD400-3b-mt | exact revision待锁 | Apache-2.0，官方card已看 | 有条件 | 有条件 | 有条件 | 有条件 | license/model card | 候选，不把数据集全部判成Apache |
| Qwen3-4B-Instruct-2507 | 名称固定checkpoint系 | Apache-2.0，官方card已看 | 有条件 | 有条件 | 有条件 | 有条件 | 原license/model card | 不推广到全部Qwen型号 |
| TranslateGemma4b-it | exact revision待锁 | Gemma Terms | 依自定义条件 | 依再分发条款 | 依条款 | 依条款 | notices/使用限制传递 | HOLD直到条款接受与签核 |
| NLLB distilled600M | model card current | CC-BY-NC-4.0 | 商业默认禁止 | NC条件 | NC条件 | NC条件 | attribution | EXCLUDE from commercial product |
| DeepL/Azure/Cloud BYOK | 用户选择API/profile时锁定 | 服务合同，非模型许可 | 依订阅/合同 | 不分发模型/Key | n/a | 不可 | terms/privacy | 默认禁用；留存/训练用途/地区条款未知则不启用该profile |
| SQLite | Phase2 native version | public domain候选 | 允许前须核对分发包 | 同左 | 同左 | n/a | 附说明 | 加密插件有独立许可，默认不引SQLCipher |
| Playwright / Vitest / xUnit | Phase1/3锁版；旧测试xUnit2.9.2 | Apache-2.0 / MIT / Apache-2.0候选 | 工具用 | 按license | 按license | n/a | notice | 不打包浏览器测试binary进产品 |
| 本次原创golden文本 | seed-v1 | 项目自产测试材料，随项目权属管理 | 不引第三方语料限制 | 项目发布许可决定 | 同左 | n/a | provenance=self-authored | 不是宣称公共领域 |
| 未来录制音频/背景音乐 | 每asset单独ID | **UNKNOWN未提供** | 未批准 | 未批准 | 未批准 | n/a | 作者/授权/用途 | HOLD；录制同意/演员授权/音乐授权齐备才入benchmark |
| Common Voice / LibriSpeech /影视片段等外部数据 | 未选用、未下载 | 按确切数据集/版本逐项查 | 不预判 | 不预判 | 不预判 | n/a | attribution | 默认不纳入发布；不可把影视内容当免费测试集 |

## 机器可执行准入规则

Phase0建立每项依赖的`license evidence`字段；首次下载/复制前必须非UNKNOWN，manifest包括name、exactVersion/revision、licenseURL、licenseDigest、commercial、redistribution、modification、modelRedistribution、attribution、risk、decision、reviewedAt。上表“候选/待复核”均不能通过release gate。模型卡许可确认不等于已审查依赖闭包。

Phase12从所有lockfile、native DLL、模型manifest生成SBOM和THIRD_PARTY_NOTICES，逐项比对包内容。未声明二进制、缺权重notice、NC进入商业构建、custom-license尚未接受、已知不可接受漏洞均阻断。普通工程可继续其他已准入路径；无法清权的可选模型移出发布白名单，不通过改license字段绕过。

主要依据：[Paddle LICENSE](https://github.com/PaddlePaddle/PaddleOCR/blob/main/LICENSE)、[sherpa LICENSE](https://github.com/k2-fsa/sherpa-onnx/blob/master/LICENSE)、[Gemma条款](https://ai.google.dev/gemma/terms)、[OpenMDW](https://openmdw.ai/license/1-1/)、上表各model的[官方来源登记](research-sources.md)。未声称已完成法律审查或当前包漏洞检查。
