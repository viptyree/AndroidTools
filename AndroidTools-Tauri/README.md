# AndroidTools（Tauri 2 跨平台版）

本地优先的 Android 设备与 APK 工作台。Tauri 2 + Rust 后端 + React/TypeScript 前端，九大模块：Dashboard、Devices、Apps、APK、Files、Media、Terminal、Tasks（可视化工作流编辑器）、Settings。

原 SwiftUI 版本保留在上级仓库 `Sources/` 中，未修改；本目录为独立新工程（`AndroidTools-Tauri/`）。

## 功能一览

- **Devices**：ADB 设备发现（自动/显式选择）、无线配对/连接（配对码一次性、端口区分）、断开、Server 启停确认、设备信息、Root 检测（su 二次允许）、重启（强制确认）、指标采样。
- **Apps**：应用列表/搜索（第三方/系统）、APK & Split 安装、卸载/清除数据/停用确认、启动/强停、权限信息、提取 APK（含 manifest）。
- **APK**：安全 ZIP 导入分析、aapt2/apksigner 摘要、jadx 反编译（退出码 3 = 部分成功 + 错误数）、apktool 解码/构建、zipalign、apksigner 签名（密码不落 argv/日志/DB）、验签、APK 差异对比、工作区树/Monaco/图片预览、全文搜索。
- **Files**：双栏本地↔设备文件管理、逐文件 Push/Pull 结果与失败重试、冲突策略、建目录/重命名/删除（确认 + 受保护路径）、预览、收藏/最近。
- **Media**：截图（PNG 校验）、最新 N 张截图过滤拉取、录屏（可取消）、scrcpy 投屏、本地 OCR、图片矩形标注导出 PNG、历史。
- **Terminal**：xterm PTY `adb shell`、Logcat 实时流（5000 行环形缓冲、过滤/暂停/搜索/导出）、预定义一次性命令。
- **Tasks**：React Flow 工作流编辑器 + Rust 执行引擎（32 类节点、类型/环校验、dry-run 零调用、条件/并行/汇合/循环/重试/审批/取消/暂停恢复、历史与恢复、4 个模板、导入导出不自动运行、秘密不持久化）。
- **Settings**：10 个工具探测与安装、手动路径、诊断、设置导出、旧版 UserDefaults 预览导入、数据清理、本地 AI 适配器（默认关闭，显式调用）。

详细规格见 `docs/`：`MIGRATION_AUDIT.md`、`PRD.md`、`UI_SPEC.md`、`IPC_CONTRACT.md`、`WORKFLOW_SPEC.md`、`SECURITY.md`、`TEST_MATRIX.md`、`RELEASE.md`。

## 开发

环境：Node 20+、Rust stable、macOS 13+（Xcode Command Line Tools）；Linux 需 `libwebkit2gtk-4.1-dev` 等；Windows 需 WebView2。

```bash
cd AndroidTools-Tauri
npm install
npm run tauri dev      # 桌面开发
npm run build          # 前端类型检查 + 构建
npm test               # Vitest
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri build    # 生成 Release .app
```

> 网络受限时可在 `src-tauri/.cargo/config.toml` 配置 crates 镜像；本项目默认未强制覆盖你的全局 Cargo 配置。

## 数据位置

- SQLite：macOS `~/Library/Application Support/com.androidtools.desktop/androidtools.db`（Tauri `app_data_dir`）。
- 设置/任务/事件/工作流/运行/节点运行/产物/收藏/媒体历史/工具安装记录均存于此。
- 不存储配对码、Keystore 密码、AI API Key 或秘密；工作流节点字面秘密字段与运行输入敏感键在持久化前剥离/替换为 `***`。

## 安全要点

- 所有外部命令 `Command::new(...).args(argv)`，不使用宿主 shell 拼接；Android 远端 shell 命令使用单引号转义并作为单一 argv。
- 设备/地址/包名/路径/归档条目均有后端校验；删除与重启需显式确认。
- 子进程进程组取消（`setsid` + `SIGKILL(-pid)`）、超时与输出上限。
- APK ZIP 炸弹/条目数/解压大小/路径穿越校验。
- 应用默认不联网；Monaco 本地打包；AI 适配器必须用户开启并显式点击才发送到自配 endpoint。

## 已知限制与未验证项

- 真机设备矩阵、Windows x64、Ubuntu 24.04 实机、Developer ID 签名/公证、DMG、Playwright E2E 尚未验证/未实现，详见 `docs/TEST_MATRIX.md` 与 `docs/RELEASE.md`。
- 当前 macOS 产物为 ad-hoc 签名。

## 许可

MIT（见 `LICENSE`）。第三方工具（adb、jadx、apktool、apksigner、zipalign、aapt2、Java、scrcpy、FFmpeg、Tesseract 等）的许可与来源见 `docs/THIRD_PARTY.md`；应用不捆绑这些二进制。
