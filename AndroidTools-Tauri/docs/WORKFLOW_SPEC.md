# 工作流规格（编辑器 + Rust 执行引擎）

## 1. 数据模型（SQLite）

- `workflows(id, name, schema_version, revision, graph_json, created_at, updated_at)`
- `workflow_versions(workflow_id, revision, graph_json, created_at)`：每次保存写新 revision 快照。
- `workflow_runs(id, workflow_id, version, state, selected_device, inputs_redacted, started_at, ended_at, error, graph_json)`
- `workflow_node_runs(run_id, node_id, attempt, state, input_json, output_json, error_json, started_at, ended_at)`
- `artifacts` 表保留产物索引；`tasks` 表以 `runId` 为 id 记录工作流任务，供统一任务面板/取消使用。

`graph_json = { nodes: ReactFlowNode[], edges: ReactFlowEdge[] }`。节点 `type` 即节点类型 ID（与后端节点注册表一致），参数直接位于 `data` 字段（如 `data.outputDir`）。保存/导出前，catalog 中标记 `secret=true` 且值为字面量（不含 `${`）的字段被剥离。

## 2. 节点注册表（32 类，全部真实可执行）

| 类别 | 节点类型 |
|---|---|
| 基础 | `start`, `end` |
| 设备 | `select_device`, `device_info`, `connect_pair`, `shell_command`（预定义白名单） |
| APK | `apk_import`, `apk_analyze`, `jadx_decompile`, `apktool_decode`, `apktool_build`, `zipalign`, `sign`, `verify`, `apk_diff`, `install`, `uninstall`, `clear_data`, `extract_apk` |
| 文件 | `push`, `pull`, `list_files` |
| 媒体 | `screenshot`, `screenrecord` |
| 数据 | `parse_json`, `export_report` |
| 逻辑 | `condition`, `switch`, `loop`, `parallel`, `join`, `delay`, `approval` |

每个节点定义包含：输入/输出端口（`any/device/apk/json/artifact`）、字段 Schema（string/number/boolean/select/path/json/password）、风险级别（low/medium/high）、`side_effect`、`idempotent`。`uninstall`/`clear_data` 必须 `confirmed=true`（校验期 + 运行期双重检查）。

## 3. 校验规则（`workflow_validate`）

1. 节点/边 ID 唯一；未知节点类型拒绝；必须恰好一个 `start`、至少一个 `end`。
2. 端口存在性：条件输出必须用 `true/false`；`switch` 用 `case1/default`；`loop` 用 `item/done` 输出、`in/next` 输入；Loop 入边必须显式指定 `in` 或 `next`。
3. 端口类型兼容：相等或一方为 `any`（`apk↔artifact` 兼容）。
4. 环检测：任何环必须闭合到 `loop` 节点的 `next` 端口；其他环报“非法循环”。自环拒绝。
5. 必填字段、数值范围（delay 0..60000、loop maxIterations 1..100、approval timeout 1..3600）。
6. 变量表达式仅允许 `${inputs.*}`、`${nodes.<id>.outputs.*}`、`${loop.index}`、`${loop.item}`（支持 `loop.item.<field>`）；引用不存在节点报错。
7. 可达性：至少一个 End 可从 Start 到达；不可达节点给 warning。
8. 破坏性节点确认；sign 需密码（可为 `${inputs.xxx}`）。

前端 `onConnect` 使用同一套端口类型/环规则提前阻止非法边并显示原因；后端运行前再次全量校验，非法图不执行。

## 4. 执行语义（`src-tauri/src/workflow/engine.rs`）

