# Ambient Translate — 跨平台智能实时翻译系统

## Codex 架构审计、技术研究与 ZCode 执行计划生成任务

你现在不是直接进入产品开发阶段。

你的身份是：

**Principal Software Architect / AI Systems Architect / Cross-platform Application Architect**

你的任务是从 0 开始，对一个“跨平台、上下文感知、实时语言转换系统”完成完整的前期工程规划。

最终目标不是由你直接把所有功能实现，而是：

1. 检查当前工作区和旧项目；
2. 判断旧代码哪些可以复用、哪些必须废弃；
3. 对当前技术路线进行联网研究；
4. 明确 Windows / Browser / Android / iOS 的能力边界；
5. 明确 OCR / ASR / Translation / Overlay / DOM Translation 的架构；
6. 设计统一的数据模型与 Translation Core；
7. 设计测试和验收体系；
8. 设计完整项目目录；
9. 写出详细开发计划书；
10. 最终生成一份 **ZCode 可以直接从 Phase 0 一直执行到最终版本的完整工程执行计划**。

---

# 0. 项目名称与根目录

项目内部工程目录统一使用：

```text
ambient-translate/
```

暂定工程代号：

```text
Ambient Translate
```

注意：

* `ambient-translate` 是工程目录名；
* 不代表最终商业名称；
* 不要因为品牌研究结果改变项目根目录；
* 在计划阶段单独进行产品命名冲突研究；
* 最终产品名可以另定。

如果当前工作区已经存在之前未完成的翻译程序：

**不得直接覆盖、删除、搬迁或重写。**

先进行完整 Legacy Audit。

如果旧项目没有明确名称，则：

```text
workspace/
├── <legacy-project>/
└── ambient-translate/
```

新架构在：

```text
ambient-translate/
```

中规划。

旧项目仅作为：

```text
Legacy Reference
```

使用。

---

# 1. 最终产品定位

这个项目绝对不能被规划成单纯的：

```text
OCR 翻译器
```

也不能只是：

```text
实时字幕软件
```

也不能只是：

```text
浏览器翻译插件
```

最终产品定位应该是：

> 一个跨 Windows、Browser、Android、iOS 的实时语言理解与显示层，通过 DOM、系统 UI、OCR、系统音频、语音识别等不同输入方式获取用户正在阅读或收听的内容，自动判断什么应该翻译、什么不能翻译，并结合上下文、术语和页面结构生成合理、自然、稳定的目标语言内容。

第一阶段主要目标：

```text
English → 简体中文
```

但底层架构不能硬编码成只能：

```text
en → zh-CN
```

未来必须允许：

```text
任意 Source Language
        ↓
任意 Target Language
```

---

# 2. 产品的三个核心场景

整个系统需要围绕三个一级能力设计。

---

## 2.1 Web Translate

目标：

让用户阅读国外网站、开发文档、新闻、论文、技术博客、GitHub、Stack Overflow 等网页时，可以在基本保持原网页布局的情况下阅读合理中文。

不是：

```text
截图 → OCR → 翻译
```

而应该优先：

```text
DOM
↓
结构分析
↓
文本分类
↓
翻译决策
↓
上下文翻译
↓
DOM 原位显示
```

需要正确处理：

```text
正文
标题
导航
按钮
表格
列表
提示
Tooltip
Placeholder
ARIA Label
链接文本
动态加载内容
SPA
React
Vue
Next.js
虚拟滚动
Shadow DOM
Iframe
```

同时保护：

```text
code
pre
kbd
samp
URL
email
IP
domain
filepath
shell command
API
class name
method name
function name
variable name
package name
library name
version
hash
UUID
math formula
LaTeX
technical identifier
```

不能把：

```text
npm install
```

翻成自然语言。

不能把：

```text
useEffect
```

翻译掉。

不能把：

```text
localhost
```

变成：

```text
本地主机
```

但：

```text
Run npm install before starting the project.
```

必须能够得到类似：

```text
启动项目之前，请先运行 `npm install`。
```

而不是简单逐词翻译。

---

# 3. Translation Decision Engine

这是整个项目最重要的核心之一。

必须规划一个：

```text
Translation Decision Engine
```

其职责不是翻译。

而是判断：

```text
这是什么？
是否应该翻译？
哪些部分应该翻译？
哪些部分必须保护？
翻译所需上下文是什么？
翻译结果是否安全替换原内容？
```

建议整体 pipeline 至少研究：

```text
Input
↓
Extraction
↓
Normalization
↓
Language Detection
↓
Semantic Classification
↓
Protected Span Detection
↓
Context Grouping
↓
Translation Decision
↓
Translation
↓
Entity Restoration
↓
Quality Guard
↓
Rendering
↓
Cache
```

