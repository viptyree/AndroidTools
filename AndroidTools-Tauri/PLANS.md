# AndroidTools — Tauri 2 跨平台全功能重构实施计划

> 计划版本：1.0 · 2026-12-24  · 目标交付：macOS / Windows / Ubuntu 全功能正式版  · 参考仓库：<https://github.com/viptyree/AndroidTools>
>
> 计划性质：**实施规格与验收合同，不是已完成声明**。本计划依据仓库 main 分支当前 SwiftUI 源码、README、AGENTS、TASKS、测试及用户提供的五张截图制定。迁移时冻结仓库 commit SHA，实施模型需在本地重新核对源文件并生成逐条审计报告。原仓库保留不修改；新项目放独立 `AndroidTools-Tauri` 目录或新仓库。

## 0. 项目执行规则（必须遵守）

1. 一次性开发**全部功能**：Dashboard / Devices / Apps / APK / Files / Media / Terminal / Tasks / Settings 九大模块，含**完整可视化工作流编辑器**。允许按依赖关系分阶段开发与验证，但不得以阶段完成替代最终完整交付。
2. 每个功能必须贯通：UI 操作 → 表单验证 → Tauri IPC → Rust 服务 → 工具调用/数据处理 → 状态反馈 → 任务日志 → 测试。**禁止 mock 冒充生产功能、假按钮、TODO 占位、假日志或静态成功提示**。
3. 先对照旧源码生成 `docs/MIGRATION_AUDIT.md`，列出旧功能、原方法、原参数、持久化键、测试、向新组件映射、验证证据。不允许靠截图猜代码。所有无法验证的第三方行为在测试环境标为 `needs_device_verification`，不可标称通过。
4. 本地优先，默认不需要账户、不上传任何设备、APK、日志、文件、签名密钥或凭证；仅工具下载、用户显式触发的更新检查与未来可选 AI 适配器需要联网。
5. 自动化工作流提供节点化编辑器、类型检查、条件分支、并行执行、重试、超时、取消、恢复、日志、变量与秘密管理、导入导出及运行历史；不能只做静态画布。
6. 支持 macOS 13+（ARM64/x64）、Windows 10/11 x64、Ubuntu 24.04 LTS x64；macOS Universal 可通过双架构构建或发布独立包交付。实际最低环境以 CI 实测与官方依赖兼容性确认。
7. 任何潜在破坏性动作（卸载、清数据、文件覆盖/删除、重启设备、Root 写入、签名覆盖、批量任务）要求明确目标、预览与确认；高风险动作默认禁止工作流静默执行。
8. 保留合理的开源许可、第三方工具许可声明及来源；不可绕过 Android 安全机制、签名要求、用户授权或设备访问控制。

## 1. 仓库事实基线（源码核对）

### 1.1 已有结构
- `Package.swift`：Swift Package macOS 原生程序。
- `Sources/AndroidTools/AndroidToolsApp.swift`：应用入口。
- `Sources/AndroidTools/AppState.swift`：共享状态、动作编排、日志、Busy/error 管理。
- `Sources/AndroidTools/Models/Models.swift`：`ADBDevice`、`RemoteEntry`、`OperationLog`、`DeviceResolver`、`ADBOutputParser`。
- `Sources/AndroidTools/Models/PreferenceKeys.swift`：UserDefaults 保存 Tab、设备、地址、APK、传输、截图路径；无线配对码不保存。
- `Sources/AndroidTools/Services/ProcessRunner.swift`：使用 `Process.executableURL` + `arguments` 运行子进程，不在宿主 shell 拼接用户输入；stdout/stderr 分流收集。
- `Sources/AndroidTools/Services/ADBService.swift`：设备、配对/连接/断开、Server、push/pull、安装、远程列表、截图、最新截图。
- `Sources/AndroidTools/Services/APKService.swift`：jadx 反编译、apktool 重新构建、Homebrew 安装工具；jadx 退出码 3 且目录存在视为部分成功。
- `Sources/AndroidTools/Services/ToolSettingsStore.swift`：adb/jadx/apktool 自动探测、手动可执行文件路径及 brew 安装。
- `Sources/AndroidTools/Views/{RootView,ADBView,APKView,FileTransferView,ScreenshotsView,SettingsView}.swift`：五个标签页。
- `Tests/AndroidToolsTests`：解析、参数、持久化等测试；`TASKS.md` 记录历史 15 测试通过，但**不代表新项目或真机通过**。
- `.github/workflows/ci.yml`：现有 macOS CI，需重建跨平台 CI。

### 1.2 原功能关键行为（必须保持）
- 单台在线设备自动选择；多台在线设备时要求手动选定，不能误操作其他设备。
- `adb devices -l` 读取设备及状态；保留 `offline`、`unauthorized` 状态展示。
- `adb pair <host:pair_port> <one-time-code>`：**配对端口不等于连接端口**；配对码只在内存、日志脱敏。
- `adb connect <host:connect_port>`；`adb disconnect [address]`；`adb start-server` / `adb kill-server`。
- `adb -s <serial> push <local> <remote>` 与 `pull`；多个文件可逐个执行并汇总结果。`adb -s <serial> install -r <apk>`。
- 远程目录当前使用 `adb -s <serial> shell "ls -1Ap -- '<remote-path>'"`，由 `ADBOutputParser` 解析。新实现必须对各种 Android shell/空格/特殊字符/软链接/权限错误增强，不依赖单一脆弱字符串解析。
- 实时截图 `adb -s <serial> exec-out screencap -p`，直接保存字节；拉取截图使用远端目录按修改时间排序的最新 N 项（原逻辑 1..50）。
- `jadx --show-bad-code --log-level error -d <output> <apk>`；退出 3 + 输出目录存在应显示**部分成功与方法错误数**，不可假报全部成功。
- `apktool b <decoded-dir> -o <output.apk> -f`，项目必须包含 `AndroidManifest.xml`；**jadx 的可读代码不等于 apktool 可构建源码**。
- 工具手动路径优先，其次自动扫描；错误弹窗可复制完整错误文字；已有偏好值不应无故丢失。

### 1.3 已知旧项目限制与需修复问题
- 原版没有 APK 签名、完整 `apktool d`、应用列表、scrcpy、终端、可视化工作流；均须新实现。
- `AppState.isBusy` 是全局布尔值，长任务堵塞其它操作；重构为多任务调度、设备互斥与资源锁。
- 旧 `ProcessRunner` 没有明确 timeout / cancellation / output size limit；新引擎加入进程树取消与安全限额。
- 旧 `ADBOutputParser.parseDevices` 依赖固定输出列；新解析覆盖 adb daemon 文本、设备状态、缺少元数据及异常输出。
- 旧 `listDirectory` 依赖 `ls` 文本；迁移后以能力探测 + 可靠的远程路径元数据方案实现，失败时显示降级策略。
- 旧 `latestScreenshotPaths` 仅按名称排序并未严格校验 MIME/文件类型；新实现过滤文件、时间稳定排序、处理空结果。
- `ToolSettingsStore` 依赖 macOS PATH 和 Homebrew；跨平台以 ToolRegistry 取代。
- 原项目当前 README 说明公开 macOS Release 为 ad-hoc 签名，尚未 Apple Developer ID 公证；新发布需明确签名状态。

