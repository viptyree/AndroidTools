import Foundation

enum PreferenceKeys {
    static let selectedTab = "AndroidTools.selectedTab"
    static let selectedDeviceSerial = "AndroidTools.selectedDeviceSerial"

    static let pairAddress = "AndroidTools.adb.pairAddress"
    static let connectAddress = "AndroidTools.adb.connectAddress"

    static let apkInputPath = "AndroidTools.apk.inputPath"
    static let apkDecompileOutputPath = "AndroidTools.apk.decompileOutputPath"
    static let apkProjectPath = "AndroidTools.apk.projectPath"
    static let apkRebuiltOutputPath = "AndroidTools.apk.rebuiltOutputPath"

    static let transferRemoteDestination = "AndroidTools.transfer.remoteDestination"
    static let transferBrowsePath = "AndroidTools.transfer.browsePath"
    static let transferLocalFiles = "AndroidTools.transfer.localFiles"
    static let transferLastLocalDirectory = "AndroidTools.transfer.lastLocalDirectory"
    static let transferPullDestination = "AndroidTools.transfer.pullDestination"

    static let screenshotsDestination = "AndroidTools.screenshots.destination"
    static let screenshotsRemoteDirectory = "AndroidTools.screenshots.remoteDirectory"
    static let screenshotsLatestCount = "AndroidTools.screenshots.latestCount"
}

enum AndroidRemotePath {
    static let sdCardDownload = "/sdcard/Download"

    static func normalized(_ path: String) -> String {
        let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return sdCardDownload }

        // A remote adb destination must not be a macOS local path. Older saved
        // preferences could contain the selected Mac file path by mistake.
        if trimmed.hasPrefix("/Users/") || trimmed.hasPrefix("file://") {
            return sdCardDownload
        }
        return trimmed
    }
}

enum StoredPath {
    static func url(from path: String) -> URL? {
        let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : URL(fileURLWithPath: trimmed)
    }
}

enum StoredPathList {
    static func urls(from encodedPaths: String) -> [URL] {
        guard let data = encodedPaths.data(using: .utf8),
              let paths = try? JSONDecoder().decode([String].self, from: data) else {
            return []
        }
        return paths.map(URL.init(fileURLWithPath:))
    }

    static func encode(_ urls: [URL]) -> String {
        let paths = urls.map(\.path)
        guard let data = try? JSONEncoder().encode(paths),
              let value = String(data: data, encoding: .utf8) else {
            return "[]"
        }
        return value
    }
}
