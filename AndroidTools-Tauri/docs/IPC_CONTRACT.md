# IPC Contract v1（Tauri 2 `invoke` 命令白名单）

所有命令由 `src-tauri/src/lib.rs::generate_handler!` 显式登记，前端只能调用下列命令。命令参数名为 camelCase（Rust snake_case 自动映射），返回 `Result<T, AppError>`。所有设备操作在后端再次解析并校验 `serial`，不信任前端传入的设备状态/路径/包名。

## 1. 错误 DTO

```ts
interface AppError {
  code: string            // INVALID_INPUT | TOOL_MISSING | NO_DEVICE | MULTIPLE_DEVICES | COMMAND_FAILED | CANCELLED | TIMEOUT | APPROVAL_DENIED | APPROVAL_TIMEOUT | ... 
  message: string
  details?: string        // 真实命令输出/校验明细（已脱敏）
  retryable: boolean
  actionHint?: string
  taskId?: string
}
```

## 2. 命令分组

### system
| 命令 | 参数 | 返回 | 说明 |
|---|---|---|---|
| `system_get_status` | — | `{version,os,arch,tools[],devices[],selectedDevice,recentProjects[],tasks[],adbServerReachable,generatedAt}` | Dashboard 启动扫描（真实探测 + SQLite） |
| `system_detect_tools` | — | `ToolStatus[]` | 探测 10 个工具并可执行版本 |
| `system_install_tool` | `{toolId}` | `string` | macOS brew / Windows winget；Linux 返回手动命令；写入 `tool_installs` |
| `system_set_tool_path` | `{toolId, path: string\|null}` | `ToolStatus` | `null` 恢复自动探测；校验存在 + 可执行位 |

### adb
| 命令 | 参数 | 返回 | 说明 |
|---|---|---|---|
| `adb_list_devices` | — | `Device[]` | `adb devices -l`，更新 `devices` 历史并 emit `device.changed` |
| `adb_select_device` | `{serial?: string\|null}` | `string\|null` | 写入 `ui.selectedDevice`（`null` 清除） |
| `adb_pair` | `{address, code}` | `string` | 配对码不写日志/数据库；错误详情脱敏 |
| `adb_connect` | `{address}` | `string` | `adb connect host:port` |
| `adb_disconnect` | `{address?: string}` | `string` | 必须提供地址，禁止断开全部 |
| `adb_server_action` | `{action: "start"\|"stop"}` | `string` | 记录任务 |
| `adb_device_info` | `{serial?}` | `DeviceInfo` | getprop/battery/meminfo/df |
| `adb_reboot` | `{serial?, mode, confirmed: boolean}` | `string` | `confirmed=false` 直接拒绝；mode ∈ system/recovery/bootloader |
| `adb_root_status` | `{serial?, trySu: boolean}` | `{shellRoot,suAvailable,summary}` | `trySu` 必须由用户确认弹窗触发 |
| `adb_metrics` | `{serial?}` | `{timestamp,batteryLevel,memTotalKb,memAvailableKb,loadAverage[]}` | 采样接口 |

### apps
| 命令 | 参数 | 返回 |
|---|---|---|
| `apps_list` | `{serial?, includeSystem: boolean}` | `PackageInfo[]` |
| `apps_install` | `{serial?, apk}` | `string`（必须出现 `Success`） |
| `apps_install_multiple` | `{serial?, apks[]}` | `string` |
| `apps_uninstall` | `{serial?, package, confirmed}` | `string`（需确认） |
| `apps_extract` | `{serial?, package, outputDir}` | `FileOpResult[]`（base+split + `*.manifest.json`） |
| `apps_launch` | `{serial?, package}` | `string`（monkey Launcher） |
| `apps_force_stop` | `{serial?, package}` | `string` |
| `apps_clear_data` | `{serial?, package, confirmed}` | `string`（需确认） |
| `apps_package_info` | `{serial?, package}` | `{versionName,versionCode,minSdk,targetSdk,requestedPermissions[],grantedPermissions[],...}` |
| `apps_set_enabled` | `{serial?, package, enabled, confirmed}` | `string`（停用需确认） |