## 2. 技术架构与设计决定

### 2.1 选型
- 桌面：**Tauri 2**，Rust 后端，React + TypeScript + Vite 前端。
- UI：Tailwind CSS + shadcn/ui + Radix primitives + Lucide，Zustand 管理客户端短期交互状态。
- 工作流画布：`@xyflow/react`（React Flow）；图形编辑与执行相分离，**Rust 作唯一调度执行权威**。
- 终端：`@xterm/xterm` + addon-fit；后端 PTY 库须验证三平台可用性，**adb shell** 与本地进程分别隔离。
- 代码：Monaco 只用于源码/JSON/Smali 等浏览及受控编辑；巨型反编译文件虚拟化加载。
- 本地 SQLite（Rust `sqlx` / `rusqlite` 择一、迁移机制）；敏感信息走系统 Keychain / Credential Manager / Secret Service 或等效安全存储；不得将配对码、密钥密码写 SQLite 明文。
- Rust 异步运行时 Tokio；Serde DTO、`thiserror` 错误、`tracing` 日志、`tokio::process` 命令执行。
- 测试：Vitest、React Testing Library、Playwright 前端 E2E、Rust unit/integration、Tauri 驱动测试（按平台能力）、adb mock server / 假可执行文件、USB 与无线真机矩阵。
- 安全：最小化 Tauri capabilities / CSP、所有 IPC 白名单命令、命令参数数组、文件访问范围授权、沙盒化工作目录、输出限制、Secret redaction。
- 网络：安装器默认可选 GitHub 官方 Release / Android 官方下载源；curl 优先、能用系统安全传输 API 时同等支持，TLS、来源校验、checksum/signature、临时下载/原子安装/回滚。

### 2.2 项目结构
```text
AndroidTools-Tauri/
  PLANS.md
  docs/
    MIGRATION_AUDIT.md
    PRD.md
    UI_SPEC.md
    IPC_CONTRACT.md
    WORKFLOW_SPEC.md
    SECURITY.md
    TEST_MATRIX.md
    RELEASE.md
  src/
    app/{AppShell,Router,CommandPalette}/
    components/{layout,common,forms,status,dialogs}/
    features/{dashboard,devices,apps,apk,files,media,terminal,tasks,settings}/
    features/tasks/{canvas,nodes,inspector,run-history}/
    hooks/ stores/ lib/ types/ styles/
  src-tauri/
    src/
      commands/{devices,apps,apk,files,media,terminal,tasks,settings}.rs
      domain/{device,app,apk,task,workflow,tool}.rs
      services/{adb,apk,jadx,apktool,signing,filesystem,media,scrcpy,tools}.rs
      workflow/{validator,scheduler,executor,nodes,persistence,events}.rs
      runtime/{process,pty,locks,cancellation,stream}.rs
      platform/{macos,windows,linux}.rs
      db/{migrations,repository}.rs
      security/{path,permissions,secrets,redaction}.rs
    capabilities/ binaries/ icons/ migrations/
  tests/{fixtures,mocks,e2e,integration,devices}/
  .github/workflows/{ci.yml,release.yml}
```

### 2.3 分层边界
- React 只负责呈现、用户操作和订阅事件，不执行 shell、不直接访问任意磁盘。
- IPC DTO 版本化：`Result<T, AppError>`；`AppError {code,message,details,retryable,action_hint,task_id}`。
- Rust 服务进行严格参数验证、工具能力探测、运行、进度、解析、重试/取消，返回结构化结果。
- TaskManager 产生 task_id、持久化任务、关联设备序列号、stdout/stderr、启动/结束时间、取消 token。
- DeviceRegistry 处理自动发现、状态刷新、`selectedDeviceSerial`、会话断开重连、工具版本与属性缓存失效。
- ToolRegistry 统一工具版本、path、OS/arch、Java 运行时依赖、来源、校验和权限。
- RemoteFsService 防止路径注入和错误删除；必须处理 Android 权限/Scoped Storage/Root 能力差异。

## 3. UI 规范：Linear × VS Code

### 3.1 桌面结构
- 顶部：窗口标题、全局设备选择器（设备型号/连接状态/序列号）、全局搜索/命令面板、主题入口。
- 左侧宽 220–260px 可折叠导航：Dashboard、Devices、Apps、APK、Files、Media、Terminal、Tasks、Settings；图标及活动状态明确。
- 内容区：面包屑 + 标题/说明 + 页面主操作 + 分栏数据/操作区。
- 底部：可拖拽高度的 Task/Output/Terminal 面板；状态栏始终展示 ADB 状态、设备数量、运行/失败任务数、工具更新状态。
- 所有业务动作反馈：按钮 idle/hover/focus/disabled/loading/queued/succeeded/partial/failed/cancelled；不可只弹 toast 当作证据。
- 视觉 Token：背景 #F8F9FB、面板 #FFFFFF、边框 #E3E6EB、主色 #2869E6、错误 #D92D20、成功 #16803C（深色主题另设语义变量）；字体系统 Sans，日志/代码 monospace；间距 4/8/12/16/24/32px，圆角 6–10px，微阴影。
- 明暗主题及随系统；快捷键可配置；单个页面最小宽度 900px、建议 1200px，窄窗折叠侧栏不遮挡表单。
- 大数据表格虚拟滚动、多选、排序、筛选、复制、键盘操作、屏幕阅读器标签；所有危险按钮需明确名称和对象。
- 初始态、无设备态、无工具态、等待授权态、部分成功态、离线态、错误态独立设计。若设备断连，保留历史记录且清除不可用实时数据。
- 首页非造数：若无设备显示引导、连接入口与真实空状态。