不得设计成：

```text
if English:
    translate()
```

---

# 4. 内容分类体系

需要设计统一的 Semantic Type。

至少考虑：

```text
NATURAL_LANGUAGE
HEADING
NAVIGATION
BUTTON
LABEL
TOOLTIP
FORM_TEXT
ERROR_MESSAGE

CODE
INLINE_CODE
COMMAND
PATH
URL
EMAIL
IP_ADDRESS
DOMAIN
VERSION
HASH
UUID

IDENTIFIER
API_NAME
FUNCTION_NAME
CLASS_NAME
VARIABLE_NAME
PACKAGE_NAME

FORMULA
LATEX

PROPER_NOUN
PERSON_NAME
BRAND
PRODUCT_NAME

TABLE_CELL
CAPTION
SUBTITLE

MIXED_CONTENT

UNKNOWN
```

Codex 必须判断最终枚举方案，而不是机械照搬。

必须考虑：

```text
deterministic rules
+
DOM semantics
+
regex / parser
+
context heuristics
+
ML classifier
```

之间如何分工。

不要所有判断都调用 LLM。

---

# 5. Mixed Content Translation

重点规划：

```text
Mixed Content Translation
```

例如：

```text
Open Settings and run docker compose up -d.
```

必须能够理解：

```text
Open Settings and run
```

属于自然语言；

```text
docker compose up -d
```

属于命令。

翻译结果应该类似：

```text
打开“Settings（设置）”，然后运行 `docker compose up -d`。
```

需要考虑：

```text
ProtectedSpan
start
end
type
original
replacement strategy
```

并设计自动恢复机制。

---

# 6. 上下文翻译

不能按照一个：

```text
DOM TextNode
```

发送一次翻译请求。

需要设计：

```text
Context Engine
```

研究如何按照：

```text
article
section
paragraph
heading
list
table
dialog
speaker turn
subtitle history
```

形成 Context Window。

需要解决：

```text
代词
人物
上下文术语
同一概念不同译法
连续段落
技术名词
跨段引用
```

---

# 7. Glossary System

设计三级术语系统：

```text
Global Glossary
Domain Glossary
User Glossary
```

Domain 至少考虑：

```text
General
Software Engineering
Computer Science
AI / ML
Networking
Academic
News
Gaming
Movie / TV
```

需要允许：

```text
强制翻译
强制保留
自定义译法
大小写敏感
整词匹配
正则匹配
上下文匹配
```

例如：

```text
dependency → 依赖
middleware → 中间件
repository → 仓库
```

但：

```text
Repository<T>
```

作为代码标识符时不能翻译。

---

# 8. Translation Memory

设计本地：

```text
Translation Memory
```

不能同一内容每次重新推理。

建议研究：

```text
source normalized hash
context fingerprint
source language
target language
translation mode
glossary version
translation engine version
```

组成 Cache Key。

动态页面中：

```text
已翻译节点
```

不能重复翻译。

---

# 9. Web Translator 架构

优先研究浏览器：

```text
Chrome
Edge
```

第一代：

```text
Manifest V3
```

后续：

```text
Firefox
Safari
```

需要设计：

```text
browser-extension/
```

主要模块：

```text
DOM Scanner
Semantic Analyzer
Viewport Scheduler
Mutation Observer
Translation Queue
Renderer
Cache
Popup
Settings
Content Script
Background Worker
```

必须研究：

### Viewport Priority

建议：

```text
P0 当前视口
P1 下方 1~2 屏
P2 远处内容
```

避免一打开 50,000 字文档立即全部翻译。

---

# 10. DOM 修改规则

原则：

**不要粗暴重写 `innerHTML`。**

优先修改或包装：

```text
TextNode
```

必须保护：

```text
event listener
React state
Vue state
selection
cursor
form input
contenteditable
DOM identity
layout
accessibility
```

需要计划：

```text
Original
Translated
Bilingual
```

三种模式。

例如：

```text
[中文]
[双语]
[原文]
```

应当可以无刷新切换。

---

# 11. Dynamic DOM

需要支持：

```text
MutationObserver
```

但不能：

```text
mutation
→ 整页重新扫描
→ 整页重新翻译
```

必须：

```text
增量识别
增量分类
增量翻译
```

同时解决：

```text
无限滚动
虚拟列表
React hydration
DOM recycling
节点重复使用
SPA route change
```

---

# 12. Windows Global Translation

Windows 需要设计：

```text
Global Screen Translation
```

获取文本优先级原则：

```text
Browser DOM
↓
Windows UI Automation
↓
OCR
```

而不是任何东西都 OCR。

