# 发布说明与记录（v1.0.0）

## 1. 本机 macOS 构建与安装

构建命令（在 `AndroidTools-Tauri/`）：

```bash
npm ci
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri build
```

产物：
- `src-tauri/target/release/bundle/macos/AndroidTools.app`
- 可执行文件 `src-tauri/target/release/androidtools`

安装到 `/Applications/AndroidTools.app`（覆盖旧 SwiftUI 版本；旧源码仍在仓库中保留）：

```bash
ditto "src-tauri/target/release/bundle/macos/AndroidTools.app" "/Applications/AndroidTools.app"
codesign --force --deep --sign - "/Applications/AndroidTools.app"
codesign --verify --deep --strict --verbose=2 "/Applications/AndroidTools.app"
```

实测记录见本文件末尾“构建实测”。

## 2. 签名状态

- 当前 Release `.app` 使用 **ad-hoc 签名**（`signingIdentity: "-"`），未使用 Apple Developer ID，未公证。
- 阻塞正式可信发布：缺少 Developer ID Application 证书与 Apple ID 公证凭据（`notarytool`）。在具备凭据的机器上应：
  ```bash
  codesign --force --deep --options runtime --sign "Developer ID Application: ..." AndroidTools.app
  xcrun notarytool submit AndroidTools.dmg --keychain-profile <profile> --wait
  xcrun stapler staple AndroidTools.app
  ```
- 未创建 DMG/ZIP 发行包与校验和（可在公证后通过 `npm run tauri build -- --bundles app,dmg` 生成）。

## 3. 跨平台发行指引

| 平台 | 产物 | 签名/公证 | 状态 |
|---|---|---|---|
| macOS 13+ ARM64/x64 | `.app`（本机 x64） | ad-hoc；Developer ID 未配置 | 本机 x64 构建已验证；ARM64 未在本机构建（CI 矩阵 `macos-latest` 可覆盖） |
| Windows 10/11 x64 | `.msi`/NSIS `.exe`（Tauri targets 需改为 `msi`/`nsis`） | 未签名（可选代码签名） | 未在本机验证；CI 配置存在 |
| Ubuntu 24.04 x64 | `.deb`/AppImage（teb 需装 `libwebkit2gtk-4.1-dev` 等） | 无（包管理器/AppImage） | 未在本机验证；CI 配置存在 |

## 4. 升级/回滚

- 新版本覆盖安装前建议备份 `~/Library/Application Support/com.androidtools.desktop/androidtools.db`（SQLite）与用户导出目录；应用只读旧 SwiftUI 的 UserDefaults 域 `com.androidtools.mac`（通过 Settings → “预览旧版设置”显式导入），不会自动修改旧数据。
- 回滚：保留旧 SwiftUI 源码与 `dist/AndroidTools-0.2.0-macOS.zip`，可重新复制旧 `.app` 到 `/Applications`。升级/回滚不会删除用户工作区中已生成的 APK/jadx/apktool 文件。
- 旧版设置导入失败时可通过 `legacy.migration.backup` 恢复原值；应用内“导出设置 JSON”用于手工迁移。

## 5. 已知限制

- 未完成真机矩阵、Windows/Linux 实机、Developer ID 公证、DMG、Playwright E2E（详见 `docs/TEST_MATRIX.md`）。
- 未使用系统 Keychain 持久化秘密（设计为不存储密码/配对码）。
- 多设备并发写操作没有全局文件锁。

## 6. 构建实测（2026-12-24）

- 前端：`npm run build` exit 0；`npm test` 12/12（含 TaskPanel 回归测试）；`npx tsc --noEmit` exit 0。
- Rust：`cargo test --lib` 57/57；`cargo check` exit 0。
- Tauri Release 构建：`npm run tauri build` → **exit 0**。产物：
  - `/Volumes/Macintosh HD/Tools/AndroidTools/AndroidTools-Tauri/src-tauri/target/release/bundle/macos/AndroidTools.app`（**10.50 MiB**）
  - 可执行文件：`src-tauri/target/release/androidtools`
- 覆盖安装：停止运行中的旧 SwiftUI 进程（PID 76759，`com.androidtools.mac` 0.2.0），`rm -rf /Applications/AndroidTools.app` 后 `ditto` 新 `.app` 到 `/Applications/AndroidTools.app`（11M），`codesign --force --deep --sign -`。
- 签名校验：`codesign --verify --deep --strict` → `valid on disk` / `satisfies its Designated Requirement`。
- 安装后 bundle：`CFBundleIdentifier=com.androidtools.desktop`，`CFBundleShortVersionString=1.0.0`；主二进制 SHA-256：`c5b27b903abdec1e7a9ad85d561b348e0ee482f23d96edea2c963fe1df2670af`。
- 启动冒烟：`open -na /Applications/AndroidTools.app` → 新进程 `/Applications/AndroidTools.app/Contents/MacOS/androidtools`（PID 91082）存活；应用数据目录 `~/Library/Application Support/com.androidtools.desktop/` 创建 `androidtools.db` + WAL，SQLite 表齐全（`settings,tasks,task_events,workflows,workflow_runs,workflow_node_runs,workflow_versions,devices,recent_projects,file_favorites,media_history,tool_installs,artifacts,command_templates`），`settings` 中已写入 `ui.activeTab = "dashboard"` — 证明 Tauri 前端已加载并成功调用 Rust IPC `settings_update`。
- 未取得 GUI 截图（本机终端无屏幕录制权限，`screencapture` 返回 `could not create image from display`）；真机/视觉人工验收仍未完成。

### 修复记录：首次安装版“界面渲染出错”

- 现象：首次安装的 v1.0.0 启动后显示 ErrorBoundary 的“界面渲染出错”。
- 根因：`src/components/TaskPanel.tsx` 的 Zustand selector `useAppStore((s) => s.selectedTaskId ? s.taskEvents[s.selectedTaskId] || [] : [])` 在无选中任务时每次返回新数组，触发 React 18 `useSyncExternalStore` 的 getSnapshot 缓存告警并升级为 React error #185（Maximum update depth exceeded）。
- 修复：返回模块级稳定常量 `EMPTY_EVENTS`（`s.taskEvents[s.selectedTaskId] ?? EMPTY_EVENTS`），并新增 `src/components/TaskPanel.test.tsx` 回归测试（2 项）。Vitest 由 10 项增至 12 项全部通过。
- 浏览器冒烟（Chrome DevTools + Vite preview + mock Tauri IPC）：Dashboard 正常；依次切换 Devices/Apps/APK/Files/Media/Terminal/Tasks/Settings/Dashboard 均无 console error / `界面渲染出错`；Tasks 载入测试模板渲染 4 个 React Flow 节点，校验返回通过，试运行显示 `runnerCalls=0`；1280×820 截图确认画布、Inspector、底部抽屉布局正常。
- 重新构建并覆盖安装：`npm run tauri build` exit 0（10.50 MiB）；`codesign --verify --deep --strict` 通过；安装后主二进制 SHA-256：`0e6b3d8d5ed8eb60df441a96c3da7dec128500e10bb73dcc7f0e17282a1e39ec`（ad-hoc 重签后）。
- 安装版 IPC 冒烟：将 SQLite `settings.ui.activeTab` 设为无效值 `"invalid"`，重启 `/Applications/AndroidTools.app` 后该值被前端通过 IPC 改回 `"dashboard"`，新进程存活（PID 12999），证明安装版前端加载与 IPC 正常。