- 状态：节点 `running → success | partial | failed | retrying | cancelled | waiting_approval`；跳过节点 `skipped`。Run：`running | paused | cancelling | success | partial | failed | cancelled | interrupted`。
- 事件：每次状态变化 emit `workflow.node.changed`（含 attempt/output/error），持久化 `workflow_node_runs`。
- 调度：DAG 就绪节点在 `max_concurrency=4` 内并发执行；`exit` 前等待运行中任务；`join` 等待所有活跃前驱（`policy: all`），`any` 策略在首个成功前驱完成时提前就绪。
- 分支：节点输出含 `branch` 时，仅 `sourceHandle == branch` 的边激活；未激活分支的目标节点标记 `skipped` 并传播；条件/switch 只执行命中分支。
- 循环：`loop` 节点根据 `items`（数组/`${inputs.x}` JSON 数组）或 `count` 迭代，体节点 = 从 `item` 边可达且不经过 loop 的节点；每次迭代递归执行子作用域并注入 `loop.index`/`loop.item`；`next` 回边结束本轮；完成后输出 `branch:"done"` 并走 `done` 边。嵌套深度上限 6。
- 重试：`retryMax`（0..5）+ `retryBackoffMs`（默认 400ms，线性递增，上限 5s）；仅 `idempotent` 节点或错误 `retryable` 或显式 `retryUnsafe=true` 才重试；`cancelled` 不重试。
- 失败策略：默认节点失败 → 活跃下游 skipped、Run failed；`onError:"continue"` 时记录失败但继续其他分支且不使 Run 失败（最终可能为 partial/success）。
- 部分成功：jadx exit 3 等节点返回 `__partial` → 节点状态 `partial`，下游继续，Run 终态 `partial`。
- 人工审批：`approval` 节点进入 `waiting_approval`，注册一次性 oneshot；`workflow_approve` 批准/拒绝；超时（`timeoutSec`）返回 `APPROVAL_TIMEOUT`；取消中断等待。
- 暂停/恢复：`paused` 标志在节点边界与循环迭代间检查；`cancel` 通过每个节点的共享 `CancelFlag` 传递到 ProcessRunner（kill 进程组），Delay/Approval 轮询检查。
- 恢复：应用启动时将残留 `running/queued/paused/cancelling` 的 Run 标记 `interrupted`。`workflow_recover` 收集上一运行的 `success/partial` 节点输出作为 `resume_outputs`，新运行直接跳过这些节点（不重跑）；存在未完成的非幂等节点（install/uninstall/clear_data/connect_pair 等）时必须 `confirmNonIdempotent=true`，否则返回 `RECOVERY_CONFIRMATION_REQUIRED` 并列出节点。
- 凭据：sign 密码字段只在运行内存中存在；`inputs` 中键名含 password/secret/token/code/pairing 的值在写入 `workflow_runs.inputs_redacted` 前替换为 `***`；节点日志/错误由服务层脱敏。

## 5. Dry-run

`workflow_dry_run` 只调用 `validate_graph` 与 `dry_run_preview`：为每个节点生成预计命令/说明、风险、副作用标记与重试/失败策略说明，返回 `runnerCalls: 0`。不触碰文件系统、不调用任何 Runner、不触碰设备。无法静态验证的真机数据以“真实运行时校验”提示。

## 6. 预置模板

1. `template-extract-analyze`：提取 APK → 分析 → jadx + apktool 解码（并行）。
2. `template-build-sign-install`：apktool 构建 → zipalign → 签名 → 验签 → 安装（密码来自 `${inputs.keystorePassword}`）。
3. `template-media-archive`：截图 + 录屏归档。
4. `template-batch-install`：Loop 遍历 `inputs.devices:[{serial,apk}]`，逐设备安装并汇合。

模板由 `workflow_templates_validate` 与 Rust 单测 `templates_validate` 验证。

## 7. 编辑器交互

左栏：已保存工作流、4 个模板、可搜索节点库（点击/拖拽新增）；中间：React Flow（缩放/框选/多选/MiniMap/Controls/12px 吸附/删除键/撤销重做）；右侧 Inspector：类型说明、风险、输入输出端口、字段编辑（select/boolean/json/password 等）、retryMax/backoff/onError；底部抽屉：运行日志（含审批按钮）、校验结果、试运行步骤与 `runnerCalls`、节点输出变量观察。工具栏：名称/新建/保存/另存为/导入 JSON/导出 JSON/撤销/重做/校验/试运行/运行/暂停/恢复/取消/查看历史。草稿自动保存到 localStorage（不含已执行秘密输入）。