需要研究 Windows UI Automation：

```text
AutomationElement
TextPattern
ValuePattern
Bounds
Window
Framework
```

目标：

能读取就不 OCR。

例如：

```text
Win32
WinForms
WPF
WinUI
Electron
Chromium-based applications
```

无法读取再使用 OCR。

---

# 13. Windows OCR

OCR 作为 fallback。

不能继续把项目架构绑定在：

```text
下载一个 English Language Pack
```

这种设计上。

需要建立：

```text
OcrProvider
```

抽象层。

Codex 必须研究当前适合的候选方案，包括但不限于：

```text
Windows OCR / Windows AI Text Recognition
PaddleOCR
ONNX-based OCR
其他成熟本地 OCR
```

必须比较：

```text
English accuracy
small text
screen UI
mixed text
GPU support
CPU support
latency
bounding box
confidence
license
package size
mobile portability
```

不要仅凭知名度决定。

---

# 14. OCR 增量机制

屏幕不能：

```text
每 100ms
↓
全屏 OCR
```

需要规划：

```text
frame difference
region tracking
stable region
dirty region
OCR cache
text fingerprint
```

例如：

```text
Screen Frame
↓
Change Detection
↓
Changed Regions
↓
OCR
↓
Compare
↓
Translate only new text
```

---

# 15. Windows Overlay

设计真正的 Overlay Layer。

需要考虑：

```text
Always On Top
Click Through
Transparent
DPI
Multiple Monitor
Fullscreen
Window movement
Window resize
Text tracking
Bounding box
Scaling
Refresh rate
```

翻译结果不能遮挡关键 UI。

需要设计：

```text
inline replacement
bubble
overlay
side panel
```

多种显示策略。

---

# 16. Live Subtitle

实时字幕属于一级核心能力。

pipeline：

```text
Audio Source
↓
Audio Capture
↓
Resample
↓
VAD
↓
Streaming ASR
↓
Partial Transcript
↓
Final Transcript
↓
Context Translation
↓
Partial Translation
↓
Final Translation
↓
Subtitle Overlay
```

---

# 17. Windows Audio Capture

研究：

```text
WASAPI Loopback
```

以及：

```text
Application / Process Loopback
```

目标：

用户可以选择：

```text
Entire System
Edge
Chrome
VLC
Other Application
Microphone
```

优先允许：

```text
只捕获某一个播放器/浏览器进程
```

避免：

```text
系统通知
微信声音
其他音乐
```

混入 ASR。

---

# 18. DRM / Protected Audio 边界

这是硬性规则。

不得：

```text
绕过 DRM
破解播放器
Hook DRM 解密数据
提取受保护视频流
规避平台内容保护
```

如果平台禁止音频捕获：

必须：

```text
检测失败
↓
明确提示
↓
切换系统音频
↓
仍失败
↓
允许麦克风模式
```

不要设计任何 DRM bypass。

默认不得录制或永久保存影视音频。

---

# 19. ASR 技术研究

不要直接假设：

```text
Whisper = 最佳实时 ASR
```

Codex 必须做 2026 年当前技术研究。

至少比较：

```text
真正流式 ASR
Whisper family
faster-whisper
whisper.cpp
当前主流 streaming ASR
适合 NVIDIA GPU 的模型
CPU fallback
适合 Android 的模型
```

重点指标：

```text
English recognition quality
real streaming ability
partial output
final output
latency
VRAM
RAM
CPU usage
model size
commercial license
offline capability
Chinese / multilingual future support
```

Whisper large-v3-turbo + faster-whisper 可以作为候选 baseline，但不能未经 benchmark 就锁死。

---

# 20. Partial / Final Subtitle

字幕必须设计：

```text
PARTIAL
FINAL
```

例如：

```text
I don't think...
↓
我觉得……
```

继续：

```text
I don't think we should go...
↓
我觉得我们不应该去……
```

最后：

```text
I don't think we should go there tonight.
↓
我觉得我们今晚不该去那里。
```

需要规划：

```text
stability algorithm
partial revision
flicker control
sentence endpoint
finalization
rollback
```

---

# 21. Two-Pass Subtitle

研究：

```text
Fast Pass
+
Refine Pass
```

Fast：

```text
低延迟
立即显示
```

Refine：

```text
句子结束
+
更多上下文
↓
重新生成最终字幕
```

目标是：

**用户感觉实时，但最终结果自然。**

---

# 22. Subtitle Context

字幕翻译需要保留最近：

```text
N 个句子
或
N 秒
```

上下文。

解决：

```text
pronoun
speaker context
names
movie terminology
conversation continuity
```

但上下文不能无限增长。

Codex 必须设计：

```text
Context Budget
```

