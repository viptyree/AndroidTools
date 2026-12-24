# MIGRATION_AUDIT — 旧 SwiftUI 应用到 Tauri 2 新实现

- 旧仓库冻结 commit：`49373b1afa7eb71d8839a4f87b0f6e3ac29fcf80`（`main`，2026-12-24 本地核对）
- 旧仓库位置：`/Volumes/Macintosh HD/Tools/AndroidTools`（保留且未修改）
- 新工程位置：`AndroidTools-Tauri/`（同一仓库内独立目录，独立构建）
- 旧版测试基线：`swift test` → **15 tests, 0 failures**（本地 macOS x86_64，2026-12-24）
- 旧版 Bundle ID：`com.androidtools.mac`，版本 `0.2.0 (2)`

## 1. 旧源码逐文件映射

| 旧文件 | 旧职责与行为 | 新模块 / 命令 | 迁移说明与验证 |
|---|---|---|---|
| `Sources/AndroidTools/AndroidToolsApp.swift` | App 入口与窗口 | `src/main.tsx`、`src/app/AppShell.tsx`、`src-tauri/src/main.rs`、`lib.rs` | Tauri 2 窗口 1320×860，最小 900×620；Rust `run()` 初始化 SQLite 与 `AppContext` |
| `AppState.swift` | 全局 `isBusy`、动作编排、日志、错误弹窗 | `src-tauri/src/context.rs`、`src/stores/appStore.ts`、`src/components/TaskPanel.tsx` | 全局布尔锁替换为 `TaskRecord` + `TaskEvent` + `run_task`；长任务异步不阻塞 UI；`isBusy` 拆分到每页 `busy` label |
| `Models/Models.swift` `ADBDevice` / `DeviceResolver` | 单设备自动选、多设备拒绝、`offline`/`unauthorized` 保留 | `domain/mod.rs` `Device`/`resolve_device`、`commands/` | 新增 `authorizing`/`no permissions` → unknown/offline；测试 `resolves_single_device_automatically`、`refuses_multiple_unselected_devices`、`ignores_offline_when_selecting` |
| `ADBOutputParser.parseDevices` | 固定列 `device -l` 解析 | `domain::parse_adb_devices` | 容忍 daemon 行、空行、`no permissions`；测试 `parses_daemon_lines_and_metadata` |
| `ADBOutputParser.parseRemoteEntries` | 解析 `ls -1Ap` | `domain::parse_remote_entries` | 处理 CRLF、ANSI 残留、Unicode、排序；测试 `parses_remote_entries_with_unicode_and_sorting` |
| `Models/PreferenceKeys.swift` | UserDefaults 键保存 Tab/设备/地址/APK/传输/截图 | `settings_*` 命令 + SQLite `settings` 表 | 旧键映射见 `commands/settings.rs::settings_import_legacy`；旧值备份到 `legacy.migration.backup`；配对码不迁移；测试 `settings_roundtrip` |
| `Models/PreferenceKeys.swift` `AndroidRemotePath` | 空路径默认 `/sdcard/Download`，拒绝 `/Users/` 误存 | `security::normalize_remote_path`、各命令默认值 | 新增拒绝 `..`、控制字符、要求绝对路径；测试 `remote_path_rejects_traversal_and_quotes` |
| `Services/ProcessRunner.swift` | `Process.executableURL` + args 数组、stdout/stderr 分流 | `runtime/process.rs` `SystemRunner` | 增加 timeout、取消 token、输出上限、`setsid` 进程树强杀；测试 `captures_output_and_status`、`enforces_timeout`、`honors_cancel_flag`、`reports_missing_program` |
| `Services/ADBService.swift` `devices/pair/connect/disconnect/start/kill` | ADB 基础连接命令 | `services/adb.rs`、`commands/devices.rs` | 主机/端口校验（`validate_address`），配对码脱敏，端口不同的提示保留；测试 `pair_failure_redacts_one_time_code_in_error` |
| `ADBService.push/pull` | 逐文件 push/pull，首错即抛 | `services/adb.rs::push/pull`、`commands/files.rs` | 返回逐文件 `FileOpResult`（部分成功），支持 skip/rename/overwrite；push 走 argv 不拼 shell；测试 `push_passes_unicode_and_space_paths_verbatim_as_argv`、`pull_skip_policy_does_not_overwrite_or_call_adb` |
| `ADBService.install` | `install -r`，校验扩展名与成功 | `services/adb.rs::install`、`commands/apps.rs::apps_install` | 保留校验，新增 `install-multiple`、安装后任务事件；`apps.rs` 解析测试 |
| `ADBService.listDirectory` | `ls -1Ap -- '<path>'` | `services/adb.rs::list_remote` | `shell_quote` 单引号转义；输出作为单 argv 传给 `adb shell`；测试 `list_remote_quotes_special_characters_as_single_shell_argument` |
| `ADBService.captureScreenshot` | `exec-out screencap -p` 保存字节 | `services/adb.rs::screenshot_bytes`、`services/media.rs::screenshot` | 使用二进制 `run_raw`，校验 PNG 签名；测试 `validates_png_signature` |
| `ADBService.latestScreenshotPaths` | `ls -1t` 排序取前 N | `services/media.rs::latest_screenshots` | 过滤图片扩展名，数量 clamp 1..50，逐项拉取返回结果 |
| `Services/APKService.swift` `decompile` | jadx `--show-bad-code --log-level error`，exit 3 + 输出目录存在视为部分成功 | `services/apk.rs::jadx_decompile` | 保留 exit 3 逻辑并返回 `status: "partial"` + `errorCount`；日志清洗 `clean_jadx_output`；测试 `jadx_exit_3_is_partial_success`、`cleans_jadx_progress_and_parses_error_count` |
| `APKService.rebuild` | apktool build，要求 `AndroidManifest.xml` | `services/apk.rs::apktool_decode/apktool_build` | 新增解码；拒绝 jadx 目录构建；测试 `apktool_build_rejects_jadx_directory` |
| `JADXOutput` | 退出码 3、清理进度行、错误计数 | `services/apk.rs::{clean_jadx_output, jadx_error_count, JadxOutcome}` | 同上；前端 `ApkPage` 显示“部分成功”+错误数，任务日志标 warning 而非 success |
| `ToolSettingsStore.swift` | adb/jadx/apktool 手动路径 + 自动探测 + Homebrew 安装 | `services/tools.rs` `ToolRegistry`、`commands/system.rs`、`commands/settings.rs` | 扩展到 10 个工具（adb/jadx/apktool/apksigner/zipalign/aapt2/java/scrcpy/ffmpeg/tesseract）；手动路径校验存在与可执行位；macOS brew / Windows winget / Linux 提示不自动提权 |
| `Views/RootView.swift` | 5 标签页 | `src/app/AppShell.tsx`、`src/app/CommandPalette.tsx` | 9 模块导航 + 顶部设备选择器 + 可折叠侧栏 + 底部任务面板 + 状态栏 + ⌘K 命令面板 |
| `Views/ADBView.swift` | 设备列表、配对/连接、server、浏览 | `pages/DevicesPage.tsx`（实际路径 `src/features/devices/DevicesPage.tsx`） | 新增设备信息、Root 检测、重启确认、指标采样、断线保护 |
| `Views/APKView.swift` | jadx/apktool 路径选择与执行 | `src/features/apk/ApkPage.tsx` | 新增导入分析、对齐/签名/验签、APK 差异、工作区 Monaco 浏览、全文搜索 |
| `Views/FileTransferView.swift` | 推送/拉取/浏览 | `src/features/files/FilesPage.tsx` | 双栏、逐文件结果与失败重试、收藏/最近、重命名/建目录/删除确认、预览 |
| `Views/ScreenshotsView.swift` | 截图与拉取最新 | `src/features/media/MediaPage.tsx` | 新增录屏（可取消）、scrcpy、OCR、图片标注、媒体历史 |
| `Views/SettingsView.swift` | 工具状态卡片与安装 | `src/features/settings/SettingsPage.tsx` | 新增诊断、设置导出、旧版导入预览、数据清理、本地 AI 适配器（默认关闭） |
| `Components/Components.swift` | 通用按钮/日志/错误弹窗 | `src/components/ui.tsx`、`TaskPanel.tsx` | 错误/长输出可滚动复制，toast 只作反馈不作为证据；确认对话框支持强制勾选 |

