# Ambient Translate

> **跨平台、上下文感知的实时语言理解与展示层**
> 让任何屏幕上的外文内容，在你看它的那一刻就被理解。

[![TypeScript](https://img.shields.io/badge/TypeScript-5.x-3178c6)](https://www.typescriptlang.org/)
[![Rust](https://img.shields.io/badge/Rust-Workspace-orange)](https://www.rust-lang.org/)
[![pnpm](https://img.shields.io/badge/pnpm-11-f69220)](https://pnpm.io/)
[![Status](https://img.shields.io/badge/Status-Planning-yellow)](#项目状态)

> ⚠️ **阶段说明**：Ambient Translate 目前处于**规划与基础架构搭建阶段**（规划版本 1.1.1，2026-09-12），尚未面向终端用户发布可用产品。本仓库包含完整的产品规划文档、契约定义、技术方案以及部分跨平台代码骨架。请以仓库最新进度为准。

## 项目简介

**Ambient Translate** 的目标是构建一个**跨平台、上下文感知的实时语言理解与展示层**：它不只是一个「翻译工具」，而是一层覆盖在现有应用与内容之上的语言能力 —— 用户在浏览器、桌面应用、移动端阅读内容时，系统理解当前上下文并实时呈现翻译与语言辅助。

项目的第一阶段目标语言对是 **English → Simplified Chinese（英文 → 简体中文）**，但协议与数据模型从第一天起就基于 **BCP 47** 标准设计，而不是硬编码某一种语言对，为后续扩展多语种、多方向翻译预留空间。

## 设计理念

- **上下文优先**：翻译结果不只依赖当前句子，还综合考虑页面结构、段落关系与 DOM 语义
- **非侵入式展示**：以叠加 / 就地替换等展示层方式呈现，而不是强行打断用户原有阅读流程
- **协议标准化**：语言标识、分段、决策与回写全部基于开放标准与可验证契约
- **跨平台统一内核**：核心能力以 Rust 实现，通过 WASM / C ABI / UniFFI / N-API 等绑定覆盖多端
- **隐私与安全**：内容处理边界、密钥管理与模型调用策略在安全文档中明确约束

## 系统架构（规划）

```text
┌─────────────────────────────────────────────────────────────┐
│                    Applications & Extensions                │
│  Browser Extension · Windows · Android · HarmonyOS · iOS   │
└──────────────────────────────┬──────────────────────────────┘
                               │
┌──────────────────────────────▼──────────────────────────────┐
│                     Packages / Contracts                    │
│   contracts · dom-adapter · dom-renderer                    │
└──────────────────────────────┬──────────────────────────────┘
                               │
┌──────────────────────────────▼──────────────────────────────┐
│                      Core / Runtime                         │
│  translation-core · bindings(wasm/cabi/uniffi/napi) · broker │
└──────────────────────────────┬──────────────────────────────┘
                               │
┌──────────────────────────────▼──────────────────────────────┐
│                    Translation Engines                      │
│  engines/translation · spm · ct2-bindings                   │
└─────────────────────────────────────────────────────────────┘
```

### 仓库分层

| 目录 | 说明 |
|---|---|
| `core/` | 核心翻译与决策逻辑（Rust） |
| `core/bindings/` | 跨语言绑定：WASM、C ABI、UniFFI、N-API（OpenHarmony） |
| `engines/` | 翻译引擎适配（SPM、CT2 绑定等） |
| `runtime/` | 运行时与任务代理（broker） |
| `packages/` | `contracts` 契约、`dom-adapter` DOM 适配、`dom-renderer` DOM 渲染 |
| `extensions/browser-extension/` | 浏览器扩展 |
| `apps/` | 平台应用：`windows`、`android`、`harmony`，以及 `windows.tests` 测试 |
| `docs/` | 产品、架构、契约、平台方案与里程碑文档（100+ 篇） |
| `research/` | 调研资料 |
| `tests/` | 测试 |
| `tools/` | 工具脚本（如 `validate_planning.py` 规划校验） |

## 平台规划

| 平台 | 目录 | 状态 |
|---|---|---|
| 浏览器扩展 | `extensions/browser-extension` | 代码骨架 |
| Windows 桌面端 | `apps/windows` | 代码骨架 + 测试 |
| Android | `apps/android` | 代码骨架 |
| HarmonyOS | `apps/harmony` | 代码骨架 |
| iOS | — | 规划中（见 `docs/11-ios-plan.md`） |

## 文档导航

项目极其重视设计先行，`docs/` 目录提供了从项目章程到各平台落地方案的完整文档体系，主要包括：

| 文档 | 内容 |
|---|---|
| `docs/00-project-charter.md` | 项目章程 |
| `docs/01-legacy-audit.md` | 遗留资产审计 |
| `docs/02-product-requirements.md` | 产品需求文档（PRD） |
| `docs/03-system-architecture.md` | 系统架构 |
| `docs/04-technology-research.md` | 技术调研 |
| `docs/05-translation-segment-contract.md` | 翻译分段契约 |
| `docs/06-translation-decision-engine.md` | 翻译决策引擎 |
| `docs/07-web-translation-plan.md` | Web 端翻译方案 |
| `docs/08-windows-plan.md` | Windows 端方案 |
| `docs/09-live-subtitle-plan.md` | 实时字幕方案 |
| `docs/10-android-plan.md` | Android 端方案 |
| `docs/11-ios-plan.md` | iOS 端方案 |
| `docs/12-ai-model-strategy.md` | AI 模型策略 |

完整目录见 [`docs/`](docs/)。

## 技术栈

| 领域 | 选型 |
|---|---|
| 核心语言 | Rust（edition 2021，工作区版本 0.1.0） |
| 多端绑定 | WASM、C ABI、UniFFI、N-API |
| 前端 / 扩展 | TypeScript、pnpm workspace |
| 翻译引擎 | SPM / CT2 绑定适配 |
| 规划校验 | Python 工具（`tools/validate_planning.py`） |
| 包管理 | pnpm 11（Node.js ≥ 20） |

## 快速开始（开发者）

> 当前仓库处于规划与骨架阶段，以下命令用于校验与开发准备，不代表已具备完整产品功能。

```bash
# 安装前端工作区依赖
pnpm install

# 类型检查
pnpm typecheck

# 测试
pnpm test

# Lint
pnpm lint

# Rust 工作区检查（需安装 Rust 工具链）
cargo check

# 规划文档校验
python tools/validate_planning.py
```

## 路线图概览

- **阶段一**：规划与契约体系完善、跨平台内核与浏览器扩展骨架
- **阶段二**：English → Simplified Chinese 端到端可用链路
- **阶段三**：多平台落地（Windows / Android / HarmonyOS / iOS）与实时字幕等场景拓展
- **阶段四**：多语言对扩展、模型策略优化与生态集成

> 具体里程碑与验收标准以 `docs/` 内规划文档为准。

## 项目状态

- 规划版本：`1.1.1`（2026-09-12）
- 工作区版本：`0.1.0`
- 阶段：规划与基础架构搭建中，**尚未发布可用产品**
- 许可证：见 `LICENSE_MATRIX.md`（各依赖与组件许可说明）

## 贡献与反馈

欢迎通过 Issue 讨论产品方向、契约设计或平台实现方案。由于项目处于早期阶段，建议先阅读 `docs/` 中的相关设计文档再提出具体改动。

---

© DigitalScopeLab. All rights reserved.