---

# 23. Translation Engines

不得把项目和某一个翻译提供商绑定。

统一设计：

```text
TranslationProvider
```

可能包含：

```text
Local NMT
Local LLM
Cloud Translation API
Cloud LLM
User BYOK API
```

需要支持：

```text
offline
balanced
quality
```

三种策略。

例如：

```text
Offline
→ 全部本地

Balanced
→ 普通句本地
→ 困难句云端

Quality
→ 更高质量模型
```

具体模型不能凭印象决定。

Codex 必须研究：

```text
translation quality
context support
latency
GPU / CPU
mobile viability
model size
commercial license
Chinese output quality
technical-document quality
subtitle quality
```

---

# 24. 商业许可证要求

这个项目未来可能商业化。

因此所有候选：

```text
model
library
dataset
SDK
runtime
```

必须建立：

```text
LICENSE_MATRIX.md
```

至少记录：

```text
Name
Version
License
Commercial use
Redistribution
Modification
Model redistribution
Attribution
Risk
Decision
```

禁止在不知道许可证的情况下直接纳入生产方案。

---

# 25. Translation Quality Guard

需要设计：

```text
Quality Guard
```

检查：

```text
代码是否被破坏
URL 是否改变
数字是否改变
版本是否改变
变量是否改变
Markdown 是否破坏
HTML entity 是否破坏
公式是否改变
ProtectedSpan 是否全部恢复
输出是否为空
输出是否乱码
输出是否异常膨胀
```

如果失败：

```text
不要替换原文
```

必须 fallback。

---

# 26. Android

Android 作为 P1 移动平台。

建议原生：

```text
Kotlin
Jetpack Compose
```

但 Codex 必须验证当前推荐技术栈。

Android 功能分三种：

```text
Reader Mode
Global Translate
Live Subtitle
```

---

# 27. Android Reader

设计一个：

```text
Reader
```

用户可以：

```text
粘贴 URL
分享 URL 到 Ambient Translate
应用内打开网页
```

然后：

```text
DOM
↓
Translation Core
↓
中文页面
```

这是 Android 上高质量网页翻译模式。

---

# 28. Android Global Translation

研究：

```text
AccessibilityService
AccessibilityNodeInfo
Accessibility Window Tree
Accessibility Overlay
```

优先：

```text
Accessibility Tree
```

获取文本。

拿不到：

```text
MediaProjection
↓
OCR
```

不得默默读取。

必须：

```text
显式开启
显式授权
可见状态
随时关闭
```

---

# 29. Android MediaProjection

研究：

```text
full display capture
single-app sharing
Android 14+
```

尽可能允许：

```text
只捕获用户选择的一个 App
```

而不是全屏。

需要做好：

```text
projection stopped
screen lock
orientation
resolution
battery
thermal
background restrictions
```

---

# 30. Android Audio Subtitle

研究：

```text
AudioPlaybackCapture
```

如果目标应用允许：

```text
Application Audio
↓
ASR
↓
Translation
↓
Overlay
```

如果目标应用禁止：

不得绕过。

Fallback：

```text
Microphone
```

并明确告诉用户原因。

---

# 31. Android Store Policy

AccessibilityService 属于敏感能力。

计划必须包含：

```text
permission disclosure
consent
privacy
Play Store policy
data minimization
```

Codex 必须查阅最新 Google Play 政策。

不要依赖旧博客。

---

# 32. iOS / iPadOS

iOS 作为后续平台。

建议：

```text
Swift
SwiftUI
```

但需要正式评估。

第一重点：

```text
Safari Web Extension
```

用于网页 DOM 翻译。

不要假设 iOS 可以像 Android 一样自由实现：

```text
任意 App 全局悬浮翻译
```

所有系统级功能必须按照 Apple 当前 API 能力单独验证。

---

# 33. iOS Screen Capture

研究当前：

```text
ScreenCaptureKit
ReplayKit
系统 content picker
```

能力和最低系统版本。

不要因为某个最新 API 存在，就直接提高整个 App 最低系统版本。

需要规划：

```text
Modern Path
Legacy Compatible Path
Unsupported Features
```

---

# 34. Browser Extension 跨浏览器策略

第一阶段：

```text
Chrome
Edge
```

第二阶段：

```text
Firefox
```

第三阶段：

```text
Safari
```

尽可能共享：

```text
content logic
translation protocol
DOM pipeline
settings schema
tests
```

平台差异封装到：

```text
Browser Adapter
```

---

# 35. Unified Translation Segment

这是架构核心数据结构之一。

请设计类似：

```text
TranslationSegment
```

但字段必须经过正式设计。

需要至少能表达：

