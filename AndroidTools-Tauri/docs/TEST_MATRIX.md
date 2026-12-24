# 测试矩阵与证据（2026-12-24，macOS 26.7.3 x86_64）

| 检查 | 命令 | 结果 | 证据 |
|---|---|---|---|
| 旧版基线 | `swift test --build-path /tmp/androidtools-swift-buildcheck`（旧仓库） | **PASS 15/15** | 2026-12-24 00:29 输出 15 tests, 0 failures |
| TypeScript 类型检查 | `npx tsc --noEmit` | **PASS** | exit 0 |
| 前端构建 | `npm run build` | **PASS** | Vite 5.4.21，dist 产物生成（含本地 Monaco/xterm 资源） |
| 前端组件/工具测试 | `npm test`（Vitest 2.1.9） | **PASS 12/12** | 3 files: `format.test.ts` 6、`ui.test.tsx` 4、`TaskPanel.test.tsx` 2（修复 Zustand getSnapshot 无限循环） |
| Rust 库单测/引擎测试 | `cargo test --lib` | **PASS 57/57** | 57 passed, 0 failed（2026-12-24，`src-tauri` 目录） |
| Rust 编译 | `cargo check` | **PASS** | exit 0 |
| Tauri Release 构建 | `npm run tauri build`（修复后重建） | **PASS**（exit 0） | `bundle/macos/AndroidTools.app` 10.50 MiB；详情见 `docs/RELEASE.md` |
| macOS 安装与启动冒烟 | 覆盖安装修复版后，`codesign --verify --deep --strict`、SQLite 设置回写、进程存活 | **PASS**（ad-hoc） | 修复首版 TaskPanel 渲染循环后重装；`ui.activeTab` 从 `"invalid"` 被前端改回 `"dashboard"`；新进程存活；Chrome 浏览器冒烟覆盖九页 + 任务流模板；无本机 GUI 截图 |
| Windows x64 实机 | — | **NOT_RUN_IN_THIS_ENVIRONMENT** | 仅提供 CI 工作流，本机无 Windows |
| Ubuntu 24.04 x64 实机 | — | **NOT_RUN_IN_THIS_ENVIRONMENT** | 仅提供 CI 工作流，本机无 Ubuntu |
| 真机 USB/无线设备矩阵 | — | **NEEDS_DEVICE_VERIFICATION** | 本机执行环境未接入 Android 真机；所有真机用例均未声称通过 |
| Playwright 浏览器 E2E | — | **NOT_IMPLEMENTED** | 当前只有 Vitest 组件/逻辑测试；Tauri IPC 需要桌面运行时，未提供 E2E 驱动测试 |
| Developer ID 签名/公证 | — | **BLOCKED**（无凭据） | 见 `docs/RELEASE.md`，当前为 ad-hoc 签名 |

## 功能用例覆盖（诚实状态）

说明：`UNIT` = 有自动测试通过；`IMPL` = 实现存在但本条缺少专门测试/仅代码路径；`NEEDS_DEVICE_VERIFICATION` = 需真机；`NOT_RUN` = 当前环境无法执行。

