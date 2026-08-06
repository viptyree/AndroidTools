import SwiftUI

struct ScreenshotsView: View {
    @EnvironmentObject private var app: AppState
    @AppStorage(PreferenceKeys.screenshotsDestination) private var destinationPath = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent("Pictures")
        .path
    @AppStorage(PreferenceKeys.screenshotsRemoteDirectory) private var remoteDirectory = "/sdcard/Pictures/Screenshots"
    @AppStorage(PreferenceKeys.screenshotsLatestCount) private var latestCount = 1

    private var destination: URL {
        StoredPath.url(from: destinationPath)
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Pictures")
    }

    private static let filenameFormatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateFormat = "yyyyMMdd-HHmmss"
        return formatter
    }()

    var body: some View {
        PageScaffold(
            title: "Screenshots",
            subtitle: "通过已连接的 ADB 设备直接截屏，或拉取手机截图目录中的最新文件。"
        ) {
            SectionCard(title: "目标设备") {
                DevicePicker()
            }

            SectionCard(title: "保存位置", subtitle: "保存目录会在下次启动时自动恢复") {
                HStack {
                    Text(destination.path)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Button("选择文件夹…") {
                        if let selected = FilePanels.chooseDirectory(initialDirectory: destination) {
                            destinationPath = selected.path
                        }
                    }
                }
            }

            HStack(alignment: .top, spacing: 18) {
                SectionCard(title: "Shots", subtitle: "直接读取当前屏幕并保存为 PNG，不会在手机端创建临时文件") {
                    Button {
                        let name = "AndroidShot-\(Self.filenameFormatter.string(from: Date())).png"
                        let output = destination.appendingPathComponent(name)
                        Task { await app.captureScreenshot(to: output) }
                    } label: {
                        Label("Shots", systemImage: "camera.viewfinder")
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.large)
                    .disabled(app.isBusy)
                }

                SectionCard(title: "Pull", subtitle: "从手机截图目录拉取按修改时间排序的最新截图") {
                    TextField("手机截图目录", text: $remoteDirectory)
                        .textFieldStyle(.roundedBorder)
                    Stepper("最新 \(latestCount) 张", value: $latestCount, in: 1...20)
                    Button {
                        Task {
                            await app.pullLatestScreenshots(
                                remoteDirectory: remoteDirectory,
                                count: latestCount,
                                destination: destination
                            )
                        }
                    } label: {
                        Label("Pull Latest", systemImage: "arrow.down.circle")
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.large)
                    .disabled(app.isBusy || remoteDirectory.isEmpty)
                }
            }

            OperationLogView()
        }
    }
}
