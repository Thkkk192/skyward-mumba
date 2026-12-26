[English](README.md) | 简体中文

# Skyward Recovery · mumba

Built by Mirexa

Based on Skyward by Kirk Lin

这是适用于 XT2537-4（moto g100s，代号 mumba）的 Skyward Recovery 单机型适配版，使用 Rust 编写。本版本为纯离线版本：已移除 WLAN 及在线更新检查、下载功能，仅保留本地系统更新合并页面。

## 功能

- 在已安装系统旁安装和切换第二系统（双系统）
- 使用锁屏密码解密 data 分区
- 安装 zip 刷机包、分区镜像以及通过 `adb sideload` 发送的安装包
- 备份和恢复分区与数据
- 内置文件管理器和 root shell 终端
- 通过 USB 传输文件、使用 `adb` 和 `fastboot`
- 清楚说明清除内容的数据清除功能
- 搜索、浅色/深色主题和 15 种语言
- 纯离线模式：无 WLAN、无在线更新，仅保留本地系统更新合并

## 支持的机型

| 机型 | 型号 | 代号 |
| --- | --- | --- |
| moto g100s | XT2537-4 | `mumba` |

## 构建

- Rust 工具链与 `aarch64-linux-android` 目标：见 `rust-toolchain.toml`
- Android NDK r29 与 `cargo-ndk`
- 设备配置：`devices/mumba.toml`
- 字体及其协议：`resources/fonts/`

## 许可证

[GPL-3.0-or-later](LICENSE)，详见 `LICENSE` 及 `resources/fonts/` 下的字体协议文件。