### 3.2 通用按钮契约（所有页面继承）
| 控件 | 触发 | 输入/校验 | 状态 | 异常 | 测试 |
|---|---|---|---|---|---|
| 设备选择器 | 点击/键盘选择 | `devices[]`，只接受已枚举 serial | selectedDeviceSerial 更新、页面实时刷新 | 设备离线则失效并提示 | 单/多/0台，途中断线 |
| 刷新 | 点击或快捷键 | 当前页面 ID；防抖 | 刷新中→成功/错误，旧数据按策略保留 | 工具缺失/超时 | 重复点击、断线 |
| 浏览/选择文件 | 点击系统文件对话框 | 文件类型、沙盒授权、存在性 | selected / cancelled | 路径不存在/权限不足 | 空选择、特殊字符 |
| 运行任务 | 点击、快捷键或工作流触发 | 输入 Schema + device availability + capability + permissions | queued→running→success/partial/failure/cancelled | 结构化 AppError | 不执行副作用的 mock + 真机 |
| 取消 | 点击任务取消 | task_id、任务所有者 | cancelling→cancelled/partial | 进程不响应需强杀进程树 | 幂等、输出回收 |
| 清除日志 | 点击 | 当前视图/任务范围 | 清空可见筛选/独立删除持久日志 | 保留审计记录/需二次确认 | 多任务隔离 |
| 复制 | 点击 | 可见内容/脱敏 | clipboard updated | 剪贴板失败 | 敏感字段遮罩 |
| 导出 | 点击 | 导出路径、格式、范围 | export task + 可访问文件 | 目标已有/权限不足 | 内容一致性、隐私过滤 |

## 4. 功能模块与逐操作契约

每个表格列含：**动作/输入条件 → Rust 服务与具体命令模板 → 输出/状态 → 错误/验收**。`<...>` 为参数占位符，不是直接插入 shell；任何命令必须用独立 argv。设备专属 ADB 操作一律注入 `-s <serial>`。UI 按设备/权限/工具可用性控制按钮状态，但后端必须再次校验。

### 4.1 Dashboard（概览）
| 动作 | 触发/输入 | 服务/数据源 | 输出/状态 | 错误及测试 |
|---|---|---|---|---|
| 启动扫描 | 首次显示/手动刷新 | `ToolRegistry.detect`、`adb devices -l`、SQLite 查询最近任务 | 设备/工具/历史卡片真实数据 | 无工具/无设备为空状态，不造数据 |
| 打开最近 APK | 点击历史项；路径有效 | `project.open` | 跳转 APK 并加载 | 文件已移走→提示重选 |
| 继续任务 | 点击 task/run | TaskStore、可恢复任务检查 | 跳转运行日志/重新执行 | 不能恢复已失效设备任务；记录原因 |
| 快捷连接/安装/截图 | 点击入口 | 路由至相关模块预填上下文 | 页面正确定位 | 空设备可进入引导页 |

### 4.2 Devices（设备管理）
| 动作 | 前置条件/输入 | 命令/服务 | 成功 | 失败/测试 |
|---|---|---|---|---|
| 发现设备 | ADB 可用 | `adb devices -l` | 解析 device/offline/unauthorized，单设备自动选、多设备显式选 | daemon 启动消息/输出格式变化/无权限 |
| 无线配对 | 有效 host:port、一次性 code | `adb pair <host:pair_port> <code>`（代码用隐私安全通道，不在日志或命令展示配对码） | 配对成功后刷新；清除 code | 地址无效/超时/错误码/端口不同；秘密不落盘 |
| 无线连接 | 有效 host:connect_port | `adb connect <host:connect_port>` | 更新设备在线状态 | 拒绝连接、端口不可达 |
| 断开 | 当前连接或指定地址；无地址时先明确作用范围 | `adb disconnect <address>` | 设备下线 | 防止误断所有无线设备 |
| 启动/停止 ADB | ADB 存在，停止前确认活动任务 | `adb start-server` / `adb kill-server` | 状态刷新、运行中任务受影响告警 | 无权限/Server 重启竞争 |
| 设备详情 | 已授权在线设备 | `adb -s <serial> shell getprop`、`dumpsys battery`、`df`、`cat /proc/meminfo` 按能力读取 | 型号/SDK/CPU/电量/存储真实值 | OEM 差异，无法获取显示不可用 |
| 重启 | 用户明确确认设备/目标模式 | `adb -s <serial> reboot [recovery|bootloader]` | 任务完成、设备转 offline | 禁止无确认，权限和模式差异 |
| Root 检测 | 用户主动点击 | `adb -s <serial> shell id` + 可选 `su -c id`（二次允许） | 显示非 root/root 可用/未知 | 不静默提权；禁止未授权 root 操作 |
| 指标监控 | 设定采样周期 | `adb -s <serial> shell` 读取内存/CPU/电量 | 时间序列、停止采样按钮 | 命令不可用、设备离线、资源限额 |

### 4.3 Apps（安装应用）
| 动作 | 条件 | 命令 | 输出 | 异常/验收 |
|---|---|---|---|---|
| 列表/筛选 | 在线设备 | `adb -s <serial> shell pm list packages -3` / `-s`，按需 `dumpsys package` | 包名、版本、标签、类型；搜索/排序 | 包含系统包/大量记录/Unicode |
| 安装 APK | 选择 APK 文件 | `adb -s <serial> install -r <apk>` | 成功 + 包名/版本后验 | 签名冲突、低 SDK、磁盘满 |
| 安装 Split APK | 选择同套 base/config | `adb -s <serial> install-multiple -r <files...>` | 正确集合安装 | 错误拆分/版本不匹配 |
| 卸载 | 明确确认包名与设备 | `adb -s <serial> uninstall <package>` | 结果校验/刷新 | 系统应用限制、用户数据警告 |
| 提取 APK | 包名/已授权设备 | `pm path <package>` → 每条路径 `adb pull` 到工作目录 | base + split 完整文件及 manifest.json | 文件路径不可读、空间不足 |
| 启动/强制停止 | 包名存在 | `adb shell monkey -p <package> 1`（或解析启动 Activity 后 `am start`）/ `am force-stop <package>` | 执行结果 | 无启动 Activity/权限缺失 |
| 清除数据 | 双重确认包名/设备及不可逆后果 | `adb shell pm clear <package>` | 确认结果 | 系统策略/运行中应用 |
| 查看权限/信息 | 选中应用 | `dumpsys package <package>` / `pm list permissions` + 结构化解析 | 信息面板 | OEM 差异及权限限制 |
| 启用/停用 | 显式确认 | `pm enable <package>` / `pm disable-user --user 0 <package>` | 状态刷新 | 关键系统包警告 + denylist |

