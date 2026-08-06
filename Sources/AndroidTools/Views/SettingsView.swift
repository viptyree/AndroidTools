import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var app: AppState

    var body: some View {
        PageScaffold(
            title: "Settings",
            subtitle: "检测 adb、jadx 与 apktool；可通过 Homebrew 安装，或手动指定可执行文件。"
        ) {
            SectionCard(title: "工具状态", subtitle: "自动搜索 PATH、Homebrew 和常见 Android SDK 目录") {
                VStack(spacing: 12) {
                    ForEach(ToolKind.allCases) { kind in
                        ToolSettingsRow(kind: kind, store: app.tools)
                        if kind != ToolKind.allCases.last {
                            Divider()
                        }
                    }
                }
            }

            SectionCard(title: "安装方式") {
                if let brew = app.tools.homebrewURL() {
                    Label("已检测到 Homebrew：\(brew.path)", systemImage: "checkmark.circle.fill")
                        .foregroundStyle(.green)
                } else {
                    Label("未检测到 Homebrew。安装按钮不可用，但仍可手动选择工具路径。", systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange)
                }
                Text("AndroidTools 不会静默修改系统。点击安装后，会明确运行 brew install 对应工具。")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            OperationLogView()
        }
    }
}

private struct ToolSettingsRow: View {
    @EnvironmentObject private var app: AppState
    let kind: ToolKind
    @ObservedObject var store: ToolSettingsStore

    private var resolvedURL: URL? {
        store.resolvedURL(for: kind)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top) {
                Image(systemName: resolvedURL == nil ? "xmark.circle.fill" : "checkmark.circle.fill")
                    .foregroundStyle(resolvedURL == nil ? .red : .green)
                    .font(.title3)

                VStack(alignment: .leading, spacing: 3) {
                    Text(kind.displayName)
                        .font(.headline)
                    Text(kind.helpText)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Text(resolvedURL?.path ?? "未找到可执行文件")
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }

                Spacer()

                Button("选择路径…") {
                    guard let selected = FilePanels.chooseFiles(multiple: false).first else { return }
                    store.setManualPath(selected.path, for: kind)
                }

                if store.manualPath(for: kind) != nil {
                    Button("恢复自动") {
                        store.setManualPath(nil, for: kind)
                    }
                }

                Button(resolvedURL == nil ? "安装" : "重新安装") {
                    Task { await app.installTool(kind) }
                }
                .buttonStyle(.borderedProminent)
                .disabled(app.isBusy || store.homebrewURL() == nil)
            }

            if let manual = store.manualPath(for: kind), resolvedURL == nil {
                Text("手动路径不可执行：\(manual)")
                    .font(.caption)
                    .foregroundStyle(.red)
            }
        }
    }
}