```text
id
sourceType
sourceApp
sourceDocument
sourceLanguage
targetLanguage

rawText
normalizedText

semanticType
protectedSpans

contextBefore
contextAfter

bounds

confidence

partial/final

timestamp

stableKey

renderStrategy

metadata
```

DOM：

```text
TranslationSegment
```

UIA：

```text
TranslationSegment
```

OCR：

```text
TranslationSegment
```

ASR：

```text
TranslationSegment
```

最后都进入同一个 Translation Core。

---

# 36. 系统总体结构

Codex 应研究是否采用类似：

```text
Input Adapters
        ↓
Translation Segment
        ↓
Translation Decision Engine
        ↓
Context Engine
        ↓
Glossary
        ↓
Translation Provider
        ↓
Quality Guard
        ↓
Translation Memory
        ↓
Renderer
```

不同平台只负责：

```text
Input Adapter
+
Renderer
```

核心语义尽量统一。

---

# 37. 跨平台 Core 技术选型

不要未经分析直接决定：

```text
全部 TypeScript
全部 Python
全部 C++
```

需要比较：

```text
Rust shared core
C++ shared core
platform-native duplicate implementations
WebAssembly
shared schemas + per-platform implementation
local service architecture
```

重点考虑：

```text
Windows
Browser
Android
iOS
memory safety
build complexity
FFI complexity
WASM
model runtime
maintainability
ZCode 可开发性
```

最终必须写 ADR。

---

# 38. AI Runtime

Windows 可以研究：

```text
Native Host
+
AI Worker
```

例如：

```text
Windows UI
↓
IPC
↓
AI Runtime
```

但不要把 Python Server 当成默认真理。

比较：

```text
Python worker
ONNX Runtime
CTranslate2
Rust runtime
native inference
local HTTP
gRPC
named pipe
stdin/stdout RPC
shared memory
```

必须选择简单、稳定、低延迟的方案。

---

# 39. 本地优先

产品原则：

```text
Local First
```

基础能力最好可以：

```text
不登录
不上传
不调用付费 API
```

完成。

高级质量可以提供：

```text
Cloud / BYOK
```

但不能让产品基本功能必须依赖 API Key。

---

# 40. Privacy

默认：

```text
不保存屏幕截图
不保存音频
不上传网页内容
不保存密码框
不读取 secure field
不翻译 password field
```

历史记录必须：

```text
opt-in
```

支持：

```text
Disable History
Clear Cache
Clear Translation Memory
```

---

# 41. Secure / Sensitive Content

设计 Sensitive Content Filter。

至少识别：

```text
password
credit card
authentication token
OTP
private key
secret
API key
```

不能因为：

```text
页面上有英文
```

就上传到云端翻译。

Cloud Provider 模式必须有：

```text
Sensitive Content Gate
```

---

# 42. 性能

必须建立 benchmark。

不要在规划阶段虚假承诺。

需要实际测量：

```text
DOM scan latency
translation latency
OCR latency
ASR partial latency
ASR final latency
translation latency
overlay render latency
CPU
GPU
RAM
VRAM
battery
thermal
```

最终确定正式 KPI。

字幕建议先将：

```text
partial < 1s
stable Chinese around 1~2s class
```

作为实验目标，而不是宣传承诺。

---

# 43. Golden Test Corpus

这是必须完成的测试基础。

建立：

```text
tests/golden/
```

覆盖：

```text
normal article
technical documentation
GitHub README
Stack Overflow
API documentation
mixed code + prose
shell commands
URLs
tables
forms
navigation
React SPA
Vue SPA
dynamic content
infinite scroll
math
LaTeX
academic content
news
gaming UI
software UI
subtitle dialogue
```

每个样本标注：

```text
SHOULD_TRANSLATE
SHOULD_NOT_TRANSLATE
PARTIAL_TRANSLATE
EXPECTED_PROTECTED_SPANS
EXPECTED_SEMANTIC_TYPE
```

---

# 44. “不该翻译”测试必须是一等公民

不仅测试：

```text
翻译对了没有
```

还要测试：

```text
有没有翻译不该翻的东西
```

核心指标：

```text
Translation Recall
Translation Precision
Protection Accuracy
```

例如：

该翻 100 个文本块：

```text
漏了多少？
```

不该翻 100 个内容：

```text
误翻了多少？
```

两者同样重要。

---

# 45. Live Subtitle Test Corpus

建立：

```text
clean speech
movie dialogue
background music
multiple speakers
fast speech
accent
whispering
noise
technical speech
short utterances
long utterances
```

测：

```text
WER
latency
subtitle stability
translation consistency
hallucination
duplication
missing sentences
```

---

# 46. UX

最终需要形成统一设计语言。