### 4.4 APK（逆向分析工作台）
| 动作 | 输入条件 | 命令/实现 | 输出 | 异常及验证 |
|---|---|---|---|---|
| 导入文件 | `.apk` / APK 集合路径存在 | Rust 检查 ZIP 结构/文件边界 | 工作区、包名/版本基础信息 | 损坏 ZIP、zip bomb 大小/条目限制 |
| 基础分析 | APK 已导入 | `aapt2 dump badging <apk>`、`apksigner verify --print-certs <apk>`（可用时）及 ZIP 解析 | 权限、SDK、ABI、DEX、证书 | 工具缺失保留可用字段，标未解析 |
| jadx 反编译 | APK+目录，允许写入 | `jadx --show-bad-code --log-level error -d <dir> <apk>` | 0→成功；3+结果目录→部分成功+错误数 | 其他退出码失败；UI 绝不标全成功 |
| apktool 解码 | APK + 输出目录 | `apktool d -f <apk> -o <dir>` | 可重建解码工程 | Manifest/资源失败；保留错误诊断 |
| 查看代码/资源 | 已有结果目录 | Rust 只读文件 API + Monaco + 虚拟树 | Java/Smali/XML/Assets/图片预览 | 非 UTF8/巨大文件/链接逃逸 |
| 全文搜索 | 指定工作区、查询词 | Rust 有限并发遍历/索引（排除二进制） | 跳转文件/行号，支持正则限时 | 高复杂度正则/巨型工程 |
| 重建 | 经 apktool 解码且 Manifest 存在 | `apktool b <dir> -o <apk> -f` | 未签名 APK 文件 | jadx 输出不可直接构建；明确提示 |
| 对齐 | 已有 APK；zipalign 可用 | `zipalign -f -p 4 <in> <out>` | aligned APK | 输入/输出不能意外覆盖 |
| 签名 | 对齐后 APK、keystore、别名、凭据许可 | `apksigner sign --ks <store> --ks-key-alias <alias> --out <out> <apk>`；密码经受控 stdin/安全方式，不暴露 argv | 签名 APK + `apksigner verify` 结果 | 密码不出现在日志/数据库；密钥失败不能污染源文件 |
| APK 差异对比 | 两个 APK | ZIP entries/manifest/permissions/DEX/resource hash 对比 | 结构化差异报告 | 内存与大小限制，说明不是语义等价分析 |
| 导出/编辑器打开 | 已有结果 | 系统文件对话框/外部程序安全启动 | 打开目录/JSON 报告 | 目录不存在/无权限 |
| 安装并启动 | 有已签名且验证 APK、在线设备 | 调用 Apps.install + launch | 安装结果/设备日志 | 签名不兼容/版本冲突 |

**严守边界：** `jadx` 只生成阅读用途的 Java 视图；`apktool d` 生成 Smali/资源工程，`apktool b` 重建；之后按 `zipalign → apksigner → verify → install` 执行。原 app 的 `jadx exit 3` 部分成功逻辑必须迁移。

### 4.5 Files（双栏文件管理器）
| 动作 | 输入 | 实现/命令 | 输出 | 异常/验收 |
|---|---|---|---|---|
| 浏览本地 | 授权目录 | Rust fs listing + metadata | 左栏面包屑、排序、搜索 | 权限、符号链接、超大目录 |
| 浏览远端 | 在线设备、远程目录 | 远程 `ls`/`stat` 能力探测；安全引号；必要时降级 | 右栏目录、文件大小/时间/类型 | OEM shell 差异、中文/空格、无权限 |
| Push | 本地多选 + 远端目录 | `adb -s <serial> push <file> <remote-dir>` | 逐文件进度/结果，成功与失败明细 | 断线/空间不足/冲突提示 |
| Pull | 远端多选 + 本地目的地 | `adb -s <serial> pull <remote> <local-dir>` | 逐文件结果 | 失败可重试、完整性验证 |
| 建文件夹/重命名 | 目标栏明确、路径有效 | 本地 fs 或远端 `mkdir` / `mv`（安全引用） | 即时刷新 | 同名、权限、路径跨设备 |
| 删除 | 多选且二次确认 | 本地回收站优先/远端明确不可恢复 `rm`（严格白名单及逐项确认） | 删除清单与结果 | 根目录/系统路径禁止；误选保护 |
| 预览/搜索 | 授权文件夹 | 文本/图片预览、有限遍历 | 预览/搜索列表 | 大文件、不支持格式 |
| 收藏/历史/排序 | 用户操作 | SQLite | 恢复目录及选择 | 已失效设备仅显示历史 |
| 冲突策略 | 同名目标存在 | Skip / Rename / Overwrite（预览） | 逐文件决策可复用 | 不允许默认静默覆盖 |

### 4.6 Media（截图与录屏）
| 动作 | 输入 | 执行 | 输出 | 异常/验收 |
|---|---|---|---|---|
| 实时截图 | 已连接设备/保存目录 | `adb -s <serial> exec-out screencap -p` | PNG 保存/预览/复制 | 空流、PNG 签名无效、磁盘不足 |
| 拉取最新 N 张 | 远端截图目录/N（1..50） | 读取远端文件清单、按 mtime 排序、过滤图片、逐个 `adb pull` | 图库、失败明细 | 空目录/权限/同时间排序 |
| 录屏 | 编码/分辨率/时长配置 | `adb -s <serial> shell screenrecord <remote-file>` + pull | 视频文件/状态可取消 | 设备版本限制、音频不一定支持 |
| scrcpy 投屏 | scrcpy 可用/设备在线 | 受控 scrcpy 子进程 `-s <serial>`，按版本探测参数 | 视频窗口/交互、结束控制 | USB/编码/黑屏/平台硬件解码 |
| 历史/导出/复制 | 已有媒体 | SQLite + 本地文件/剪贴板 | 预览、保存、复制 | 文件被移走需修复索引 |
| 图片标注/OCR | 用户选图 | 本地图像编辑/本地 OCR 适配器 | 新文件和文本 | 不自动上传；未装 OCR 时提示安装 |

### 4.7 Terminal（终端与日志）
| 动作 | 条件 | 实现 | 输出 | 异常/验收 |
|---|---|---|---|---|
| 打开 ADB shell | 在线设备 | `adb -s <serial> shell` 交互 PTY 或 stdin/stdout 桥接 | xterm 实时收发 | 断线、尺寸变化、退出码 |
| 执行一次性 ADB | 明确 argv/确认风险 | Rust Runner，不通过宿主 `sh -c` | stdout/stderr/exit/time | 超时/权限/特殊字符 |
| Logcat | 在线设备 | `adb -s <serial> logcat -v threadtime` | 实时过滤/暂停/搜索/导出 | 输出限流/缓冲环形队列 |
| 常用命令与历史 | 用户保存 | SQLite 模板（变量 schema） | 收藏/运行记录 | 不保存配对码及凭据 |
| 清空/保存日志 | 选中范围 | TaskStore | 精确范围更新 | 工作流引用仍保留审计索引 |

### 4.8 Tasks（可视化工作流编辑器：必交付）

#### 4.8.1 UI 编辑器
- 左侧：节点库/搜索/类别；中间：React Flow 画布（拖动、框选、多选、放缩、MiniMap、吸附、对齐、撤销/重做、复制、删除、分组）；右侧：所选节点 Inspector（参数、输入端口、输出端口、超时、重试、失败策略、设备绑定、预览命令）；底部：运行日志/事件/变量观察器。
- 顶部操作：`新建`、`打开`、`另存为`、`复制`、`导入 JSON`、`导出 JSON`、`校验`、`试运行（dry-run）`、`运行`、`暂停`、`恢复`、`取消`、`查看历史`。
- 自动保存草稿与版本快照；失败恢复到上次完整保存版本。保存格式带 schemaVersion，导入必须验证版本/签名和禁止未知可执行节点默认运行。