## 2. 旧版五页面之外的新增功能

- Devices：设备详情、root 检测（`su` 二次允许）、重启（确认 + 模式）、指标监控。
- Apps：应用列表/筛选、Split 安装、卸载、提取 APK + manifest、启动/强停、清除数据（双重确认）、权限信息、启用/停用。
- APK：apktool decode/build、zipalign、apksigner sign（密码经 env 传递、不落盘）/verify、差异对比、工作区树/Monaco 预览/全文搜索、import 安全校验（ZIP 炸弹/条目数/路径穿越）。
- Files：本地/远端双栏、收藏、重命名/新建目录/删除（确认，本地优先回收站）、预览、冲突策略与仅失败重试。
- Media：record、scrcpy start/stop、OCR（tesseract）、图片标注导出 PNG、历史。
- Terminal：xterm PTY `adb shell`、logcat 实时流（5000 行环形缓冲、过滤/暂停/搜索/导出）、预定义一次性命令。
- Tasks：React Flow 可视化工作流编辑器 + Rust 执行引擎（32 类节点、校验、dry-run、运行/暂停/恢复/取消/审批/重试/循环/并行、历史与恢复、4 个模板）。
- Settings：10 个工具探测与安装、诊断、设置导出、旧设置导入、AI 适配器。

## 3. 风险与未迁移/已知差异

- 旧版全局 `isBusy` 的串行体验被按页 `busy` 取代；同一设备写操作在引擎层通过 `selected_device` 解析和运行控制避免并发误操作，但文件管理器多命令并发未实现全局设备写锁（`files.push/pull` 可同时运行，后端各自使用 `-s` 目标设备）。**未验证项**：真机上并发写互斥压力测试。
- 旧版 `latestScreenshotPaths` 的排序依赖 `ls -1t`；新实现过滤图片类型后按同样顺序取 N，同 mtime 排序由设备 `ls` 决定。
- `ToolSettingsStore` 的 Homebrew 自动安装扩展为 brew/winget；未在 Windows/Linux 实机验证。
- 旧 SwiftUI 应用仍原样保留，可独立构建。
- 真机、Windows、Ubuntu、Developer ID 公证等未在当前 macOS 环境验证，见 `docs/TEST_MATRIX.md` 的 `needs_device_verification` / `not_run_in_this_environment` 标记。
