# 16 — Benchmark / KPI

**本次所有新模型与产品性能结果均NOT_MEASURED。** 旧单测912ms不能作为翻译延迟。以下是实验设计、初始预算和冻结方法。

## 测量环境

记录CPU型号/核心/线程、RAM、GPU/VRAM/driver、OS build/arch、display/DPI、power mode、温度/供电、runtime/model SHA、quantization、context/batch、线程数、网络模式。Windows CPU-only参考机为4核/16GiB档，GPU参考机为≥8GiB VRAM/32GiB档；Android选择6GiB/8GiB两档真机；Apple按实际提供设备记录。档位是实验设计，不是已验证最低配置。

首次run包含下载以外的冷启动；每组合5次cold、30次warm，首轮预热单列。长测试30分钟与Phase13 2小时；浏览器50,000字和动态20updates/s；屏幕1080p与4K/mixed DPI；subtitle至少60分钟分层语料。统一同一source与seed，禁止不同beam/VAD参数不披露对比。

## 指标 / 实验目标

| 指标 | 起止/单位 | 初始实验预算（非宣传承诺） |
|---|---|---|
| DOM initial scan | document稳定→视口segments ready，p50/p95 ms | p95≤100ms；单slice≤8ms，long task>50ms单列 |
| Incremental scan | mutation→dirty segments ready | p95≤50ms；不随整页长度线性重扫 |
| Text translation | dispatch→accepted response，分queue/infer/guard | 256 source tokens CPU Lite p95≤2s；context大模型独立记录 |
| OCR | dirty ROI稳定→text/bounds ready，含pre/postprocess | 1080p ROI p95≤500ms起步，4K单独profile |
| ASR partial | 已标注speech onset→首有效partial显示 | p95<1s实验目标 |
| ASR final | 标注utterance end→FINAL accepted | p95≤1s实验目标，另报端点等待 |
| Stable Chinese | 对应语义chunk末音频sample→可读FAST/final | 1–2s量级实验目标，FAST/FINAL分别报 |
| Overlay render | RenderPlan accepted→下一paint可见 | p95≤33ms；定位误差≤4物理px实验目标 |
| ASR实时率 | processing wall time / audio duration | RTF<1是实时必要Gate，目标≤0.7保留并发余量 |
| RAM/VRAM | 全进程tree峰值与steady | 不超过profile可用budget80%；OOM必须可恢复 |
| Idle/soak | 静止ROI与2小时运行 | 相同内容不重复translate；warm后RSS/handle无持续线性增长 |
| Mobile | 增量耗电、thermal state、CPU/内存 | 30分钟不进入持续严重thermal；测对照差异，不编造% |

实验预算未达到时定位capture/queue/VAD/ASR/translation/render；可换更小已许可模型、暂停refine、减少P1预取，不削弱代码保护/隐私。Phase7在真实硬件明确profile正式门槛、样本数和结果，未达预算要解释并公开可接受范围；不能仅为了让门槛绿而事后降低目标。需要实质范围变更时记录ADR和未满足的原目标。

## 质量与性能联合选择

先满足Protection/Precision/Recall/语义质量，再在达标模型里选最小延迟/内存；OCR量化前后CER/小字分层对比；ASR比较WER、静音hallucination、revisions字符/秒、duplicated/missing utterances；NMT比较技术/字幕/正文分层，不能只看总体均值。

统计报告p50/p90/p95/max、置信区间/样本量、失败/timeout占比，timeout计入失败而不删样本。不得把Nemotron80ms chunk当80ms中文字幕延迟，不将官方Paddle inference-only数字当端到端。

## 输出契约

每次benchmark产出`environment.json`、`samples.jsonl`、`summary.json`、人工观察记录与授权截图。sample记录runId、gitCommit、modelDigest、profileId、corpusId、stage timings、quality status、resource peaks、errors；不存真实用户content。runner给非零退出码表示Gate失败。报告能按revision复现；用户页只展示实际测过的推荐档，不显示无意义开发参数。