| ID | 用例 | 状态 | 证据/备注 |
|---|---|---|---|
| DEV-001 | 零设备刷新 → 空态、无任意设备命令 | UNIT | `domain::tests::empty_devices_return_no_device`；UI 空态与禁用设备操作 |
| DEV-002 | 单设备自动选中 | UNIT | `domain::tests::resolves_single_device_automatically`、`ignores_offline_when_selecting` |
| DEV-003 | 多设备未选择 → 破坏操作禁止 | UNIT | `domain::tests::refuses_multiple_unselected_devices`（后端拒绝） |
| DEV-004 | 配对码错误 → 错误提示且不落日志/DB | UNIT | `services::adb::tests::pair_failure_redacts_one_time_code_in_error`；前端清空输入框 |
| DEV-005 | USB 传输中断线 | NEEDS_DEVICE_VERIFICATION | 逐文件结果与失败重试已实现；真机中断测试未做 |
| DEV-006 | 重启/停止 server/断开确认 | IMPL | 后端 `confirmed=false` 拒绝（`reboot`、`files_delete` 有单测）；UI 强制勾选对话框 |
| APP-001 | 单 APK 安装命令参数正确且校验 Success | IMPL | `services/adb.rs::install` 校验 `Success`；未对 FakeRunner 单测 `install` |
| APP-002/003 | 同/异签名更新 | NEEDS_DEVICE_VERIFICATION | 依赖真实设备安装器 |
| APP-004 | Split 安装 | IMPL | `install-multiple -r` 参数与 Success 校验 |
| APP-005 | 清除数据二次确认，拒绝不执行 | IMPL | 后端 `confirmed=false` 直接 `INVALID_INPUT`；UI 需勾选确认 |
| APK-001 | jadx 正常 exit 0 | IMPL | 与 exit 3 分支共用测试夹具；exit 0 路径未单测 |
| APK-002 | jadx exit 3 → partial + 错误数 | UNIT | `services::apk::tests::jadx_exit_3_is_partial_success` |
| APK-003 | jadx exit 1 → failed + stderr | IMPL | `clean_jadx_output` 测试覆盖日志清洗；非 0 错误映射为 `COMMAND_FAILED` |
| APK-004 | 只选 jadx 目录 build → 阻止 | UNIT | `apktool_build_rejects_jadx_directory` |
| APK-005 | decode→build→align→sign→verify→install 真机 | NEEDS_DEVICE_VERIFICATION | 全链路命令与模板存在；真机未验证 |
| APK-006 | 损坏 APK / Zip Slip 拒绝 | UNIT | `rejects_corrupt_and_zipslip_archives`、`archive_entry_validation_blocks_zip_slip`；APK diff 单测 `diff_reports_added_removed_changed` |
| FIL-001 | 空格/中文/单引号 Push/Pull 无注入 | UNIT | `push_passes_unicode_and_space_paths_verbatim_as_argv`、`list_remote_quotes_special_characters_as_single_shell_argument` |
| FIL-002 | 覆盖冲突选择 Skip → 不覆盖 | UNIT | `pull_skip_policy_does_not_overwrite_or_call_adb` |
| FIL-003 | 多文件一项失败 → partial 可重试 | IMPL | 逐项 `FileOpResult` + 前端“仅重试失败项”；工作流 Push/Pull 部分成功置 `partial` |
| FIL-004 | 远端缺少权限 → 清晰报错无假空目录 | IMPL | `list_remote` 包装 `REMOTE_LIST_FAILED` + 原始详情；真机 OEM 权限差异未验证 |
| MED-001 | 截图 PNG 非空且签名有效 | UNIT | `validates_png_signature`、`screenshot_captures_screencap_and_writes_valid_png`、`screenshot_rejects_non_png_stream`（FakeRunner）；真机截图 `NEEDS_DEVICE_VERIFICATION` |
| MED-002 | 最新 N 张过滤非图片并排序 | IMPL | 扩展名过滤 + `ls -1t` 顺序；同时间排序依赖设备 |
| MED-003 | 录屏取消 | IMPL | `media_record` 注册 RunControl；`CancelFlag` 杀进程并 `rm -f` 远端临时文件；真机未验证 |
| TERM-001 | Logcat 10 分钟不卡顿 | IMPL | 5000 行环形缓冲；无长时真机性能实测 |
| TERM-002 | 终端断连 PTY 退出并保留日志 | IMPL | PTY reader EOF → `{eof:true}`，xterm 写入结束标记；真机未验证 |
| WF-001 | 端口类型错误阻止连线 | UNIT/IMPL | 后端 `rejects_type_mismatch`；前端 `portCompatible` 单测 + `onConnect` 阻止并提示 |
| WF-002 | 非法循环校验失败、Run 禁止 | UNIT/IMPL | `rejects_illegal_cycle_and_allows_loop_cycle`；前端 onConnect 拒绝非 Loop next 环，校验失败禁用运行 |
| WF-003 | Dry-run 预览且 Runner 调用 0 次 | UNIT | `dry_run_preview_is_pure_and_lists_side_effects`；命令返回 `runnerCalls:0` 且不调用 Runner |
| WF-004 | 条件 True/False 只执行目标分支 | UNIT | `condition_only_runs_matching_branch`（未激活分支 skipped） |
| WF-005 | 并行 Join all | UNIT | `parallel_branches_join_all` |
| WF-006 | 重试 2 次后成功，attempt 正确 | UNIT | `retry_succeeds_after_two_failures_and_records_attempts`（attempt 1,2,3；非幂等需 retryable 或 retryUnsafe） |
| WF-007 | 运行中取消释放子进程树 | UNIT（延迟节点）/IMPL（进程） | `cancelled_delay_ends_run_as_cancelled`、`honors_cancel_flag`；真机子进程树未验证 |
| WF-008 | 崩溃重启恢复已完成节点不重跑 | UNIT | `resume_skips_already_completed_nodes`；`mark_interrupted_runs` 标记残留；非幂等确认逻辑 IMPL |
| WF-009 | 导入恶意 JSON 默认拒绝运行 | UNIT/IMPL | `workflow_import` 仅校验+载入不运行；`unknown_node_type_rejected`、`bad_variable_reference_rejected`、schemaVersion 检查 |
| WF-010 | Build→Sign→Install 模板 | IMPL | 模板通过校验（`templates_validate`）；真机全链路 `NEEDS_DEVICE_VERIFICATION` |
| WF-011 | 工作流保存/导出/导入往返，秘密不导出 | UNIT（清洗/版本）/IMPL | `sanitize_nodes` 剥离字面 secret；DB 版本测试 `workflow_saves_versions_and_lists`；未做端到端 UI round-trip 测试 |
| WF-012 | 人工审批等待/批准/拒绝/超时 | UNIT（批准/拒绝） | `manual_approval_waits_then_continues_or_fails`；超时分支 IMPL |
| WF-013 | 循环遍历 items | UNIT | `loop_runs_item_body_for_each_entry` |
| SEC-001 | shell 元字符输入不执行额外命令 | UNIT | `shell_quote_handles_single_quotes`、`list_remote_quotes_special_characters_as_single_shell_argument`；所有命令 argv 数组 |
| SEC-002 | 签名密码不出现在进程列表/日志/数据库 | IMPL | `sign` 使用 `env:`、错误 redact、导出/保存剥离字面 secret；无运行时进程列表抓取测试 |
| SEC-003 | 断开网络可用 | IMPL | 无外部网络请求；Monaco 本地打包；未做断网实机测试 |
| REL-001 | 三平台干净安装 | NOT_RUN（Win/Linux） | macOS 安装冒烟见 `docs/RELEASE.md`；Win/Linux 仅 CI 配置 |

## 未验证项清单（不声称为通过）

- 所有真机行为：USB/无线配对连接、安装/卸载/清数据、截图/录屏/PTY/Logcat、ADB 子进程取消、root、权限差异。
- Windows x64 与 Ubuntu 24.04 构建/运行/系统包安装/PTY（ConPTY、udev 等）。
- 100 节点编辑器性能、10k 行日志滚动、1GB Push/Pull 性能目标未实测。
- Playwright E2E 未实现。
- Developer ID 签名/公证、DMG 分发未完成（无凭据）。