桌面主界面建议规划：

```text
Home
Web Translation
Screen Translation
Live Subtitle
History
Glossary
Models
Settings
Diagnostics
```

Quick Control：

```text
Translate ON/OFF
Subtitle ON/OFF
Source Language
Target Language
Mode
```

但 Codex 只需要设计，不要现在制作完整 UI。

---

# 47. 模式设计

建议研究：

```text
General
Technical
Academic
News
Subtitle
Game
Learning
```

不同模式影响：

```text
translation style
protected terms
context
subtitle length
bilingual display
terminology
```

---

# 48. Models Manager

后期需要：

```text
Model Manager
```

功能：

```text
installed models
download
update
delete
storage
hardware compatibility
recommended model
VRAM estimate
RAM estimate
license
```

避免以前：

```text
手工下载英文语言库
```

成为产品核心使用流程。

---

# 49. Hardware Detection

规划：

```text
CPU
GPU
VRAM
RAM
OS
Architecture
```

然后推荐：

```text
Lite
Balanced
Quality
```

不要让普通用户理解：

```text
beam_size
int8_float16
CUDA compute capability
```

高级设置再显示。

---

# 50. 项目 monorepo

Codex 必须最终确定结构。

可从以下候选开始研究，不代表最终必须完全一致：

```text
ambient-translate/
│
├── apps/
│   ├── windows/
│   ├── android/
│   └── ios/
│
├── extensions/
│   └── web/
│
├── core/
│   ├── contracts/
│   ├── decision-engine/
│   ├── context-engine/
│   ├── glossary/
│   ├── translation-memory/
│   └── quality-guard/
│
├── engines/
│   ├── translation/
│   ├── asr/
│   ├── ocr/
│   └── vad/
│
├── adapters/
│   ├── dom/
│   ├── windows-uia/
│   ├── windows-audio/
│   ├── android-accessibility/
│   ├── screen-capture/
│   └── audio-capture/
│
├── renderers/
│   ├── dom/
│   ├── overlay/
│   └── subtitle/
│
├── packages/
│
├── tests/
│   ├── golden/
│   ├── integration/
│   ├── performance/
│   └── e2e/
│
├── docs/
│
├── tools/
│
└── README.md
```

Codex 要根据技术选型调整。

---

# 51. Legacy Audit

如果发现以前的项目：

必须输出：

```text
docs/01-legacy-audit.md
```

内容包括：

```text
原项目是什么
技术栈
入口
OCR 机制
language pack 用途
translation engine
screen capture
overlay
dependencies
architecture
unfinished functionality
working functionality
technical debt
security problems
reusable code
non-reusable code
```

必须分类：

```text
KEEP
ADAPT
REFERENCE
REWRITE
REMOVE
```

不要仅仅说：

```text
代码比较旧，建议重写。
```

必须说明为什么。

---

# 52. 当前技术调研

必须联网。

优先：

```text
official documentation
official repositories
model cards
official store policies
official release notes
```

少依赖：

```text
博客
营销页面
二手文章
```

所有关键技术决策记录：

```text
source
date checked
version
reason
risk
fallback
```

特别研究：

```text
Windows Audio Capture
Windows UI Automation
Windows OCR
Chrome Extension Manifest V3
Android Accessibility
Android MediaProjection
Android AudioPlaybackCapture
Google Play Accessibility policy
Safari Web Extension
iOS screen capture
ASR
OCR
translation models
model licenses
```

---

# 53. ADR

所有重大架构决定建立：

```text
docs/adr/
```

例如：

```text
ADR-001-monorepo.md
ADR-002-shared-core.md
ADR-003-windows-ui.md
ADR-004-browser-extension.md
ADR-005-asr-engine.md
ADR-006-translation-engine.md
ADR-007-ocr-engine.md
ADR-008-ipc.md
ADR-009-android-architecture.md
ADR-010-ios-architecture.md
```

每份包含：

```text
Context
Options
Decision
Reasons
Trade-offs
Risks
Fallback
```

---

# 54. 开发阶段规划

Codex 最终需要把工程拆成清楚的 Phase。

建议至少：

```text
Phase 0
Repository / Legacy Audit / Research

Phase 1
Architecture + Contracts + Golden Corpus

Phase 2
Translation Decision Engine

Phase 3
Browser DOM Translation

Phase 4
Windows Application Foundation

Phase 5
Windows UIA + OCR Global Translation

Phase 6
Windows Live Subtitle

Phase 7
Translation Quality / Performance / Model Management

Phase 8
Android Reader

Phase 9
Android Global Translation

Phase 10
Android Live Subtitle

Phase 11
iOS + Safari Extension

Phase 12
Packaging / Release / Privacy / Docs

Phase 13
Production Hardening
```

