# AndroidTools 隐私政策

生效日期：2026年8月6日

AndroidTools 是一款开源、以本地运行为主的 macOS 工具。项目不提供账户系统，不运营后端服务器，也不集成广告、遥测、崩溃上报或第三方分析 SDK。

## 本地保存的信息

AndroidTools 使用 macOS `UserDefaults` 保存用户主动设置的界面偏好和路径信息，包括：

- 当前打开的功能页；
- 最近选择的 ADB 设备序列号；
- 无线调试配对地址和连接地址；
- APK、输出目录、传输目录、截图目录及相关文件路径；
- adb、jadx、apktool 的手动可执行文件路径。

无线调试的一次性配对码不会持久化。AndroidTools 不会主动读取通讯录、照片图库、浏览器数据、密码、钥匙串或其他与功能无关的数据。

## 文件和设备操作

文件传输、APK 安装、截图、反编译和重建操作仅在用户主动点击后执行。应用通过本机安装的 adb、jadx 和 apktool 处理用户选择的数据。

当用户通过 ADB 连接 Android 设备时，数据会在用户的 Mac 与指定 Android 设备之间传输。无线 ADB 连接可能经过用户所在的本地网络。项目维护者无法访问这些传输内容。

## 外部工具和网络访问

在 Settings 页面选择安装工具时，AndroidTools 会调用本机 Homebrew。Homebrew 及其下载源可能按照各自的隐私政策处理网络请求、IP 地址和下载日志。AndroidTools 不控制这些第三方服务。

AndroidTools 本身不向项目维护者发送设备地址、文件路径、文件内容、命令输出或使用情况。

## 数据删除

用户可以通过以下方式删除本地数据：

1. 在应用中修改或清除相关路径；或
2. 删除应用偏好：

```bash
defaults delete com.androidtools.mac
```

卸载 `/Applications/AndroidTools.app` 不一定会自动删除 `UserDefaults` 中的偏好。

## 开源审查

AndroidTools 的源代码公开在 GitHub，用户可以审查数据处理和外部命令执行逻辑。发布构建尚未进行 Apple Developer ID 公证。

## 政策变更

若未来加入遥测、在线服务、账户、云同步或其他会改变数据处理方式的功能，本政策会在相应版本发布前更新。

## 联系方式

隐私问题可通过本项目 GitHub Issues 提交。请勿在公开 Issue 中附加设备序列号、私有 IP、敏感文件路径、配对码或个人文件内容。
