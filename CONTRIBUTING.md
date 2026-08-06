# 参与贡献

感谢参与 AndroidTools。

## 开发环境

- macOS 13 或更高版本
- Xcode 16 或兼容的 Swift 6 工具链
- 可选：adb、jadx、apktool，用于真机和 APK 工作流验证

## 开始开发

```bash
git clone https://github.com/viptyree/AndroidTools.git
cd AndroidTools
swift build
swift test
```

也可以使用 Xcode 打开：

```bash
xed Package.swift
```

## 提交原则

- 命令执行必须使用 `Process.executableURL` 和参数数组，不要通过 `/bin/sh -c` 拼接用户输入。
- 设备序列号、IP 地址、远程路径、本地路径和配对码都应视为不可信输入。
- 长时间任务不得阻塞 SwiftUI 主线程。
- 新增解析、设备选择、持久化或命令参数逻辑时应增加单元测试。
- 不要提交设备序列号、私有 IP、配对码、个人文件路径、签名证书或其他敏感数据。
- 提交前运行 `swift build` 和 `swift test`。

项目的详细工程规则见 `AGENTS.md`。

## Issue 与 Pull Request

提交 Issue 时请说明 macOS 版本、Android 版本、连接方式、复现步骤和已隐藏敏感内容的错误日志。

Pull Request 应聚焦单一问题，说明用户可见变化、验证方式及尚未覆盖的场景。涉及界面变化时建议附上截图。

## 行为准则

请保持专业、尊重和建设性的交流。骚扰、歧视、泄露隐私或发布恶意内容的行为不会被接受。