Codex 可以修改阶段。

但不能把：

```text
Windows
Android
iOS
Browser
```

全部同时开发。

必须降低风险。

---

# 55. 每一个 Phase 必须有 Gate

例如：

```text
Phase 3 Gate
```

不是：

```text
网页翻译基本完成
```

必须是可验证条件。

例如：

```text
Chrome + Edge extension can translate visible DOM
code/pre unchanged
URL unchanged
dynamic page works
original mode restores exact original text
golden tests pass
no console error
build passes
```

所有阶段必须有：

```text
Entry Conditions
Tasks
Tests
Exit Gate
Artifacts
Known Risks
Fallback
```

---

# 56. ZCode 执行原则

Codex 最终生成的计划不是给人看的概念文档而已。

必须能让 ZCode：

```text
从空项目
↓
一路开发
↓
直到最终验收
```

因此每一步必须足够具体。

但不要写成：

```text
修改第 128 行
```

这种在代码还不存在时无意义的伪精确计划。

需要描述：

```text
目标
输入
修改模块
接口
约束
测试
验收
失败处理
下一步
```

---

# 57. ZCode 应持续执行

最终执行计划必须明确：

如果一个 Phase：

```text
test failed
```

则：

```text
定位
↓
修复
↓
重新测试
↓
通过 Gate
↓
进入下一 Phase
```

不得：

```text
发现测试失败
↓
直接继续下一阶段
```

也不要遇到普通工程问题就要求用户确认。

只有真正需要外部人工行为时才允许停下，例如：

```text
Apple Developer signing
Google Play account
付费 API key
真实设备授权
系统弹窗人工点击
```

---

# 58. 不得提前接入不必要云服务

第一版本地 Gate 不需要：

```text
登录系统
支付
订阅
云数据库
商业后端
用户账户
```

先证明：

```text
翻译质量
识别准确率
实时性
稳定性
跨平台结构
```

商业系统属于后续。

---

# 59. Git 安全规则

必须：

```text
先 git status
```

如果已有仓库：

保护：

```text
staged files
unstaged files
untracked files
branches
tags
```

不得：

```text
git reset --hard
git clean -fd
覆盖现有改动
```

不得自动：

```text
push
force push
```

整个 Codex 规划阶段：

**禁止 push。**

如果需要 commit：

只能在新项目范围内进行清晰的本地 commit，并在报告里说明。

没有必要则不 commit。

---

# 60. Codex 当前阶段禁止事项

你当前阶段是：

```text
Planning Stage
```

因此不要：

```text
开发 Windows UI
开发 Android App
下载数 GB 模型
安装完整 AI runtime
实现完整 browser extension
实现字幕系统
大量写生产代码
```

当前允许：

```text
读取旧代码
运行安全的现有测试
技术研究
小型 PoC（仅当必须验证技术可行性）
创建目录
创建 docs
创建 ADR
创建计划
创建测试设计
创建 ZCode 执行计划
```

如果做 PoC：

必须放：

```text
research/
```

或：

```text
spikes/
```

明确标注：

```text
NOT PRODUCTION CODE
```

---

# 61. 必须创建的文档

最终 `ambient-translate/` 至少需要：

```text
README.md

docs/
├── 00-project-charter.md
├── 01-legacy-audit.md
├── 02-product-requirements.md
├── 03-system-architecture.md
├── 04-technology-research.md
├── 05-translation-segment-contract.md
├── 06-translation-decision-engine.md
├── 07-web-translation-plan.md
├── 08-windows-plan.md
├── 09-live-subtitle-plan.md
├── 10-android-plan.md
├── 11-ios-plan.md
├── 12-ai-model-strategy.md
├── 13-license-matrix.md
├── 14-security-privacy.md
├── 15-testing-strategy.md
├── 16-performance-benchmarks.md
├── 17-roadmap.md
├── 18-risk-register.md
├── 19-release-strategy.md
└── ZCODE_EXECUTION_PLAN.md

docs/adr/
└── ...
```

如果经过研究认为文件需要拆分，可以增加。

不要减少关键内容。

---

# 62. ZCODE_EXECUTION_PLAN.md

这是整个 Codex 工作最重要的最终产物。

它必须：

```text
可直接交给 ZCode
```

而不需要我重新解释整个项目。

文件开头必须完整说明：

```text
产品目标
架构原则
目录
技术栈
禁止事项
Git 规则
质量标准
```

然后：

```text
Phase 0
Phase 1
Phase 2
...
```

完整执行。

每个 Phase 必须有：

