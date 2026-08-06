import AppKit
import SwiftUI
import UniformTypeIdentifiers

struct SectionCard<Content: View>: View {
    let title: String
    let subtitle: String?
    @ViewBuilder let content: Content

    init(title: String, subtitle: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.subtitle = subtitle
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 3) {
                Text(title)
                    .font(.headline)
                if let subtitle {
                    Text(subtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            content
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .stroke(.quaternary, lineWidth: 1)
        }
    }
}

struct DevicePicker: View {
    @EnvironmentObject private var app: AppState

    var body: some View {
        HStack {
            Picker("目标设备", selection: $app.selectedDeviceSerial) {
                Text(app.connectedDevices.count == 1 ? "自动：\(app.connectedDevices[0].displayName)" : "自动选择")
                    .tag(String?.none)
                ForEach(app.connectedDevices) { device in
                    Text(device.displayName)
                        .tag(Optional(device.serial))
                }
            }
            .frame(maxWidth: 440)

            Button {
                Task { await app.refreshDevices() }
            } label: {
                Label("刷新", systemImage: "arrow.clockwise")
            }
            .disabled(app.isBusy)
        }
    }
}

struct OperationLogView: View {
    @EnvironmentObject private var app: AppState

    private static let formatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateFormat = "HH:mm:ss"
        return formatter
    }()

    var body: some View {
        SectionCard(title: "操作日志", subtitle: "显示外部工具返回的结果与错误") {
            HStack {
                Spacer()
                Button("清空") { app.clearLogs() }
                    .disabled(app.logs.isEmpty)
            }

            if app.logs.isEmpty {
                Text("暂无操作记录")
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, minHeight: 100)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 8) {
                        ForEach(app.logs.reversed()) { entry in
                            HStack(alignment: .top, spacing: 8) {
                                Text(Self.formatter.string(from: entry.date))
                                    .foregroundStyle(.secondary)
                                    .monospacedDigit()
                                Text(entry.level.rawValue)
                                    .font(.caption.bold())
                                    .frame(width: 42, alignment: .leading)
                                Text(entry.message)
                                    .textSelection(.enabled)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                            .font(.caption)
                        }
                    }
                }
                .frame(minHeight: 130, maxHeight: 240)
            }
        }
    }
}

@MainActor
enum FilePanels {
    static func chooseFiles(
        extensions: [String]? = nil,
        multiple: Bool = true,
        initialDirectory: URL? = nil
    ) -> [URL] {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = multiple
        panel.directoryURL = initialDirectory
        if let extensions {
            panel.allowedContentTypes = extensions.compactMap { UTType(filenameExtension: $0) }
        }
        return panel.runModal() == .OK ? panel.urls : []
    }

    static func chooseDirectory(initialDirectory: URL? = nil) -> URL? {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.directoryURL = initialDirectory
        return panel.runModal() == .OK ? panel.url : nil
    }

    static func saveFile(
        defaultName: String,
        extension fileExtension: String,
        initialDirectory: URL? = nil
    ) -> URL? {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = defaultName
        panel.directoryURL = initialDirectory
        if let contentType = UTType(filenameExtension: fileExtension) {
            panel.allowedContentTypes = [contentType]
        }
        panel.canCreateDirectories = true
        return panel.runModal() == .OK ? panel.url : nil
    }
}