### apk
| 命令 | 参数 | 返回 |
|---|---|---|
| `apk_import` / `apk_analyze` | `{path}` | `ApkInspect`（ZIP 限额校验 + 可选 aapt2/apksigner） |
| `apk_jadx` | `{apk, outputDir}` | `JadxOutcome {status:"success"\|"partial",outputDir,message,errorCount?,log}` |
| `apk_decode` | `{apk, outputDir}` | `string` |
| `apk_build` | `{projectDir, outputApk}` | `string`（校验 `AndroidManifest.xml`） |
| `apk_align` | `{inputApk, outputApk}` | `string`（`-f -p 4`，禁止覆盖输入） |
| `apk_sign` | `{inputApk, keystore, alias, keystorePassword, keyPassword?, outputApk}` | `SignOutcome {outputPath,verifyOutput,verified}`；密码经 `env:` 传子进程，失败删除产物 |
| `apk_verify` | `{apk}` | `string` |
| `apk_diff` | `{left, right}` | `ApkDiffResult {added[],removed[],changed[],unchangedCount,...}` |
| `apk_search` | `{workspace, query, regex?}` | `SearchMatch[]`（≤200 条） |
| `apk_preview` | `{path}` | `PreviewResult {kind:"text"\|"image"\|"binary"\|"too_large",size,truncated,content,mime?}` |
| `apk_list_dir` | `{path, depth?}` | `FileItem[]` |
| `apk_recent` | `{limit?}` | `{items[]}` |

### files
| 命令 | 参数 | 返回 |
|---|---|---|
| `files_list_local` | `{path}` | `FileItem[]` |
| `files_list_remote` | `{serial?, path}` | `FileItem[]` |
| `files_push` | `{serial?, localPaths[], remoteDir, conflict?: skip\|rename\|overwrite}` | `FileOpResult[]` |
| `files_pull` | `{serial?, remotePaths[], localDir, conflict?}` | `FileOpResult[]` |
| `files_mkdir` | `{serial?, side, parent, name}` | `string` |
| `files_rename` | `{serial?, side, path, newName}` | `string` |
| `files_delete` | `{serial?, side, paths[], confirmed}` | `FileOpResult[]`（受保护路径拒绝；本地优先回收站） |
| `files_preview` | `{path}` | `PreviewResult` |
| `files_add_favorite` / `files_list_favorites` / `files_remove_favorite` | `{serial?,path,side,label}` / — / `{id}` | SQLite 收藏 |
| `files_recent` | `{limit?}` | `recent_projects` |
| `files_export_text` | `{path, content}` | `string`（≤16 MiB，用于导出日志/设置/报告/工作流） |

### media
| 命令 | 参数 | 返回 |
|---|---|---|
| `media_screenshot` | `{serial?, destDir}` | `FileOpResult`（PNG 签名校验） |
| `media_latest_screenshots` | `{serial?, remoteDir, count(1..50), destDir}` | `FileOpResult[]` |
| `media_record` | `{serial?, destDir, durationSec(1..180), bitrate?}` | `FileOpResult`；创建可取消任务（`tasks_cancel(taskId)` 终止子进程并清理远端临时文件） |
| `media_scrcpy_start` / `media_scrcpy_stop` | `{serial?, args?}` / — | `string`（参数白名单） |
| `media_ocr` | `{imagePath}` | `string`（tesseract `chi_sim+eng`，本地） |
| `media_save_png` | `{dataUrl, outputPath}` | `string`（校验 PNG 签名） |
| `media_history` | `{limit?}` | `media_history` 行 |

### terminal
| 命令 | 参数 | 返回 |
|---|---|---|
| `terminal_open` | `{serial?, rows?, cols?}` | `sessionId`；PTY 运行 `adb -s <serial> shell`，输出事件 `terminal_output` |
| `terminal_send_input` | `{sessionId, data}` | `void` |
| `terminal_resize` | `{sessionId, rows, cols}` | `void` |
| `terminal_close` | `{sessionId}` | `void` |
| `terminal_logcat_start` / `terminal_logcat_stop` | `{serial?}` / `{sessionId}` | `sessionId` / `void`；输出事件 `logcat_output` |
| `terminal_run_preset` | `{serial?, presetId, arg?}` | `{presetId, command, output}`；白名单 `device_props/third_party_packages/battery_status/screen_size` |

### tasks
| 命令 | 参数 | 返回 |
|---|---|---|
| `tasks_list` | `{limit?, state?}` | `TaskRecord[]` |
| `tasks_get` | `{taskId}` | `{task, events[]}` |
| `tasks_cancel` | `{taskId}` | `string`；仅对注册了 `RunControl` 的运行中任务生效（工作流、录屏） |
| `tasks_retry` | `{taskId}` | `string`；工作流任务按已保存图创建新运行，其他任务明确报错不可自动重放 |
| `tasks_export_log` | `{taskId, outputPath?}` | 文件路径 |
| `tasks_clear` | `{state?}` | 清理条数说明；运行中任务不删除 |

