# 09 — 实时字幕协议与体验

一级能力：AudioSource → Capture → Resample → VAD → Streaming ASR → Transcript PARTIAL/FINAL → Context Translation → Fast/Refine → Subtitle Renderer。ASR文字是Core的普通TranslationSegment，时间语义在transcript字段，不能另建绕过质量校验的字幕翻译链。

## 音源与合法边界

Windows用户选择进程树（Edge/Chrome/VLC/other）或system endpoint或microphone。进程选择不等于选一个浏览器tab；多个tab可能共享子进程，UI明确标注“应用及子进程”。官方process loopback minimum build20348；能力探针失败时可由用户选择system，然后仍失败可另行同意mic。[官方示例](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/)

无声音有多种原因：静音/无流/错误进程/捕获不支持/保护。记录NO_AUDIO_OR_UNKNOWN，展示排查，不武断称DRM。保护策略拒绝时停止该来源，不绕过、不hook解密流、不提取视频。不自动从app扩大到全系统，不自动开mic；这些需明确来源选择。[WASAPI保护限制](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording)

Android用UID/usage过滤且必须满足目标app允许PlaybackCapture；用户可另选mic。iOS不承诺任意App音频字幕悬浮，见平台文档。

## Media clock 与 buffering

保留capture原始sample rate/channels，单次高质量resample成provider要求的16k mono PCM（如provider另有要求则显式能力协商）。每chunk带sequence、capture timestamp、sample count、discontinuity；音频单调时钟到session时钟映射，设备切换重开epoch。环形PCM缓冲初始上限30秒，不落盘，VAD删除静音不打乱真实时间戳。

VAD候选Silero；20/30ms帧的capture pacing与ASR chunk独立。partial每200ms至多提交一次，句末silence初值500ms/最大句长15s强制分片（在词边界），为实验参数。ASR耗时导致积压>3秒时降低refine并提示过载；保留FINAL队列，超限明确gap事件，禁止悄悄漏句或以旧字幕冒充当前内容。

## 双层状态机

源状态 `LISTENING → PARTIAL(revision n) → FINAL`；ASR FINAL在同utterance内不可被旧partial回滚。译文状态 `WAITING → FAST(n) → REFINED(n)`，final source可触发一次refine并不改变源FINAL。旧request或低revision输出一律忽略。

连续partial的最长公共token前缀在2次输出且持续≥300ms才标为stable source prefix。目标语言词序可能变化，不能逐词冻结中文前缀；FAST允许整句有限修订，至少400ms显示间隔，标为暂定。否定和句尾关系未确定时宁可延迟关键谓语，不能为了少闪烁永久保留错误意思。

FINAL发出后使用最近FINAL语句、术语/person map做Refine；超过播放显示期限（初始句末3s）则不改已消失字幕，只更新opt-in history内的最终结果。每utterance最多1个最终refine；用户拖动时间/换源清context/partial。取消并不允许旧结果复活。上下文budget统一为最近8句/30秒/1024tokens，最先到达者截断。

speakerId仅在ASR/diarization provider提供有依据的匿名说话人簇时使用，否则为UNKNOWN；不声称从音频识别真实身份。重叠说话先按provider可表达能力保留时间重叠/不确定性；不把混合转录强行分配给某个角色。person/name术语来自已提供文本上下文，不能补造未听到的人名。

## 显示

默认底部双行中文字幕，可显示原文；用户拖动到安全区域、字号/背景透明度/每行长度设置。中文初始每行≤24字，两行，超出拆成时间段而非无界缩字号；分句时不切数字/姓名/保护token。显示按媒体时间而非provider完成先后排序。目标窗口移动或全屏变化后重新定位，支持独立side panel；rendering不卡capture线程。

## 候选评估与验收

真正流式Zipformer/sherpa、Nemotron English/3.5与Whisper turbo+faster-whisper/whisper.cpp的滚窗实现比较；不能把Whisper示例stream程序当模型原生partial。CPU fallback至少有一个实测可用组合；NVIDIA加速安装、显存、许可证分开Gate。

语料11类：clean、movie-style原创对白、background music（获许可）、multiple speakers、fast、accent、whispering、noise、technical、short、long utterances；另外静音/非语音负样本。标注WER、段边界、否定/数字/人名、翻译可接受参考。测WER、speech onset到首partial、句末到FINAL/稳定中文、替换字数/秒、重复/漏句、静音幻觉、RTF和峰值内存。partial<1s、稳定中文1–2s量级为实验目标，不是承诺；实际值在Phase6/7锁定。
