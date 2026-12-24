# UI 规格：Linear × VS Code 桌面结构

## 1. 布局

- 顶栏高 44px：品牌/侧栏折叠、全局设备选择器（型号/状态/序列号，仅在线设备可选）、命令按钮（⌘K）、主题循环（浅色/深色/跟随系统）。
- 左侧导航：展开 208px / 折叠 48px；九项：Dashboard、Devices、Apps、APK、Files、Media、Terminal、Tasks、Settings，带 Lucide 图标与活动态；底部隐私声明。
- 内容区：每页 `PageHeader`（标题/说明/主操作）+ 卡片/表格/分栏；最小窗口 900×620，建议 1200px 以上；窄窗侧栏可折叠，内容区独立滚动。
- 底部任务面板：默认折叠为 32px 栏，展开 240px 可拖拽调高度（140–600px）；Tab：任务列表 / 日志；选中任务显示真实事件、错误、复制/导出/取消/重试；日志保留最近 1000 条。
- 状态栏：ADB 可用性、在线/总设备数、运行中任务数、失败数、缺失工具入口（跳 Settings）、任务面板开关、版本。
- Toast：右下角最多 5 条，成功自动消失，错误保留并支持复制详情；toast 只作提示，任务状态以 TaskRecord/事件为准。

## 2. 主题 Token

- 浅色：背景 `#F8F9FB`、面板 `#FFFFFF`、边框 `#E3E6EB`、文字 `#111827`、弱化 `#647085`、主色 `#2869E6`、错误 `#D92D20`、成功 `#16803C`、警告 `#B56804`。
- 深色：背景 `#0F1117`、面板 `#181B24`、边框 `#2E3442`、文字 `#E4E8F0`、弱化 `#96A0B2`、主色 `#5B8DFF`、错误 `#F05252`、成功 `#34A853`、警告 `#F0AA32`。
- CSS 变量由 `:root` / `.dark` 控制，Tailwind 语义颜色 `app/panel/line/ink/muted/primary/danger/success/warning`。
- 字体：系统 Sans；日志/代码/命令 `ui-monospace`。间距 4/8/12/16/24/32；圆角 6–10px；微阴影。

## 3. 状态设计

- 初始/加载：Spinner + 说明；无设备：引导连接 + 设备列表空态；无工具：Warning 提示 + Settings 入口；未授权/离线：状态徽章（不能当在线操作）；部分成功：`partial` 徽章与逐项结果；错误：`ErrorBlock` 可滚动复制完整错误 + 重试；断连：事件 `device.changed` 更新设备列表并保留历史任务/日志，清除不可用的活动选择。
- 每个业务按钮具备 `disabled/loading` 态与原因（如未选择设备、缺少输入、校验失败）。

## 4. 通用按钮契约落地

| 控件 | 实现 |
|---|---|
| 设备选择器 | 顶部下拉列出全部设备，仅 `state=device` 可选；后端 `adb_select_device` 持久化 `ui.selectedDevice`；单设备自动选；多设备未选时所有设备命令后端报错 |
| 刷新 | 每页刷新按钮防抖由 loading 禁用；失败显示 ErrorBlock；设备/工具事件自动刷新 store |
| 浏览/选择文件 | `@tauri-apps/plugin-dialog` 的 open/save；文件路径由后端校验存在/执行权限；取消不报错 |
| 运行任务 | 按钮 loading + 后端 TaskManager 记录；失败返回结构化 `AppError` 并保留 details |
| 取消 | 任务面板取消调用 `tasks_cancel`；工作流/录屏注册 `RunControl` → `CancelFlag` → 终止子进程组；其他一次性任务返回 `TASK_NOT_CANCELLABLE` |
| 清除日志 | 任务面板“清空界面日志”只清前端可见日志，不删 SQLite 审计任务事件；`tasks_clear` 清理已结束任务需点击且不删运行中任务 |
| 复制 | 错误详情、输出、日志、命令预览、路径均可复制（navigator.clipboard + 回退） |
| 导出 | 工作流 JSON、设置 JSON、诊断 JSON、任务日志、Logcat 通过系统保存对话框 + `files_export_text`（≤16 MiB）；冲突覆盖由系统保存对话框确认 |

## 5. 可访问性/键盘

- 语义按钮/表格/表单 label/`aria-label`；弹窗 Esc 关闭；命令面板支持 ↑↓/Enter/Esc；快捷键 ⌘/Ctrl+K、⌘/Ctrl+1..9、⌘/Ctrl+J；React Flow 删除键 Backspace/Delete；端口 Handle 带 title（标签+类型）。
- 表格长列表（应用/远端文件/任务/Logcat）使用 `overflow-auto` 滚动容器；Logcat 与界面日志设上限避免内存膨胀；Monaco 虚拟化显示大文本（512KB 上限）。
- 已知：尚未引入完整表格虚拟滚动库（10k 行应用列表为滚动容器渲染）；文档在测试矩阵中标注性能测试未实测。