### workflow
| 命令 | 参数 | 返回 |
|---|---|---|
| `workflow_catalog` | — | `{nodeTypes[], templates[], schemaVersion:1}` |
| `workflow_list` / `workflow_get` / `workflow_delete` | — / `{id}` / `{id}` | `Workflow[]` / `Workflow` / `void` |
| `workflow_save` | `{id?, name, nodes[], edges[], schemaVersion?}` | `Workflow`；秘密字段字面值被剥离后再入库；每个版本写 `workflow_versions` |
| `workflow_validate` | `{nodes[], edges[]}` | `ValidationReport {valid,errors[],warnings[]}` |
| `workflow_dry_run` | `{nodes[], edges[], selectedDevice?}` | `{valid,report,steps[],runnerCalls:0}`，不调用任何外部 Runner |
| `workflow_run` | `{workflowId?, name?, nodes[], edges[], inputs, selectedDevice?}` | `runId`；先校验，失败拒绝；异步执行并 emit 事件；inputs 中敏感键落库前替换为 `***` |
| `workflow_pause` / `workflow_resume` / `workflow_cancel` | `{runId}` | `string` |
| `workflow_approve` | `{runId, nodeId, approved}` | `string` |
| `workflow_history` | `{workflowId?, limit?}` | `WorkflowRun[]` |
| `workflow_run_detail` | `{runId}` | `{run, nodeRuns[], graph}` |
| `workflow_import` | `{jsonText? \| document?}` | `{name,schemaVersion,nodes,edges,report,autoRun:false}`；拒绝不支持的 schemaVersion，不自动运行 |
| `workflow_export` | `{workflowId}` | JSON 字符串（剥离秘密字段） |
| `workflow_recover` | `{runId, confirmNonIdempotent?}` | 新 `runId`；已完成节点输出作为 `resume_outputs` 跳过；存在未完成非幂等节点且未确认 → `RECOVERY_CONFIRMATION_REQUIRED` |
| `workflow_templates_validate` | — | 4 个模板校验结果 |

### settings
| 命令 | 参数 | 返回 |
|---|---|---|
| `settings_get` | — | SQLite 设置键值 |
| `settings_update` | `{patch}` | 校验允许前缀 `ui./export./workflow./files./media./terminal./adb.`，拒绝含 password/secret/token/pairingcode/privatekey/credential 的键 |
| `settings_export` | — | JSON（过滤敏感键） |
| `settings_diagnostics` | — | 环境/工具/设备诊断 JSON（脱敏） |
| `settings_import_legacy` | `{dryRun}` | 读取 macOS `com.androidtools.mac` 旧键，校验后导入，备份 `legacy.migration.backup` |
| `settings_ai_invoke` | `{endpoint, model, prompt}` | 显式调用 OpenAI 兼容 `/v1/chat/completions`（curl，提示词经 stdin），默认 UI 禁用 |

## 3. 事件（`emit_with_seq` 携带 `seq/timestamp/scopeId/data`）

| 事件 | scopeId | data |
|---|---|---|
| `device.changed` | `"devices"` | `{devices: Device[]}` |
| `tool.changed` | `"tools"` 或工具 id | `{tools}` / `ToolStatus` |
| `task.changed` | taskId | `TaskRecord` |
| `task.output` | taskId | `{taskId,seq,level,message}` |
| `workflow.run.changed` | runId | `{runId,workflowId,state,error?,outputs?,startedAt?,endedAt?}` |
| `workflow.node.changed` | runId | `{runId,nodeId,status,attempt,output,error}` |
| `settings.changed` | `"settings"` | `{updated[]}` |
| `terminal_output` | payload `{sessionId,data,eof}` | PTY 流（事件订阅失效时前端重开会话获取快照） |
| `logcat_output` | payload `{sessionId,stream,data,eof}` | logcat 流 |

事件订阅失效策略：前端 `AppShell` 在挂载时注册监听；`TerminalPage` 每次打开新会话生成新 `sessionId` 并重新订阅，旧 session 的事件被过滤；任务面板在打开/切换时调用 `tasks_get` 重取历史事件作为快照。
