English | [简体中文](README.zh-CN.md)

# Skyward Recovery · mumba

Built by Mirexa

Based on Skyward by Kirk Lin

Skyward Recovery for XT2537-4 (moto g100s, codename mumba), adapted from Skyward and written in Rust. This is a single-device, pure-offline build: WLAN and online update checks/downloads are removed, and only the local system update merge is kept.

## Features

- Dual boot beside the installed system
- Decrypt the data partition with the screen lock
- Install zip packages, partition images, and packages sent with `adb sideload`
- Back up and restore partitions and data
- Built-in file manager and root shell terminal
- File transfer, `adb`, and `fastboot` over USB
- Wipe data with a clear explanation of what each option erases
- Search, light and dark themes, and 15 languages
- Pure offline mode: no WLAN and no online updates; local system update merge only

## Supported device

| Device | Model | Codename |
| --- | --- | --- |
| moto g100s | XT2537-4 | `mumba` |

## Building

- Rust toolchain and `aarch64-linux-android` target: see `rust-toolchain.toml`
- Android NDK r29 and `cargo-ndk`
- Device configuration: `devices/mumba.toml`
- Fonts and their licenses: `resources/fonts/`

## License

[GPL-3.0-or-later](LICENSE). See `LICENSE` and the font license files under `resources/fonts/`.