#### 4.8.2 节点规范（每个均为可执行节点）
| 节点 | 输入 schema | 输出 schema | 运行语义 |
|---|---|---|---|
| Start/End | workflows inputs/defaults | workflow status | 唯一 Start，至少一个可达 End |
| Select Device | serial/selection strategy | device handle | 多设备必须明确目标；不会广播默认执行 |
| Device Info | device handle | DeviceInfo | 设备属性/可选字段 |
| Connect/Pair | address, pairing credential | device state | code 为敏感临时变量 |
| APK Import/Analyze | file path | apk metadata/artifact | ZIP 限额、结构验证 |
| Jadx Decompile | apk, output dir, flags | sources artifact/partial errors | 部分成功独立分支 |
| Apktool Decode/Build | apk/project path | decoded/build artifact | 不混合源码类型 |
| Zipalign/Sign/Verify | apk, key reference | signed artifact | key 密码 secret ref |
| Install/Uninstall/Extract | device, package/apk | install/extract result | 卸载确认、失败传播 |
| Push/Pull/List Files | device, paths | file list/artifact | 冲突策略，跨设备锁 |
| Screenshot/Screenrecord | device, format, duration | image/video artifact | 捕捉数据和可取消 |
| Shell Command（受控） | predefined command ID + typed args | text/json/exit | 不接受任意隐式 shell；高风险需授权 |
| Parse JSON/Text | text, schema / extraction rule | typed variables | 转换失败状态 |
| Condition / Switch | boolean expression / enum | branch port | 安全表达式求值，禁 eval |
| Loop / ForEach | list, max iterations | iteration results | 上限和中断/失败处理 |
| Parallel / Join | branch graph, join policy | combined values | 限并发、资源锁、join all/any |
| Delay | duration <= policy max | completed | 可取消、持久化 |
| Manual Approval | prompt, timeout | approved/denied | 工作流强制人机确认 |
| Retry / Error Handler | policy, error object | new status | 幂等限制；指数退避+抖动 |
| Export Report | artifacts, export path | report path | 文件权限/隐私校验 |

#### 4.8.3 执行引擎合同
- 工作流存储：Workflow（id, name, version, schemaVersion, graphJson, timestamps）；WorkflowRun（id, workflowId, state, selectedDevice, started/ended, inputSnapshot）；NodeRun（runId, nodeId, state, retryCount, inputs, outputRef, error, timestamps）。敏感值不写 inputSnapshot。
- 验证：节点/边 ID 唯一，端口类型兼容、禁止非法环，受控 Loop 节点为唯一循环语义；必填入参、工具依赖、文件授权、设备能力、风险等级与资源锁预检。
- 引擎：持久化 DAG 调度；每节点 queued→waiting_approval→running→success/partial/failed/retrying/cancelled/skipped；Run paused/cancelling/recovering；事件带 sequence 与 timestamp。崩溃重启时非幂等节点**不得自动重放**，需人工处理。
- 最大任务数、单设备串行互斥（安装/重启/文件写入等写锁）、跨设备并发可配置、超时、退避、失败继续或停止、取消后进程树清理、结果校验/指纹。
- 变量引用 `${nodes.nodeId.outputs.field}`（在编辑器用类型化选择器），禁止 JavaScript eval/任意 shell 内插；敏感变量只能在受控密钥引用中使用。
- 执行每个副作用节点前由 Rust 再校验权限；危险动作需显式 Approval 节点并重新确认设备+范围，不能靠编辑器标识绕过。
- Dry-run：校验依赖、类型、变量、文件及工具存在性，展示预计命令/副作用清单，不运行外部副作用；严格标记无法静态验证的真机数据。
- 结果：节点日志、stdout/stderr、退出码、产物目录、校验摘要、失败建议；可重跑从失败节点/完整运行，非幂等节点受限制。
- 预置可运行模板：①手机提取 APK→分析→jadx+apktool 解码→打开工程；②apktool build→zipalign→sign→verify→install；③截图/录屏→pull→按设备/时间归档；④多设备批量安装（用户明确设备列表、每设备结果）。

#### 4.8.4 按钮级工作流验收
| 控件 | 启用与点击条件 | 成功状态 | 异常路径 | 测试 |
|---|---|---|---|---|
| 添加节点 | 节点类型在注册表 | canvas 新 ID + inspector | 不支持的节点类型拒绝 | 拖拽与键盘新增 |
| 连接端口 | source/target 类型匹配、无非法环 | edge 出现 | 类型冲突/环→拒绝原因 | 类型矩阵、图循环 |
| 校验 | 图已载入 | 按节点高亮错误；完整报错列表 | 错误图禁止运行 | 缺 Start/End/工具 |
| Dry-run | 图校验通过 | 命令预览/副作用清单，无真实执行 | 未授权路径/缺失工具 | 假 Runner 调用数=0 |
| 运行 | 图有效、风险授权和资源可用 | runId 与实时时间线 | offline/权限/失败分支 | mock/真机/并发 |
| 暂停/继续 | Run running/paused | 停止新节点调度/继续 | 运行中不可安全暂停进程则等待安全点 | 并行/持久化 |
| 取消 | 运行中/排队中 | 全部可取消子任务停止 | 已完成节点不回滚 | 取消幂等/进程树 |
| 导入/导出 | JSON 文档合法 | 可往返保真 | schema 不支持、危险节点未授权 | round-trip/恶意 JSON |
| 恢复 | 已有中断 Run | 幂等节点按策略继续 | 非幂等需要确认 | 断电/崩溃模拟 |

### 4.9 Settings（工具与环境）
| 动作 | 条件 | 实现 | 输出 | 异常/测试 |
|---|---|---|---|---|
| 检查工具 | 启动/点击 | 扫描 PATH、用户路径、常用 SDK 路径 | adb/jadx/apktool/apksigner/zipalign/aapt2/JDK/scrcpy/FFmpeg/OCR 状态 | 可执行但版本命令失败 |
| 设置/重置路径 | 选择文件/自动恢复 | ToolRegistry + 本地配置 | 状态、版本更新 | 非可执行文件、路径迁移 |
| 安装/更新 | 用户确认来源/版本 | macOS brew 或官方包；Windows winget/官方包；Ubuntu apt/官方包；curl 优先下载 | 进度、SHA 校验、原子切换、回滚 | 代理/校验失败/离线/权限不足 |
| 重装 | 当前工具/版本 | 下载工具链/包管理器标准流程 | 重新检测 | 进程使用中先提示 |
| 主题/语言/快捷键 | 用户修改 | 配置写入 SQLite/应用配置 | 即时生效 | 重启持久化 |
| 数据/日志导出/清理 | 范围确认 | SQLite export/retention | 可见结果与报告 | 隐私字段删减、可撤回提示 |
| 环境诊断 | 用户点击 | 检查驱动、PATH、adb server、权限、udev、平台依赖 | 可复制诊断报告 | 秘密脱敏 |
| AI 适配器 | 默认关闭，用户自行配置 | 仅接口与配置占位**不算 AI 功能**；本次交付须提供可调用的本地接口适配器及错误处理 | 可调用本地兼容服务（用户配置 endpoint） | 未配置就明确显示禁用；不得假答复 |

