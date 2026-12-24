# AndroidTools 产品需求（Tauri 2 跨平台版）

## 1. 产品定位

本地优先的 Android 设备与 APK 工作台：在一台桌面应用里完成设备连接/无线调试、应用管理、APK 逆向与重建签名、双栏文件传输、截图录屏投屏、终端/Logcat、可视化工作流编排与工具环境管理。无账户、无遥测、默认不联网。

## 2. 平台与发行

- macOS 13+（Apple Silicon / Intel）、Windows 10/11 x64、Ubuntu 24.04 LTS x64（当前环境仅实测 macOS x64）。
- Tauri 2 + Rust 后端 + React 18 + TypeScript + Vite + Tailwind CSS + Zustand；工作流画布 `@xyflow/react`；终端 `@xterm/xterm`；代码浏览 Monaco（本地打包，不走 CDN）。
- 数据本地 SQLite（`rusqlite` bundled），设置/任务/事件/工作流/运行/产物/收藏/媒体历史/工具安装记录按规范建表。

## 3. 九大模块需求

1. **Dashboard**：真实设备/工具/任务/最近工程扫描，空态引导，快捷入口，不造假数据。
2. **Devices**：发现、自动/显式选择、无线配对（配对端口≠连接端口、配对码一次性）、连接/断开、ADB server 启停（确认）、设备信息、Root 检测（su 需二次允许）、重启（模式+强制确认）、指标采样曲线。
3. **Apps**：第三方/系统包列表与搜索、单 APK/Split 安装、卸载（确认）、提取 base+split + manifest、启动/强停、清除数据（二次确认）、权限/信息、启用/停用（停用确认）。
4. **APK**：导入与 ZIP 安全分析、aapt2/apksigner 可用时解析包名/版本/SDK/权限/证书摘要、jadx 反编译（exit 3=部分成功+错误数）、apktool 解码/构建（校验 Manifest）、zipalign、apksigner 签名（密码不落 argv/日志/数据库，失败删产物）、验签、APK 差异对比、工作区只读树 + Monaco/图片预览 + 受限全文搜索、可选签名后安装。
5. **Files**：双栏本地/远端浏览、Push/Pull 多选逐项结果与失败重试、Skip/Rename/Overwrite 冲突策略、新建/重命名/删除（确认、本地优先回收站、受保护路径拒绝）、预览、收藏与最近记录。
6. **Media**：实时截图（PNG 校验）、按时间拉取最新 N 张并过滤图片、录屏（可取消、清理远端临时文件）、scrcpy 投屏启停（参数白名单）、本地 Tesseract OCR、图片矩形标注导出 PNG、历史记录。
7. **Terminal**：xterm PTY ADB Shell（自适应尺寸、EOF 处理）、Logcat 实时流（5000 行环形缓冲、过滤/级别/暂停/搜索/复制/导出）、预定义一次性命令（获取属性/第三方包/电池/分辨率）。
8. **Tasks**：React Flow 可视化编辑器（节点库搜索/拖拽新增、类型校验连接、环阻止、Inspector 字段与重试/失败策略、撤销重做、删除/复制、MiniMap/吸附、草稿、保存/另存为/模板/导入/导出、校验高亮、dry-run 预览无 Runner 调用、运行/暂停/恢复/取消、人工审批、运行历史与详情、崩溃恢复确认）与 Rust 唯一调度引擎（32 节点、条件分支、并行汇合、循环、重试退避、超时/取消进程树、持久化、异常恢复不重放已完成节点）。
9. **Settings**：10 个工具探测（adb/jadx/apktool/apksigner/zipalign/aapt2/java/scrcpy/ffmpeg/tesseract）、手动路径/恢复探测、平台包管理器安装（不隐式提权）、主题/语言、设置导出、旧版 macOS UserDefaults 预览导入（备份校验）、环境诊断、数据清理、可选本地 AI 适配器（默认关闭、显式调用）。

## 4. 关键质量约束

- 动作 → 校验 → IPC → Rust 服务 → 真实命令/处理 → 状态反馈 → 任务日志；禁止假按钮/假日志/静态成功。
- 所有设备命令后端重新解析设备并注入 `-s <serial>`；不通过宿主 shell 执行用户输入。
- 所有破坏性操作二次确认并预览对象；高风险节点默认需显式确认。
- 详细规格见 `PLANS.md`、`docs/MIGRATION_AUDIT.md`、`docs/IPC_CONTRACT.md`、`docs/WORKFLOW_SPEC.md`、`docs/SECURITY.md`、`docs/TEST_MATRIX.md`、`docs/RELEASE.md`。
