import Foundation

struct ProcessResult: Sendable {
    let status: Int32
    let standardOutput: Data
    let standardError: Data

    var stdoutText: String {
        String(data: standardOutput, encoding: .utf8) ?? ""
    }

    var stderrText: String {
        String(data: standardError, encoding: .utf8) ?? ""
    }

    var combinedText: String {
        [stdoutText, stderrText]
            .filter { !$0.isEmpty }
            .joined(separator: "\n")
    }

    func checked(executableName: String) throws -> ProcessResult {
        guard status == 0 else {
            throw AndroidToolsError.commandFailed(
                executable: executableName,
                status: status,
                output: combinedText
            )
        }
        return self
    }
}

protocol CommandRunning: Sendable {
    func run(
        executable: URL,
        arguments: [String],
        environment: [String: String]?
    ) async throws -> ProcessResult
}

extension CommandRunning {
    func run(executable: URL, arguments: [String]) async throws -> ProcessResult {
        try await run(executable: executable, arguments: arguments, environment: nil)
    }
}

private final class LockedDataBox: @unchecked Sendable {
    private let lock = NSLock()
    private var data = Data()

    func append(_ newData: Data) {
        lock.lock()
        data.append(newData)
        lock.unlock()
    }

    func snapshot() -> Data {
        lock.lock()
        defer { lock.unlock() }
        return data
    }
}

struct ProcessRunner: CommandRunning {
    func run(
        executable: URL,
        arguments: [String],
        environment: [String: String]? = nil
    ) async throws -> ProcessResult {
        try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                let process = Process()
                let outputPipe = Pipe()
                let errorPipe = Pipe()
                let outputBox = LockedDataBox()
                let errorBox = LockedDataBox()

                process.executableURL = executable
                process.arguments = arguments
                process.standardOutput = outputPipe
                process.standardError = errorPipe
                if let environment {
                    process.environment = ProcessInfo.processInfo.environment.merging(environment) { _, new in new }
                }

                outputPipe.fileHandleForReading.readabilityHandler = { handle in
                    let data = handle.availableData
                    if !data.isEmpty { outputBox.append(data) }
                }
                errorPipe.fileHandleForReading.readabilityHandler = { handle in
                    let data = handle.availableData
                    if !data.isEmpty { errorBox.append(data) }
                }

                do {
                    try process.run()
                    process.waitUntilExit()
                    outputPipe.fileHandleForReading.readabilityHandler = nil
                    errorPipe.fileHandleForReading.readabilityHandler = nil

                    let remainingOutput = outputPipe.fileHandleForReading.readDataToEndOfFile()
                    let remainingError = errorPipe.fileHandleForReading.readDataToEndOfFile()
                    if !remainingOutput.isEmpty { outputBox.append(remainingOutput) }
                    if !remainingError.isEmpty { errorBox.append(remainingError) }

                    continuation.resume(returning: ProcessResult(
                        status: process.terminationStatus,
                        standardOutput: outputBox.snapshot(),
                        standardError: errorBox.snapshot()
                    ))
                } catch {
                    outputPipe.fileHandleForReading.readabilityHandler = nil
                    errorPipe.fileHandleForReading.readabilityHandler = nil
                    continuation.resume(throwing: error)
                }
            }
        }
    }
}
