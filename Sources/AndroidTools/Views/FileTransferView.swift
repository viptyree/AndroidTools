import SwiftUI

struct FileTransferView: View {
    @EnvironmentObject private var app: AppState
    @AppStorage(PreferenceKeys.transferLocalFiles) private var localFilesJSON = "[]"
    @AppStorage(PreferenceKeys.transferRemoteDestination) private var remoteDestination = AndroidRemotePath.sdCardDownload
    @AppStorage(PreferenceKeys.transferBrowsePath) private var browsePath = AndroidRemotePath.sdCardDownload
    @AppStorage(PreferenceKeys.transferLastLocalDirectory) private var lastLocalDirectoryPath = ""
    @AppStorage(PreferenceKeys.transferPullDestination) private var pullDestinationPath = FileManager.default.urls(
        for: .downloadsDirectory,
        in: .userDomainMask
    ).first?.path ?? FileManager.default.homeDirectoryForCurrentUser.path
    @State private var selectedRemotePaths: Set<String> = []

    private var localFiles: [URL] { StoredPathList.urls(from: localFilesJSON) }
    private var lastLocalDirectory: URL? { StoredPath.url(from: lastLocalDirectoryPath) }
    private var pullDestination: URL? { StoredPath.url(from: pullDestinationPath) }
    private var isCurrentRemoteDirectoryLoaded: Bool {
        app.loadedRemotePath == AndroidRemotePath.normalized(browsePath)
    }

    var body: some View {
        PageScaffold(
            title: "File Transfer",
            subtitle: "在 Mac 与一个或多个 ADB 设备之间批量传输文件，并直接安装 APK。"
        ) {
            SectionCard(title: "目标设备") {
                DevicePicker()
            }

            HStack(alignment: .top, spacing: 18) {
                SectionCard(title: "Mac → Android", subtitle: "可一次选择多个本地文件；所选路径会在下次启动时恢复") {
                    HStack {
                        Button("选择文件…") {
                            let selected = FilePanels.chooseFiles(
                                multiple: true,
                                initialDirectory: lastLocalDirectory
                            )
                            guard !selected.isEmpty else { return }
                            localFilesJSON = StoredPathList.encode(selected)
                            lastLocalDirectoryPath = selected[0].deletingLastPathComponent().path
                        }
                        if !localFiles.isEmpty {
                            Button("清除") {
                                localFilesJSON = "[]"
                            }
                        }
                        Text(localFiles.isEmpty ? "未选择文件" : "已选择 \(localFiles.count) 个文件")
                            .foregroundStyle(.secondary)
                    }

                    if !localFiles.isEmpty {
                        ScrollView {
                            VStack(alignment: .leading, spacing: 4) {
                                ForEach(localFiles, id: \.self) { file in
                                    Text(file.path)
                                        .lineLimit(1)
                                        .truncationMode(.middle)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .frame(maxHeight: 100)
                    }

                    HStack {
                        TextField("手机目标目录", text: $remoteDestination)
                            .textFieldStyle(.roundedBorder)
                        Button("SD卡 Download") {
                            remoteDestination = AndroidRemotePath.sdCardDownload
                        }
                        .help("将手机保存目录设为 /sdcard/Download")
                    }

                    Button {
                        let files = localFiles
                        Task { await app.push(localURLs: files, remoteDirectory: remoteDestination) }
                    } label: {
                        Label("Push", systemImage: "arrow.right.circle")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(app.isBusy || localFiles.isEmpty)
                }

                SectionCard(title: "安装 APK", subtitle: "选择一个 APK，并通过 adb install -r 安装到目标设备") {
                    Button {
                        guard let apk = FilePanels.chooseFiles(
                            extensions: ["apk"],
                            multiple: false,
                            initialDirectory: lastLocalDirectory
                        ).first else { return }
                        lastLocalDirectoryPath = apk.deletingLastPathComponent().path
                        Task { await app.installAPK(apk) }
                    } label: {
                        Label("选择并安装 APK…", systemImage: "square.and.arrow.down")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(app.isBusy)
                }
            }

            SectionCard(title: "Android → Mac", subtitle: "打开手机目录后，可拉取目录内容；也可按住 Command 多选文件或子目录") {
                HStack {
                    TextField("手机目录", text: $browsePath)
                        .textFieldStyle(.roundedBorder)
                    Button("上一级") {
                        let parent = (browsePath as NSString).deletingLastPathComponent
                        browsePath = parent.isEmpty ? "/" : parent
                        selectedRemotePaths.removeAll()
                        Task { await app.browseRemote(path: browsePath) }
                    }
                    Button("打开") {
                        selectedRemotePaths.removeAll()
                        Task { await app.browseRemote(path: browsePath) }
                    }
                    .buttonStyle(.borderedProminent)
                }

                if app.remoteEntries.isEmpty {
                    Text("目录为空，或尚未加载。点击“打开”读取手机目录。")
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, minHeight: 140)
                } else {
                    List(selection: $selectedRemotePaths) {
                        ForEach(app.remoteEntries) { entry in
                            HStack {
                                Image(systemName: entry.isDirectory ? "folder.fill" : "doc")
                                Text(entry.name)
                                Spacer()
                            }
                            .contentShape(Rectangle())
                            .tag(entry.path)
                            .onTapGesture(count: 2) {
                                guard entry.isDirectory else { return }
                                browsePath = entry.path
                                selectedRemotePaths.removeAll()
                                Task { await app.browseRemote(path: entry.path) }
                            }
                        }
                    }
                    .frame(minHeight: 230)
                }

                HStack {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Mac 保存目录")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        Text(pullDestinationPath)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    Spacer()
                    Button("选择目录…") {
                        if let selected = FilePanels.chooseDirectory(initialDirectory: pullDestination) {
                            pullDestinationPath = selected.path
                        }
                    }
                    Button {
                        guard let destination = pullDestination else { return }
                        let paths = Array(selectedRemotePaths)
                        Task { await app.pull(remotePaths: paths, destination: destination) }
                    } label: {
                        Label("Pull Selected", systemImage: "arrow.left.circle")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(app.isBusy || selectedRemotePaths.isEmpty || pullDestination == nil)
                    Button {
                        guard let destination = pullDestination else { return }
                        let paths = app.remoteEntries.map(\.path)
                        Task { await app.pull(remotePaths: paths, destination: destination) }
                    } label: {
                        Label("Pull 当前目录内容", systemImage: "arrow.down.to.line")
                    }
                    .disabled(app.isBusy || !isCurrentRemoteDirectoryLoaded || app.remoteEntries.isEmpty || pullDestination == nil)
                }
            }

            OperationLogView()
        }
        .onAppear {
            remoteDestination = AndroidRemotePath.normalized(remoteDestination)
            browsePath = AndroidRemotePath.normalized(browsePath)
        }
    }
}
