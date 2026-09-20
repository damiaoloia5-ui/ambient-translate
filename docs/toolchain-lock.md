# Toolchain Lock

Phase 0 环境冻结记录。每个 Phase 只安装该阶段需要的工具；移动 SDK 在对应 Phase 安装，D 盘优先。修改本文件必须记录来源与检查日期。

## 已安装并锁定的工具（2026-09-13 实测）

| 工具 | 实测版本 | 用途 | 安装阶段 |
|---|---|---|---|
| Python | 3.11.9 | 规划校验器 / model-convert 工具环境 | P0 |
| Rust toolchain | rustc/cargo 1.96.0 (stable, ac68faa20 2026-05-25) | Translation Core / engines / runtime | P1 |
| Rust WASM target | `wasm32-unknown-unknown`（P1 安装时锁定并追加实测记录） | browser WASM binding | P1 |
| Node.js | v24.16.0（活跃 LTS 线） | browser extension / JS tooling | P1 |
| pnpm | 11.25.0 | JS workspace 包管理 | P1 |
| git | 2.54.0.windows.1 | 版本控制 | P0 |
| CMake | 4.3.3 | native worker 构建脚本（如需要） | P4 |
| MSVC / Visual Studio | VS2022 Community 14.44.35207 + Win SDK 10.0.26100（ct2 worker/DLL 已实测构建） | C++ worker/host DLL | P2-P3 |
| .NET SDK | 10.0.401（winget 安装，2026-09-13 实测 dotnet build WPF net10.0-windows 0 警告 0 错误） | WPF shell | P4 |
| wasm-pack | P1 按需安装并记录 | WASM 绑定打包 | P1 |

## 待安装（对应 Phase 安装，不在 P0 提前安装）

- Android SDK/NDK/Compose 编译工具链 → P8（缺真实设备只阻塞设备子 Gate，不阻塞编译）。
- Apple SDK / Xcode → P11（当前机器为 Windows，预期 BLOCKED_EXTERNAL）。
- CTranslate2 / ONNX Runtime / SentencePiece 运行时 → P2/P5/P6/P8 按各自 Gate 准入后安装。

## 版本边界事实

- Android Play 提交政策（规划核查日 2026-09-11）：targetSdk≥36（2026-08-31 起新提交）；minSdk 29 为产品兼容基线；compileSdk≥targetSdk。来源见 docs/04-technology-research.md。
- .NET10 为规划锁定的 WPF 目标框架；当前本机没有该 SDK，P4 开始时安装并在此记录实测版本。

## Android 工具链（2026-09-20 实测）

| 工具 | 版本 | 位置 |
|---|---|---|
| JDK | OpenJDK 21.0.11 (Temurin) | 系统 PATH |
| Android SDK cmdline-tools | 11076708 | runtime-data/android-sdk/ |
| Android SDK Platform | android-34 | runtime-data/android-sdk/platforms/ |
| Android Build Tools | 34.0.0 | runtime-data/android-sdk/build-tools/ |
| adb | 1.0.41 (platform-tools r37) | runtime-data/android-sdk/platform-tools/ |
| Gradle | 待项目 wrapper 拉取 | apps/android/gradle/wrapper/ |
| Kotlin | 待 AGP 依赖解析 | apps/android/ |
| NDK | 未安装（UniFFI 纯 Rust 不需要 NDK 编译，交叉编译用 rustup targets） | — |
| rustup Android targets | 未安装（P8 编译时装） | — |

## 环境备注（2026-09-13 实测）

- `rustup` 直连 static.rust-lang.org 超时；wasm32-unknown-unknown target 通过 `RUSTUP_DIST_SERVER=https://rsproxy.cn` 安装成功。
- Cargo 直连 crates.io 索引间歇超时；项目级 `.cargo/config.toml` 配置 rsproxy sparse 镜像（仅本环境开发辅助，无网络行为改变）。
- rust-toolchain.toml 锁 `channel = "stable"`（规划 P0.3 要求 "Rust stable"）；实测解析版本 1.96.0。

## 记录规则

- 每次安装/升级工具后立即更新本表并注明实测命令输出。
- 模型权重、tokenizer、runtime 的 exact revision + SHA256 在各自 Phase 的 models/manifests 中锁定，不在本文件重复。
