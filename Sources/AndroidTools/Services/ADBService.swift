import Foundation

struct ADBService: Sendable {
    private let runner: any CommandRunning

    init(runner: any CommandRunning) {
        self.runner = runner
    }

    func devices(adb: URL) async throws -> [ADBDevice] {
        let result = try await runner.run(executable: adb, arguments: ["devices", "-l"])
            .checked(executableName: "adb")
        return ADBOutputParser.parseDevices(result.stdoutText)
    }

    func pair(adb: URL, address: String, code: String) async throws -> String {
        try validateAddress(address)
        let trimmedCode = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedCode.isEmpty else {
            throw AndroidToolsError.invalidInput("请输入无线调试配对码。")
        }
        return try await checkedText(adb: adb, arguments: ["pair", address, trimmedCode])
    }

    func connect(adb: URL, address: String) async throws -> String {
        try validateAddress(address)
        return try await checkedText(adb: adb, arguments: ["connect", address])
    }

    func disconnect(adb: URL, address: String?) async throws -> String {
        let trimmed = address?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let arguments = trimmed.isEmpty ? ["disconnect"] : ["disconnect", trimmed]
        return try await checkedText(adb: adb, arguments: arguments)
    }

    func startServer(adb: URL) async throws -> String {
        try await checkedText(adb: adb, arguments: ["start-server"])
    }

    func killServer(adb: URL) async throws -> String {
        try await checkedText(adb: adb, arguments: ["kill-server"])
    }

    func push(adb: URL, serial: String, localURLs: [URL], remoteDirectory: String) async throws -> String {
        let destination = normalizedRemotePath(remoteDirectory)
        guard !localURLs.isEmpty else {
            throw AndroidToolsError.invalidInput("请至少选择一个要推送的本地文件。")
        }

        var messages: [String] = []
        for localURL in localURLs {
            let result = try await checkedText(
                adb: adb,
                arguments: ["-s", serial, "push", localURL.path, destination]
            )
            messages.append("\(localURL.lastPathComponent): \(result)")
        }
        return messages.joined(separator: "\n")
    }

    func pull(adb: URL, serial: String, remotePaths: [String], destination: URL) async throws -> String {
        guard !remotePaths.isEmpty else {
            throw AndroidToolsError.invalidInput("请至少选择一个要拉取的手机文件。")
        }

        var messages: [String] = []
        for remotePath in remotePaths {
            let result = try await checkedText(
                adb: adb,
                arguments: ["-s", serial, "pull", normalizedRemotePath(remotePath), destination.path]
            )
            messages.append("\((remotePath as NSString).lastPathComponent): \(result)")
        }
        return messages.joined(separator: "\n")
    }

    func install(adb: URL, serial: String, apk: URL) async throws -> String {
        guard apk.pathExtension.lowercased() == "apk" else {
            throw AndroidToolsError.invalidInput("请选择一个 .apk 文件。")
        }
        return try await checkedText(
            adb: adb,
            arguments: ["-s", serial, "install", "-r", apk.path]
        )
    }

    func listDirectory(adb: URL, serial: String, path: String) async throws -> [RemoteEntry] {
        let normalized = normalizedRemotePath(path)
        let command = "ls -1Ap -- \(shellQuote(normalized))"
        let result = try await runner.run(
            executable: adb,
            arguments: ["-s", serial, "shell", command]
        ).checked(executableName: "adb")
        return ADBOutputParser.parseRemoteEntries(result.stdoutText, basePath: normalized)
    }

    func captureScreenshot(adb: URL, serial: String) async throws -> Data {
        let result = try await runner.run(
            executable: adb,
            arguments: ["-s", serial, "exec-out", "screencap", "-p"]
        ).checked(executableName: "adb")

        guard !result.standardOutput.isEmpty else {
            throw AndroidToolsError.invalidInput("设备没有返回截图数据。")
        }
        return result.standardOutput
    }

    func latestScreenshotPaths(
        adb: URL,
        serial: String,
        directory: String,
        count: Int
    ) async throws -> [String] {
        let normalized = normalizedRemotePath(directory)
        let safeCount = min(max(count, 1), 50)
        let command = "ls -1t -- \(shellQuote(normalized))"
        let result = try await runner.run(
            executable: adb,
            arguments: ["-s", serial, "shell", command]
        ).checked(executableName: "adb")

        return result.stdoutText
            .split(whereSeparator: \.isNewline)
            .prefix(safeCount)
            .map(String.init)
            .filter { !$0.isEmpty }
            .map { normalized + (normalized.hasSuffix("/") ? "" : "/") + $0 }
    }

    private func checkedText(adb: URL, arguments: [String]) async throws -> String {
        let result = try await runner.run(executable: adb, arguments: arguments)
            .checked(executableName: "adb")
        let text = result.combinedText.trimmingCharacters(in: .whitespacesAndNewlines)
        return text.isEmpty ? "完成" : text
    }

    private func validateAddress(_ address: String) throws {
        let trimmed = address.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed.contains(":") else {
            throw AndroidToolsError.invalidInput("请输入包含端口的设备地址，例如 192.168.1.20:37123。")
        }
    }

    private func normalizedRemotePath(_ path: String) -> String {
        let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? "/sdcard/Download" : trimmed
    }

    private func shellQuote(_ value: String) -> String {
        "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }
}
