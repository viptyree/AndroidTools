# 第三方组件许可声明

本应用不随安装包分发下列外部工具二进制；它们在运行时由用户环境提供或由平台包管理器安装。各工具遵循其自身许可证，用户应遵守对应条款。

## 外部工具

| 工具 | 用途 | 上游/许可（以官方发布为准） |
|---|---|---|
| Android SDK Platform-Tools (`adb`) | 设备通信、安装、截图、shell | Google Android SDK Terms / Apache-2.0 代码 |
| jadx | APK 反编译为 Java 视图 | Apache-2.0（https://github.com/skylot/jadx） |
| apktool | APK 解码/重建 | Apache-2.0（https://github.com/iBotPeaches/Apktool） |
| Android SDK Build-Tools (`apksigner`, `zipalign`, `aapt2`) | 签名/验签、对齐、解析 | Android SDK 许可条款 |
| OpenJDK / Java | 运行 jadx/apktool/apksigner | GPLv2 with Classpath Exception |
| scrcpy | 屏幕镜像 | Apache-2.0（https://github.com/Genymobile/scrcpy） |
| FFmpeg | 视频处理辅助（当前仅探测） | LGPL/GPL（取决于构建，用户自装） |
| Tesseract OCR | 本地文字识别 | Apache-2.0（https://github.com/tesseract-ocr/tesseract） |

## 应用内依赖

| 组件 | 许可 |
|---|---|
| Tauri 2 / tauri-build / tauri-plugin-dialog | MIT / Apache-2.0 |
| Rust crates: serde, serde_json, thiserror, async-trait, tokio, rusqlite(bundled SQLite 公有领域), zip, sha2, uuid, chrono, regex, portable-pty, base64, libc | 各自 MIT/Apache-2.0/BSD 许可 |
| SQLite | Public Domain |
| React, React DOM, Zustand | MIT |
| Vite, TypeScript, Tailwind CSS, PostCSS, Autoprefixer | MIT / Apache-2.0 |
| @tauri-apps/api, @tauri-apps/plugin-dialog | MIT / Apache-2.0 |
| @xyflow/react (React Flow) | MIT |
| @xterm/xterm, @xterm/addon-fit | MIT |
| Monaco Editor, @monaco-editor/react | MIT |
| lucide-react | ISC |
| Vitest, Testing Library, jsdom | MIT |

完整依赖树与版本见 `package-lock.json`、`src-tauri/Cargo.lock`（首次构建生成）。
