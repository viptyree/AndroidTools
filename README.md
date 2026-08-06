# AndroidTools

<p align="center">
  <img src="Support/AppIcon-1024.png" width="160" alt="AndroidTools icon">
</p>

<p align="center">
  一款原生 macOS Android 工具箱：无线 ADB、文件传输、APK 安装与分析、设备截图。
</p>

<p align="center">
  <a href="https://github.com/viptyree/AndroidTools/releases/latest">下载最新版</a>
  ·
  <a href="PRIVACY.md">隐私政策</a>
  ·
  <a href="CONTRIBUTING.md">参与贡献</a>
</p>

## 功能

- **APK**：使用 jadx 反编译 APK；使用 apktool 重建已解码工程。
- **ADB**：发现 USB/无线设备、使用配对码配对、通过地址连接、断开连接，以及启动或停止 ADB Server。
- **File Transfer**：自动选择唯一在线设备；多设备手动选择；批量 Push、远程目录浏览、批量 Pull，以及直接安装 APK。
- **Screenshots**：直接保存当前设备屏幕为 PNG；从手机截图目录拉取最新一张或多张截图。
- **Settings**：自动发现 adb、jadx、apktool；支持手动设置路径和通过 Homebrew 安装。
- **持久化**：恢复当前 Tab、设备选择、ADB 地址、APK 路径、传输目录与文件列表、截图目录及数量。一次性配对码不会保存。

## 下载与安装

从 [GitHub Releases](https://github.com/viptyree/AndroidTools/releases/latest) 下载 `AndroidTools-0.2.0-macOS.zip`。发布包是 Universal 2 应用，同时支持 Intel 和 Apple Silicon Mac：

1. 解压下载文件。
2. 将 `AndroidTools.app` 拖入 `/Applications`。
3. 首次启动时，在 Finder 中右键应用并选择“打开”。

当前公开构建使用 ad-hoc 本机签名，尚未进行 Apple Developer ID 签名和公证。macOS 可能显示“无法验证开发者”的提示。确认文件来自本仓库 Release 后，可使用右键“打开”完成首次启动。

也可以在终端中移除下载隔离属性：

```bash
xattr -dr com.apple.quarantine /Applications/AndroidTools.app
open /Applications/AndroidTools.app
```

## 系统要求

- macOS 13 Ventura 或更高版本。
- Android 设备已开启开发者选项和 USB 调试或无线调试。
- 部分功能需要以下外部工具：
  - `adb`：设备连接、传输、安装和截图。
  - `jadx`：APK 反编译。
  - `apktool`：APK 解码工程重建。

工具可在应用的 Settings 页面检测、安装或手动指定路径。

## 快速使用

### 无线调试

1. 在 Android 开发者选项中开启“无线调试”。
2. 选择“使用配对码配对设备”。
3. 在 AndroidTools 的 ADB 页面输入配对地址和一次性配对码，点击 Pair。
4. 使用无线调试主页面显示的连接地址点击 Connect。

配对端口与连接端口通常不同。应用会保存地址，但不会保存配对码。

### 文件传输

只有一台在线设备时会自动选中；多台在线设备时必须选择目标设备。常用 Android 目录为 `/sdcard/Download`。

### APK 工作流

jadx 输出主要用于阅读和分析，不能直接当作 apktool 重建工程。重建功能要求目录由 apktool 解码产生，并包含 `AndroidManifest.xml`。重建出的 APK 默认未签名，安装到设备前通常还需要 `apksigner`。

## 隐私

AndroidTools 不包含账户系统、遥测、广告、分析 SDK 或项目自有服务器。应用配置保存在本机 `UserDefaults`，设备和文件操作由用户主动触发。完整说明见 [PRIVACY.md](PRIVACY.md)。

## 从源码构建

### Xcode

```bash
git clone https://github.com/viptyree/AndroidTools.git
cd AndroidTools
xed Package.swift
```

在 Xcode 中选择 `AndroidTools` scheme 后运行。

### 命令行

```bash
swift build
swift test
```

生成可双击运行的 Release 应用：

```bash
chmod +x scripts/build-app.sh
./scripts/build-app.sh release
open dist/AndroidTools.app
```

应用需要运行用户主动选择的本地工具和访问用户选择的文件，因此当前未启用 App Sandbox。

## 项目结构

- `Sources/AndroidTools/Views`：SwiftUI 功能页。
- `Sources/AndroidTools/Components`：通用界面组件和文件面板。
- `Sources/AndroidTools/Services`：进程执行、ADB、APK 和工具管理。
- `Sources/AndroidTools/Models`：设备、远程文件、日志、偏好设置和解析逻辑。
- `Tests/AndroidToolsTests`：解析、持久化、设备选择和命令参数测试。
- `Support`：应用图标和 `Info.plist`。
- `scripts/build-app.sh`：`.app` 打包和 ad-hoc 签名脚本。

## 开源许可

项目代码使用 [MIT License](LICENSE)。adb、jadx、apktool、Homebrew 和 Android 平台工具均为独立第三方项目，适用各自的许可证和条款。

## 当前限制

- 尚未加入 APK 自动签名流程。
- 公开构建尚未进行 Developer ID 签名和 Apple 公证。
- 自动化测试覆盖核心解析、持久化和命令构造；ADB 真机交互仍需要实际 Android 设备验证。
