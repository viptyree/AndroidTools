import Foundation

struct APKService: Sendable {
    private let runner: any CommandRunning

    init(runner: any CommandRunning) {
        self.runner = runner
    }

    func decompile(jadx: URL, apk: URL, outputDirectory: URL) async throws -> String {
        guard apk.pathExtension.lowercased() == "apk" else {
            throw AndroidToolsError.invalidInput("请选择一个 .apk 文件。")
        }

        let result = try await runner.run(
            executable: jadx,
            arguments: ["--show-bad-code", "-d", outputDirectory.path, apk.path]
        ).checked(executableName: "jadx")

        let output = result.combinedText.trimmingCharacters(in: .whitespacesAndNewlines)
        return output.isEmpty ? "反编译完成：\(outputDirectory.path)" : output
    }

    func rebuild(apktool: URL, projectDirectory: URL, outputAPK: URL) async throws -> String {
        guard outputAPK.pathExtension.lowercased() == "apk" else {
            throw AndroidToolsError.invalidInput("输出文件名必须以 .apk 结尾。")
        }

        let manifest = projectDirectory.appendingPathComponent("AndroidManifest.xml")
        guard FileManager.default.fileExists(atPath: manifest.path) else {
            throw AndroidToolsError.invalidInput("所选目录不是有效的 apktool 解码工程，缺少 AndroidManifest.xml。")
        }

        let result = try await runner.run(
            executable: apktool,
            arguments: ["b", projectDirectory.path, "-o", outputAPK.path, "-f"]
        ).checked(executableName: "apktool")

        let output = result.combinedText.trimmingCharacters(in: .whitespacesAndNewlines)
        return output.isEmpty ? "构建完成：\(outputAPK.path)" : output
    }
}

struct ToolInstaller: Sendable {
    private let runner: any CommandRunning

    init(runner: any CommandRunning) {
        self.runner = runner
    }

    func install(kind: ToolKind, brew: URL) async throws -> String {
        let result = try await runner.run(
            executable: brew,
            arguments: kind.brewInstallArguments
        ).checked(executableName: "brew")
        let output = result.combinedText.trimmingCharacters(in: .whitespacesAndNewlines)
        return output.isEmpty ? "\(kind.displayName) 安装完成" : output
    }
}
