import Foundation

enum ToolKind: String, CaseIterable, Identifiable, Sendable {
    case adb
    case jadx
    case apktool

    var id: String { rawValue }

    var displayName: String {
        switch self {
        case .adb: return "Android Debug Bridge"
        case .jadx: return "jadx"
        case .apktool: return "apktool"
        }
    }

    var executableName: String { rawValue }

    var brewFormula: String {
        switch self {
        case .adb: return "android-platform-tools"
        case .jadx: return "jadx"
        case .apktool: return "apktool"
        }
    }

    var brewInstallArguments: [String] {
        switch self {
        case .adb:
            return ["install", "--cask", brewFormula]
        case .jadx, .apktool:
            return ["install", brewFormula]
        }
    }

    var helpText: String {
        switch self {
        case .adb: return "设备连接、文件传输、安装和截图"
        case .jadx: return "将 APK 反编译为可阅读的源代码"
        case .apktool: return "重建由 apktool 解码的 APK 工程"
        }
    }
}

@MainActor
final class ToolSettingsStore: ObservableObject {
    @Published private(set) var revision = 0
    private let defaults: UserDefaults
    private let fileManager: FileManager

    init(defaults: UserDefaults = .standard, fileManager: FileManager = .default) {
        self.defaults = defaults
        self.fileManager = fileManager
    }

    func manualPath(for kind: ToolKind) -> String? {
        defaults.string(forKey: key(for: kind))
    }

    func setManualPath(_ path: String?, for kind: ToolKind) {
        let trimmed = path?.trimmingCharacters(in: .whitespacesAndNewlines)
        if let trimmed, !trimmed.isEmpty {
            defaults.set(trimmed, forKey: key(for: kind))
        } else {
            defaults.removeObject(forKey: key(for: kind))
        }
        revision += 1
    }

    func resolvedURL(for kind: ToolKind) -> URL? {
        _ = revision

        if let manual = manualPath(for: kind), fileManager.isExecutableFile(atPath: manual) {
            return URL(fileURLWithPath: manual)
        }

        for candidate in automaticCandidates(for: kind) where fileManager.isExecutableFile(atPath: candidate) {
            return URL(fileURLWithPath: candidate)
        }

        return nil
    }

    func homebrewURL() -> URL? {
        let candidates = [
            "/opt/homebrew/bin/brew",
            "/usr/local/bin/brew"
        ]
        return candidates.first(where: fileManager.isExecutableFile(atPath:)).map(URL.init(fileURLWithPath:))
    }

    func refresh() {
        revision += 1
    }

    private func key(for kind: ToolKind) -> String {
        "AndroidTools.toolPath.\(kind.rawValue)"
    }

    private func automaticCandidates(for kind: ToolKind) -> [String] {
        let executable = kind.executableName
        let pathDirectories = (ProcessInfo.processInfo.environment["PATH"] ?? "")
            .split(separator: ":")
            .map(String.init)

        let commonDirectories = [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/bin",
            NSString(string: "~/Library/Android/sdk/platform-tools").expandingTildeInPath,
            NSString(string: "~/Library/Application Support/AndroidTools/bin").expandingTildeInPath
        ]

        return Array(Set(pathDirectories + commonDirectories))
            .map { URL(fileURLWithPath: $0).appendingPathComponent(executable).path }
    }
}