## 5. IPC 合同、数据类型与事件

### 5.1 命令分组（统一命名、后端再验证）
```text
system.get_status, system.detect_tools, system.install_tool, system.set_tool_path
adb.list_devices, adb.select_device, adb.pair, adb.connect, adb.disconnect, adb.server_action, adb.device_info, adb.reboot
apps.list, apps.install, apps.install_multiple, apps.uninstall, apps.extract, apps.launch, apps.force_stop, apps.clear_data, apps.package_info
apk.import, apk.inspect, apk.jadx, apk.decode, apk.build, apk.align, apk.sign, apk.verify, apk.diff, apk.search
files.list_local, files.list_remote, files.push, files.pull, files.rename, files.mkdir, files.delete, files.preview
media.screenshot, media.latest_screenshots, media.record, media.scrcpy_start, media.scrcpy_stop, media.ocr
terminal.open, terminal.send_input, terminal.resize, terminal.close, terminal.logcat_start, terminal.logcat_stop
tasks.list, tasks.get, tasks.cancel, tasks.retry, tasks.export_log
workflow.list, workflow.get, workflow.save, workflow.validate, workflow.dry_run, workflow.run, workflow.pause, workflow.resume, workflow.cancel, workflow.import, workflow.export, workflow.history
settings.get, settings.update, settings.export, settings.diagnostics
```
> 实施时修正所有命名为规范 ASCII 下划线形式，并生成 `docs/IPC_CONTRACT.md` 机器可读类型、权限、错误与事件规范；上表为能力清单，不是拼贴出可运行指令。

### 5.2 核心 DTO
```ts
type DeviceState = 'device'|'offline'|'unauthorized'|'unknown';
type TaskState = 'queued'|'running'|'waiting_approval'|'paused'|'retrying'|'success'|'partial'|'failed'|'cancelling'|'cancelled'|'interrupted';
type Severity = 'info'|'success'|'warning'|'error';
interface Device { serial:string; model?:string; product?:string; transportId?:string; state:DeviceState; lastSeen:string }
interface AppError { code:string; message:string; details?:string; retryable:boolean; actionHint?:string; taskId?:string }
interface Task { id:string; kind:string; status:TaskState; deviceSerial?:string; progress?:number; startedAt?:string; endedAt?:string; resultRef?:string; error?:AppError }
interface Workflow { id:string; schemaVersion:number; version:number; name:string; nodes:unknown[]; edges:unknown[]; updatedAt:string }
interface ToolStatus { id:string; installed:boolean; executablePath?:string; version?:string; source?:string; issue?:string }
```
- 事件 `device.changed`、`task.progress`、`task.output`、`task.changed`、`workflow.run.changed`、`workflow.node.changed`、`tool.changed` 需包含 `seq`、`timestamp`、`scopeId`；订阅失效应支持快照重取。
- 每条 IPC 明确 request/response JSON Schema、权限、脱敏字段、timeout/default、并发策略、错误码；TypeScript 类型从 Rust schema 生成或契约测试一致。

## 6. 数据库架构与迁移

### 6.1 建议表
- `settings(key PRIMARY KEY, value_json, updated_at)`：UI、工具路径、用户非秘密配置。
- `devices(serial PRIMARY KEY, model, metadata_json, last_seen)`：历史，仅作展示；设备在线需实际探测。
- `recent_projects(id, kind, path, device_serial, updated_at, metadata_json)`。
- `tasks(id, kind, state, device_serial, args_redacted, output_path, error_json, created_at, started_at, ended_at)`。
- `task_events(id, task_id, seq, level, message_redacted, occurred_at)`；限额、轮转、保留策略。
- `workflows(id, name, schema_version, revision, graph_json, created_at, updated_at)`。
- `workflow_versions(workflow_id, revision, graph_json, created_at)`。
- `workflow_runs(id, workflow_id, version, state, selected_device, inputs_redacted, started_at, ended_at)`。
- `workflow_node_runs(run_id, node_id, attempt, state, input_ref, output_ref, error_json, started_at, ended_at)`。
- `artifacts(id, run_id, node_id, kind, path, sha256, size, created_at)`。
- `file_favorites(id, device_serial_nullable, path, side, label)`。
- `media_history(id, device_serial, path, kind, created_at, metadata_json)`。
- `tool_installs(id, tool_id, version, os, arch, source, sha256, status)`。
- `command_templates(id, name, argv_template_json, risk_level)`。

### 6.2 原 UserDefaults 迁移
- 原 `PreferenceKeys`: `AndroidTools.selectedTab`, `AndroidTools.selectedDeviceSerial`, `AndroidTools.adb.pairAddress`, `.connectAddress`, `AndroidTools.apk.*`, `AndroidTools.transfer.*`, `AndroidTools.screenshots.*`, `AndroidTools.toolPath.*`。
- 新应用提供**导入旧设置**按钮，macOS 读取原 Bundle ID 域需以源码 `Info.plist` 确认；读取不到必须展示手工导入选项，不得读取其他 App 的私有沙盒。迁移前备份、新值校验、幂等、失败回滚；跨平台 Windows/Linux 不应尝试读取 macOS UserDefaults。
- 配对码无历史可迁移，不得保存；工具路径迁移后必须重新验证平台、文件存在与可执行权限。

## 7. 任务状态、进程和失败安全

- 用户点击动作后立即创建 Task id，UI 显示排队或运行状态；Rust 确认退出码+产物完整性后才标成功。
- 大输出采用环形缓冲 + 磁盘日志带配额，不卡 UI；脱敏配对码、密钥、访问令牌和用户敏感文件路径（按隐私设置）。
- ProcessRunner 使用 `Command::new(executable).args(argv)`，**宿主端禁止 `sh -c`、`cmd /C`、`powershell -Command` 直接拼用户文本**。当 Android 远端 shell 必须用命令字符串时采用专用安全引用、路径白名单和可测试编码，绝不直接拼接来自工作流的任意脚本。
- 资源锁：同设备写操作互斥、不同设备可并行；ADB server 重启是全局锁；同一目标 APK/目录的写入受文件锁保护。
- Timeout / cancellation：进程树正确终止、删除临时文件、标记部分产物、失败不覆盖旧成功文件；崩溃重启恢复状态时不得自动重放非幂等操作。
- 破坏性命令必须提供对象预览、风险解释和确认；工作流使用 Approval Node 而非跳过确认。
- 所有报告记录工具版本、OS/arch、ADB 版本、设备状态、任务 ID、退出码，便于复现。

