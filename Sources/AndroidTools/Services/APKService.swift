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
            arguments: ["--show-bad-code", "--log-level", "error", "-d", outputDirectory.path, apk.path]
        )
        let output = JADXOutput.cleaned(result.combinedText)

        // jadx exits with code 3 when it decompiled the APK but some methods
        // failed. The output tree is still usable, so this is a partial success
        // rather than an error worth interrupting the user for.
        if result.status == JADXOutput.completedWithErrorsStatus,
           FileManager.default.fileExists(atPath: outputDirectory.path) {
            let detail = JADXOutput.errorCount(in: output)
                .map { "\($0) 个方法反编译出错" } ?? "部分方法反编译出错"
            return "反编译完成（\(detail)，已输出可读代码）：\(outputDirectory.path)"
        }

        guard result.status == 0 else {
            throw AndroidToolsError.commandFailed(
                executable: "jadx",
                status: result.status,
                output: output
            )
        }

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

enum JADXOutput {
    /// jadx finished decompiling but reported unsupported methods.
    static let completedWithErrorsStatus: Int32 = 3

    /// jadx writes progress updates with carriage returns, which drown out the
    /// diagnostics that matter. Normalize line endings and drop progress lines.
    static func cleaned(_ text: String) -> String {
        text
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty && !$0.hasPrefix("INFO  - progress:") }
            .joined(separator: "\n")
    }

    static func errorCount(in text: String) -> Int? {
        let marker = "finished with errors, count: "
        guard let range = text.range(of: marker) else { return nil }
        let digits = text[range.upperBound...].prefix { $0.isNumber }
        return Int(digits)
    }
}
