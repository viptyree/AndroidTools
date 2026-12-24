# 安全、隐私与可信任边界

## 1. 本地优先

- 应用默认不发起任何网络请求；无账号、无遥测、无自动更新检查。设备序列号、APK、文件、日志、签名密钥、工作流均不离开本机，除非用户显式在 Settings 启用并点击“调用接口”向自己配置的 AI endpoint 发送提示词。
- 前端 CSP：`default-src 'self'`；脚本/样式仅本地资源（Monaco 使用本地打包 ESM 与 Worker，不加载 CDN）。

## 2. 命令执行

- 全部外部进程由 `SystemRunner` 使用 `tokio::process::Command::new(executable).args(argv)` 启动，**从不使用宿主 `sh -c` / `cmd /C` / `powershell -Command` 拼接用户文本**。
- 唯一需要 Android 远端 shell 字符串的场景（`ls`/`mv`/`mkdir`/`rm`/`pm`/`am`/`monkey`/`screenrecord`/`getprop`/预定义命令）均通过 `security::shell_quote` 单引号转义并作为 `adb -s <serial> shell <single-argv>` 的单一参数传递，且模板为固定命令；工作流 `shell_command` 只允许 4 个预定义模板，不接收任意脚本。
- 子进程默认独立进程组（`setsid`）；超时/取消使用 `SIGKILL` 杀整组（`kill(-pid)`）；输出有字节上限并标记截断。
- 工作目录、环境变量（如签名密码环境变量）仅对子进程生效；不写入日志。

## 3. 输入校验（后端再次校验）

- `serial`：非空、≤128、仅 `[A-Za-z0-9._:-]`，拒绝以 `-` 开头（防 adb 选项注入）。
- `host:port`：host 字符白名单 + 端口 1..65535；配对与连接地址分离；配对码仅字母数字，≤64。
- 包名：点分多段、每段 `[A-Za-z_][A-Za-z0-9_]*`。
- 远程路径：必须 `/` 开头，拒绝 `..`、NUL、换行、过长；默认 `/sdcard` 或 `/sdcard/Download`。
- 本地文件名：拒绝 `/`、`\`、NUL、控制字符、`.`、`..`。
- 删除：必须 `confirmed=true`；禁止 `/`、主目录、系统目录（`/System,/usr,/bin,/sbin,/etc,/Applications,/Library,/private,/opt`）；远端禁止 `/system,/vendor,/product,/data,/proc,/sys,/dev,/sdcard/Android` 等；本地优先移入回收站。
- 设备歧义：`resolve_device` 只在已选设备在线、或唯一在线设备时返回；多设备未选择返回 `MULTIPLE_DEVICES`；所有设备命令在后端解析，不信任前端。

## 4. APK / 工作区 / 工作流（不可信输入）

- ZIP：最多 20,000 条目、解压总大小 ≤2 GiB、单条目异常压缩比（>1000 且 >16MiB）拒绝；条目名拒绝绝对路径与 `..`（Zip Slip）；损坏包返回 `APK_INVALID`。
- APK 差异读取总量 ≤4 GiB；APK 文件 ≤2 GiB。
- 预览：文本/图片大小限制（16 MiB 图片、512 KiB 文本），二进制拒绝；符号链接在工作区树的目录遍历中不跟随（`symlink_metadata` 判断，前端仅对目录项继续加载；`safe_join` 防越出工作区）。
- 工作流导入：校验 `schemaVersion <= 1`，未知节点类型/危险节点/非法环/越权变量引用均报错；导入仅载入编辑器，不自动运行；`workflow_run` 强制再次校验；`workflow_dry_run` 不调用 Runner（`runnerCalls=0`）。
- 工作流签名密码：节点秘密字段字面值不写入 `workflows/workflow_versions/export`；`inputs` 敏感键写入 `workflow_runs` 前替换 `***`；`apksigner` 使用 `--ks-pass env:ANDROIDTOOLS_KS_PASS` / `--key-pass env:...`，argv 不含密码；错误/日志经过 `redact`；验证失败删除输出文件。
- 配对码：`adb_pair` 错误详情与消息经 `redact`；不写入任务事件/数据库/设置；前端输入框在尝试后清空，不持久化。旧版设置导入不读取任何配对码。

## 5. 设置与秘密

- `settings_update` 白名单前缀（`ui./export./workflow./files./media./terminal./adb.`）；键名含 `password/secret/token/pairingcode/paircode/privatekey/credential` 一律拒绝；值 ≤256 KiB。
- `settings_export` 过滤敏感键；`tool.path.*` 通过专门命令校验文件存在 + Unix 可执行位。
- 本版本不持久化 Keystore 密码/配对码/API Key；AI 适配器配置仅保存 endpoint 与 model（非秘密）。**未使用系统 Keychain**：当前设计是“默认不存储秘密”，未来若需记住密码应接入 Keychain/Credential Manager/Secret Service 并标注平台差异（`docs/TEST_MATRIX.md` 记为待办，不声称已实现）。
- 旧版导入（仅 macOS）：`/usr/bin/defaults read com.androidtools.mac <key>` 逐键读取，校验后写入；原值备份到 `legacy.migration.backup`；失败键跳过并列出。

## 6. AI 适配器

- 默认关闭；UI 需勾选“我了解数据将发送到 endpoint”并显式点击调用；未开启时后端也可直接访问但 UI 禁用。
- 通过系统 `curl`（`/usr/bin/curl` 存在时）POST 用户提供的 `http(s)://` endpoint，提示词经 stdin 传递（不作为 argv）；不自动附带设备数据/日志；响应解析失败返回结构化错误。

## 7. 已知未完成/风险

- 多窗口/多设备并发写操作没有全局文件锁（任务面板可同时运行多个 push/pull）；运行中任务互斥依赖设备 `-s` 与用户显式选择。
- 无 Developer ID 签名与公证（ad-hoc），macOS Gatekeeper 分发受限，见 `docs/RELEASE.md`。
- 真机安全行为（Root/Scoped Storage/OEM 权限差异）需真机矩阵验证，见 `docs/TEST_MATRIX.md`。