```text
Goal

Prerequisites

Files / modules involved

Implementation tasks

Architecture rules

Tests

Manual tests

Performance tests

Security checks

Acceptance Gate

Failure handling

Deliverables
```

---

# 63. ZCode 最终汇报格式

在 ZCODE_EXECUTION_PLAN.md 中要求 ZCode 最终汇报至少包括：

```text
1. Repository Status
2. Implemented Architecture
3. Features Completed
4. Windows Results
5. Browser Results
6. Subtitle Results
7. Android Results
8. iOS Results
9. Test Results
10. Performance Results
11. Model / License Results
12. Security / Privacy Results
13. Known Limitations
14. Deferred Work
15. Git Status
16. Release Readiness
```

不得只写：

```text
全部完成。
```

---

# 64. 质量优先级

遇到冲突时按照：

```text
Correctness
↓
Privacy
↓
Stability
↓
Translation Quality
↓
Latency
↓
Resource Usage
↓
UI Beauty
```

不要为了漂亮 UI 推迟核心架构。

---

# 65. 第一阶段真正成功的定义

不是：

```text
软件能打开
```

而是至少能最终达到：

### 浏览网页

```text
自然语言正确转换
代码不转换
URL 不转换
技术标识符不转换
动态页面可处理
原文可恢复
上下文翻译合理
```

### Windows 软件

```text
UIA 能读取则不用 OCR
读取不了时 OCR
翻译 Overlay 正确跟随
```

### 视频

```text
没有字幕
↓
系统音频
↓
ASR
↓
中文实时字幕
```

### Android

```text
Reader 可翻网页
Accessibility 可处理可访问文本
OCR fallback 工作
允许捕获的音频可生成字幕
```

---

# 66. 不要追求虚假的“万能”

必须明确记录：

```text
Supported
Partially Supported
Unsupported
```

例如：

```text
DRM protected audio
secure window
password fields
iOS arbitrary app overlays
apps blocking audio capture
canvas-heavy web apps
games with anti-cheat
```

不允许为了产品描述而写不存在的能力。

---

# 67. 规划阶段最终动作

完成所有研究后：

第一步：

输出完整：

```text
Architecture Decision Summary
```

第二步：

创建上述规划文档。

第三步：

重点审查：

```text
03-system-architecture.md
04-technology-research.md
12-ai-model-strategy.md
13-license-matrix.md
15-testing-strategy.md
ZCODE_EXECUTION_PLAN.md
```

第四步：

进行：

```text
Planning Consistency Review
```

检查：

```text
文档之间是否冲突
Phase 是否漏模块
依赖顺序是否错误
测试是否覆盖要求
移动端是否复用核心逻辑
许可证是否有风险
DRM 是否违规
隐私是否遗漏
ZCode 是否能独立执行
```

第五步：

如果发现问题：

直接修正文档。

不要留下：

```text
TODO: later
```

这种关键规划缺口。

---

# 68. 最终 Codex 回复格式

完成后向我返回：

```text
# Ambient Translate Planning Completion Report

## 1. Workspace / Legacy Status

## 2. Product Definition

## 3. Final Architecture

## 4. Final Technology Decisions

## 5. Translation Core Design

## 6. Web Strategy

## 7. Windows Strategy

## 8. Live Subtitle Strategy

## 9. Android Strategy

## 10. iOS Strategy

## 11. AI / Model Decisions

## 12. Privacy / Security

## 13. Testing Strategy

## 14. Phase Roadmap

## 15. Key Risks

## 16. Files Created

## 17. ZCode Execution Plan Status

## 18. Git Status

## 19. Final Verdict
```

Final Verdict 只能使用：

```text
READY FOR ZCODE EXECUTION
```

或者：

```text
NOT READY FOR ZCODE EXECUTION
```

如果 NOT READY：

必须说明还缺什么，并尽可能在当前任务中继续解决，而不是简单停止。

---

# 69. 最终要求

整个规划必须遵循：

```text
Do not guess.
Verify.

Do not overpromise.
Measure.

Do not translate everything.
Understand first.

Do not bind the architecture to one model.
Abstract providers.

Do not bind the architecture to OCR.
Use structured text first.

Do not bypass DRM.
Respect platform restrictions.

Do not sacrifice code / identifiers for translation coverage.

Do not build four separate products.
Build one translation system with platform adapters.

Do not hand ZCode vague ideas.
Give it executable engineering phases.
```

现在开始。

先做：

```text
Workspace Inspection
↓
Legacy Audit
↓
Current Technology Research
↓
Architecture Design
↓
ADR
↓
Detailed Phase Planning
↓
ZCODE_EXECUTION_PLAN.md
↓
Consistency Review
↓
Final Report
```

在完成规划之前，不进入正式产品功能开发。
