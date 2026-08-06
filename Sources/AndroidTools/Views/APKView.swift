import SwiftUI

struct APKView: View {
    @EnvironmentObject private var app: AppState
    @AppStorage(PreferenceKeys.apkInputPath) private var apkPath = ""
    @AppStorage(PreferenceKeys.apkDecompileOutputPath) private var decompileOutputPath = ""
    @AppStorage(PreferenceKeys.apkProjectPath) private var projectDirectoryPath = ""
    @AppStorage(PreferenceKeys.apkRebuiltOutputPath) private var rebuiltAPKPath = ""

    private var apkURL: URL? { StoredPath.url(from: apkPath) }
    private var decompileOutput: URL? { StoredPath.url(from: decompileOutputPath) }
    private var projectDirectory: URL? { StoredPath.url(from: projectDirectoryPath) }
    private var rebuiltAPK: URL? { StoredPath.url(from: rebuiltAPKPath) }

    var body: some View {
        PageScaffold(
            title: "APK",
            subtitle: "使用 jadx 反编译 APK，并使用 apktool 重建已解码的 APK 工程。"
        ) {
            HStack(alignment: .top, spacing: 18) {
                SectionCard(title: "反编译", subtitle: "输入 APK，输出到单独目录") {
                    pathRow(label: "APK", value: apkPath) {
                        if let selected = FilePanels.chooseFiles(
                            extensions: ["apk"],
                            multiple: false,
                            initialDirectory: apkURL?.deletingLastPathComponent()
                        ).first {
                            apkPath = selected.path
                        }
                    }
                    pathRow(label: "输出目录", value: decompileOutputPath) {
                        if let selected = FilePanels.chooseDirectory(initialDirectory: decompileOutput) {
                            decompileOutputPath = selected.path
                        }
                    }
                    Button {
                        guard let apkURL, let decompileOutput else { return }
                        Task { await app.decompile(apk: apkURL, outputDirectory: decompileOutput) }
                    } label: {
                        Label("Decompile with jadx", systemImage: "shippingbox.and.arrow.backward")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(app.isBusy || apkURL == nil || decompileOutput == nil)
                }

                SectionCard(title: "重新编译", subtitle: "适用于由 apktool 解码且包含 AndroidManifest.xml 的工程") {
                    pathRow(label: "工程目录", value: projectDirectoryPath) {
                        if let selected = FilePanels.chooseDirectory(initialDirectory: projectDirectory) {
                            projectDirectoryPath = selected.path
                        }
                    }
                    pathRow(label: "输出 APK", value: rebuiltAPKPath) {
                        if let selected = FilePanels.saveFile(
                            defaultName: "rebuilt.apk",
                            extension: "apk",
                            initialDirectory: rebuiltAPK?.deletingLastPathComponent()
                        ) {
                            rebuiltAPKPath = selected.path
                        }
                    }
                    Button {
                        guard let projectDirectory, let rebuiltAPK else { return }
                        Task { await app.rebuild(projectDirectory: projectDirectory, outputAPK: rebuiltAPK) }
                    } label: {
                        Label("Build with apktool", systemImage: "hammer")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(app.isBusy || projectDirectory == nil || rebuiltAPK == nil)
                }
            }

            SectionCard(
                title: "说明",
                subtitle: "jadx 的输出是面向阅读与分析的源码；可重建工程应由 apktool 解码产生"
            ) {
                Text("重建后的 APK 默认未签名。安装到真实设备前通常还需要使用 apksigner 进行签名；当前版本先完成需求中的反编译与重新构建工作流。")
                    .foregroundStyle(.secondary)
            }

            OperationLogView()
        }
    }

    @ViewBuilder
    private func pathRow(label: String, value: String, action: @escaping () -> Void) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(label)
                .font(.caption)
                .foregroundStyle(.secondary)
            HStack {
                Text(value.isEmpty ? "未选择" : value)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button("选择…", action: action)
            }
        }
    }
}