## 8. 平台差异与依赖安装

| 项 | macOS | Windows | Ubuntu |
|---|---|---|---|
| 程序包 | `.app`/`.dmg`（签名、公证需凭据） | `.msi`/NSIS `.exe`（代码签名可选） | `.deb`/AppImage |
| 架构 | Apple Silicon + Intel | x64 | x64 |
| ADB | SDK platform-tools；brew 可选 | platform-tools `adb.exe`；部分 USB OEM driver | platform-tools；udev/用户权限提示 |
| Tool install | Homebrew/官方包 | winget/官方包 | apt/官方包 |
| 路径 | `/Users/...` POSIX | `C:\\...`、Unicode、反斜杠 | POSIX + symlink |
| 存储凭据 | Keychain | Credential Manager/DPAPI | Secret Service/可靠替代；无可用钥匙环时禁止持久化秘密 |
| PTY | macOS pseudo-terminal | ConPTY | Linux PTY |
| 文件选择/通知 | 原生系统对话框 | 原生系统对话框 | XDG portal/桌面环境 |
| USB/权限 | USB 调试信任弹窗 | USB OEM 驱动可能缺失 | udev 规则和组权限可能不足 |
| 投屏 | scrcpy 发行包 | scrcpy Windows 包 | scrcpy Linux 包/系统包 |

安装要求：官方源优先；默认先检查已安装 PATH 和 SDK；失败提供 URL、工具版本、校验和、下载位置、权限提示；可离线导入已下载工具；下载优先 curl（适用时），显示真实进度；**不得在无明确授权时使用管理员权限、安装驱动或变更系统配置**。不随包附带违反许可证的二进制。

## 9. 安全、隐私与可信任边界

- ADB 对连接手机有高权限：默认不自动执行 destructive/reboot/root 操作；各工具仅接受明确选定的设备。
- APK/解码产物/工作流 JSON 都是不可信输入：压缩炸弹、路径穿越、符号链接逃逸、超大文件、恶意文件名、JSON 递归深度均设置限额；仅在工作区允许位置写入。
- 工作流导入默认 **不自动运行**；校验节点类型、权限、外部路径、网络端点、危险节点。插件/脚本执行扩展不默认开放。
- Keystore 密码只能通过安全存储引用或受控密码输入，不出现在 argv、日志、进程列表、SQLite、错误弹窗或导出报告；工具若不能安全获取密码，则阻止自动签名并提示安全途径。
- 更新下载只信任许可来源和固定证书/签名/哈希校验机制；下载成功后先校验再替换，失败回滚。
- 任何 AI 接口默认无网络发送，用户主动开启时明确数据出站范围、预览和清除敏感值；本版本仅提供可调用适配接口，不将未来智能分析功能冒充现成功能。
- 兼容许可声明：项目 MIT；第三方 ADB、jadx、apktool、scrcpy、FFmpeg、Java 等分别遵循其许可证。

## 10. 端到端测试矩阵（不可替代的验收）

### 10.1 测试级别
1. Rust 单元：地址、远程路径引用、命令 argv、ADB 列表解析、APK ZIP 限额、任务状态机、工作流拓扑/类型、脱敏、安全策略。
2. Rust 集成：假 adb/jadx/apktool/apksigner/scrcpy/ffmpeg 执行器，验证退出码、进度、长输出、timeout、cancel、磁盘不足、故障恢复。
3. 前端组件：每个按钮 enabled/disabled/loading、Dialog 确认、键盘、主题、空/错误态、任务事件、数据表格性能。
4. UI E2E：九页面基本路径、导航、任务面板、工作流画布拖拽连接、节点 Inspector、保存/导出/导入/运行轨迹。
5. 真机：一台 USB Android + 一台无线 Android；在线、未授权、离线、断开、两个设备切换；至少一台不带 Root 的设备。
6. 平台：macOS Intel/ARM64、Windows x64、Ubuntu 24.04 x64 安装/启动/工具检测/ADB/传输/截图/工作流/卸载测试。
7. 发布：包签名/校验、安装卸载不丢用户数据（声明的行为）、离线启动、干净机器首次设置、隐私扫描、恶意 APK/工作流压力测试。

### 10.2 功能测试用例（最少必须具备，逐条记录运行证据）
| ID | Given / When | Then |
|---|---|---|
| DEV-001 | 零设备刷新 | 明确空态、无任意设备命令 |
| DEV-002 | 一台已授权设备刷新 | 自动选中当前设备 |
| DEV-003 | 两台设备刷新且未选择 | 所有设备相关破坏操作禁止运行 |
| DEV-004 | 无线配对码错误 | 提示错误，日志/DB 不出现明文配对码 |
| DEV-005 | USB 传输中断线 | 任务失败或可安全重试，不显示成功 |
| APP-001 | 单 APK 安装 | apk install -r 参数正确并确认 Success |
| APP-002 | 同签名更新 APK | 正确覆盖，数据按 Android 规则保留 |
| APP-003 | 不同签名更新 | 明确 INSTALL_FAILED_UPDATE_INCOMPATIBLE |
| APP-004 | split 包安装 | 全套 split 参数传递且结果验证 |
| APP-005 | 清空应用数据 | 明确二次确认、拒绝后不执行 |
| APK-001 | jadx 正常 exit 0 | 成功 + 真实输出目录 |
| APK-002 | jadx exit 3 + 输出目录存在 | partial 且提供错误数 |
| APK-003 | jadx exit 1 | failed，保留有用 stderr |
| APK-004 | 只选择 jadx 目录执行 apktool build | 阻止并解释缺少合法 decode 工程 |
| APK-005 | apktool decode→build→align→sign→verify→install | 端到端真实设备成功 |
| APK-006 | 输入损坏 APK/Zip Slip | 检测并拒绝，工作区外文件不受影响 |
| FIL-001 | 文件名包含空格、中文、单引号 | Push/Pull 传输无注入 |
| FIL-002 | 覆盖已有文件，用户选择 Skip | 源和目标完整且无覆盖 |
| FIL-003 | 多文件一项失败 | partial 且失败项可单独重试 |
| FIL-004 | 远端缺少文件管理权限 | 清晰报错、无假空目录 |
| MED-001 | 截图按钮 | PNG 非空且文件签名有效 |
| MED-002 | 最新 N 张含非图片文件 | 仅处理符合条件图片并正确排序 |
| MED-003 | 录屏后取消 | 远端临时状态受控，告知部分产物 |
| TERM-001 | 持续 Logcat 10 分钟 | UI 无明显卡顿，缓冲上限有效 |
| TERM-002 | 终端设备断开 | PTY 正确退出并保留日志 |
| WF-001 | 添加两节点并连接类型错误的端口 | 阻止边创建并显示类型原因 |
| WF-002 | 图存在非法循环 | 校验失败，Run 不可点 |
| WF-003 | Dry-run 模板 | 生成命令预览，**调用外部 Runner 次数为 0** |
| WF-004 | 条件 True/False | 只执行目标分支，另一分支 Skipped |
| WF-005 | 两并行分支 Join all | 均完成后再执行后继 |
| WF-006 | 重试 2 次后成功 | attempt 与日志正确，非幂等不无条件重试 |
| WF-007 | 运行中取消 | 子进程树释放、task 标 cancelled |
| WF-008 | 崩溃重启后恢复 | 已完成节点不重跑，需确认的节点待批准 |
| WF-009 | 导入外部 JSON 含恶意节点/路径 | 默认拒绝运行，不越权读写 |
| WF-010 | 预置 Build→Sign→Install 模板 | 真正构建、验证签名并安装成功 |
| WF-011 | 工作流保存、导出、导入 | 图结构、变量、版本完整往返，秘密值不导出 |
| SEC-001 | shell 元字符构成的输入 | 宿主不执行额外命令 |
| SEC-002 | 签名密码输入 | 进程列表、日志和数据库均无明文 |
| SEC-003 | 禁用网络后打开 App | 所有本地核心功能可用，不强制登录 |
| REL-001 | 三平台干净安装 | 启动、设备检测、基本动作、卸载符合预期 |

