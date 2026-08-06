# AndroidTools 0.2.0

首个公开 GitHub Release。

## 主要功能

- 原生 SwiftUI macOS 应用，包含 APK、ADB、File Transfer、Screenshots 和 Settings 五个页面。
- 支持 USB/无线 ADB 设备发现、配对码配对、地址连接和多设备选择。
- 支持批量 Push/Pull、手机目录浏览和 APK 直接安装。
- 支持直接保存当前设备截图，以及拉取手机截图目录中的最新文件。
- 支持 jadx APK 反编译和 apktool 工程重建。
- 支持 adb、jadx、apktool 自动检测、手动路径和 Homebrew 安装。
- 持久化当前页面、设备选择、地址、文件路径、传输目录和截图设置；不保存一次性配对码。
- 新增 AndroidTools 应用图标。

## 系统要求

- macOS 13 Ventura 或更高版本。
- Android 设备已开启开发者选项及 USB 调试或无线调试。
- 各功能可能需要 adb、jadx 或 apktool。

## 安装

1. 下载 Universal 2 发布包 `AndroidTools-0.2.0-macOS.zip`，同时支持 Intel 和 Apple Silicon Mac。
2. 解压并将 `AndroidTools.app` 拖入 `/Applications`。
3. 首次打开时，在 Finder 中右键应用并选择“打开”。

本版本使用 ad-hoc 签名，尚未进行 Apple Developer ID 签名和公证。macOS 可能显示无法验证开发者的提示。

## 校验

下载 `AndroidTools-0.2.0-macOS.zip.sha256`，并在终端运行：

```bash
shasum -a 256 -c AndroidTools-0.2.0-macOS.zip.sha256
```

## 验证状态

- `swift build` 通过。
- `swift test`：10 项测试，0 失败。
- Release 应用通过 `codesign --verify --deep --strict`。
- 已完成 `/Applications` 启动冒烟测试。