### 10.3 性能指标（作为目标，实施后实测）
- 冷启动桌面主窗口目标 < 3 秒（普通开发机、已缓存依赖；不包含首次工具安装）。
- UI 交互目标 < 100 ms 响应；长任务绝不在主线程阻塞。
- 10,000 行日志虚拟化可滚动；单任务 stdout/stderr 内存缓冲有限额。
- 100 节点工作流编辑器正常交互；运行引擎千级 NodeRun 记录查询分页。
- 1GB 文件 Push/Pull 通过 adb 输出进度及端到端正确性，依据实际 USB/网络性能无虚构速率承诺。

## 11. 实施顺序（阶段内完成后继续，不分版本砍功能）

**阶段 A：源码审计与冻结**
- clone 旧仓库并锁定 commit；读取所有 SwiftUI 页面/服务/模型/测试；输出 `docs/MIGRATION_AUDIT.md` 逐方法对照表；运行旧项目现有单测并记录当前真实结果（macOS 环境） 。
- 产物：代码映射矩阵、旧行为测试 Fixture、UI 截图标注、风险清单。

**阶段 B：跨平台基础设施**
- 初始化 Tauri 2/React/TS/Rust、窗口布局/主题、IPC contract、SQLite/migrations、ToolRegistry、ProcessRunner、TaskManager、错误/日志/事件和 CI 基础；构建三平台空壳并检查运行。

**阶段 C：完整旧功能迁移**
- Devices + APK 基本操作 + Files Push/Pull + Media screenshot + Settings 工具识别，迁移原有业务逻辑及参数测试，逐条与旧版行为对比。

**阶段 D：增强核心工具**
- Apps、APK decode/分析/对齐/签名/差异/资源浏览、双栏 Files、Media 录屏/scrcpy、Terminal/Logcat、环境管理。

**阶段 E：工作流完整执行引擎与编辑器**
- schema、validator、Rust scheduler、节点注册、持久化/恢复/权限/并发/取消；React Flow canvas/inspector、变量、运行日志、预置模板；至少 WF-001..011 所有测试。

**阶段 F：三平台实机、压力与发布**
- macOS Intel/ARM64、Windows x64、Ubuntu 24.04 x64 完整测试；可复现发布脚本、供应链校验、版本号、发行说明、性能基线、已知限制；签名公证如无凭证须明确标注为阻塞正式可信发布，而非悄悄跳过。

**阶段 G：独立代码审查与缺陷闭环**
- 业务逻辑/并发安全/权限/密钥/跨平台/依赖版权/测试独立审查，创建严重度列表；修复后针对受影响路径复测 + 全量回归；未解决 P0/P1 不准发布。

## 12. 正式验收定义（Definition of Done）

- [ ] 旧版五页面已全部核对，行为一致性用例通过；迁移报告附旧路径和新模块引用。
- [ ] 九大模块全部实际可用，所有 UI 操作具有完整命令/IPC/反馈/日志/失败处理。
- [ ] React Flow 工作流画布真实可编辑，Rust 引擎实际执行节点、支持条件、并行、循环、暂停/取消/失败/恢复、导入导出及全链路日志。
- [ ] macOS ARM64/x64、Windows x64、Ubuntu 24.04 x64 均有实际构建产物和可验证运行报告。
- [ ] 单台与多台 ADB 真机测试通过；设备断开/重连/无授权/错误输入行为可靠。
- [ ] APK 完整 `decode→build→align→sign→verify→install` 在测试 APK 真机成功，jadx partial exit 3 行为正确。
- [ ] 安全和隐私项通过：无宿主 shell 注入、无明文密码、无越权路径访问、无无确认破坏操作。
- [ ] 自动化测试通过，测试日志/构建 SHA/OS 环境/失败截图可审计；没有未经测试却标为通过的功能。
- [ ] `README.md`、用户手册、开发者手册、操作按钮说明、跨平台安装指南、第三方许可证、发布说明完整。
- [ ] 旧 SwiftUI 项目始终原样保留，新项目可独立构建运行；不存在“待实现”但被计入交付完成的功能。

## 13. 开发模型开始执行时的第一条指令

> 阅读本 PLANS.md 全文及旧仓库 `https://github.com/viptyree/AndroidTools` 的 `README.md`、`AGENTS.md`、`TASKS.md`、`docs/AndroidTools-产品需求.md`、全部 `Sources/` 与 `Tests/`。冻结原仓库 commit SHA，先做 `docs/MIGRATION_AUDIT.md` 和可追踪的任务/测试清单。不要直接修改 SwiftUI 原仓库。在新的 Tauri 2 工程中按 A→G 实施，并一次交付九大模块及可视化工作流编辑器。每个按钮都必须有输入校验、Rust IPC、真实命令或业务实现、结构化状态、错误处理、平台适配和测试。每个功能完成必须有对应测试证据；如果无法取得真机或构建环境，则准确标记未验证而非报告成功。不得删除、缩减或延期需求来宣称完成。
