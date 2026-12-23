import Foundation
import XCTest
@testable import AndroidTools

private actor APKCommandRecorder {
    private var commands: [[String]] = []

    func append(_ arguments: [String]) {
        commands.append(arguments)
    }

    func snapshot() -> [[String]] {
        commands
    }
}

private struct APKRecordingRunner: CommandRunning {
    let recorder: APKCommandRecorder
    let result: ProcessResult

    func run(
        executable: URL,
        arguments: [String],
        environment: [String: String]?
    ) async throws -> ProcessResult {
        await recorder.append(arguments)
        return result
    }
}

final class APKServiceTests: XCTestCase {
    private let jadxURL = URL(fileURLWithPath: "/usr/local/bin/jadx")

    private func makeOutputDirectory() throws -> URL {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("AndroidToolsTests.JADX.\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        addTeardownBlock {
            try? FileManager.default.removeItem(at: directory)
        }
        return directory
    }

    private func result(status: Int32, output: String) -> ProcessResult {
        ProcessResult(
            status: status,
            standardOutput: Data(output.utf8),
            standardError: Data()
        )
    }

    func testDecompilePassesArgumentsWithoutShellInterpolation() async throws {
        let recorder = APKCommandRecorder()
        let service = APKService(runner: APKRecordingRunner(
            recorder: recorder,
            result: result(status: 0, output: "INFO  - progress: 1 of 2 (50%)")
        ))
        let apk = URL(fileURLWithPath: "/Users/test/My App.apk")
        let outputDirectory = try makeOutputDirectory()

        let message = try await service.decompile(jadx: jadxURL, apk: apk, outputDirectory: outputDirectory)

        let commands = await recorder.snapshot()
        let arguments = try XCTUnwrap(commands.first)
        XCTAssertEqual(
            arguments,
            [
                "--show-bad-code",
                "--log-level",
                "error",
                "-d",
                outputDirectory.path,
                "/Users/test/My App.apk"
            ]
        )
        XCTAssertEqual(message, "反编译完成：\(outputDirectory.path)")
    }

    func testPartialDecompilationIsReportedAsSuccess() async throws {
        let recorder = APKCommandRecorder()
        let service = APKService(runner: APKRecordingRunner(
            recorder: recorder,
            result: result(
                status: JADXOutput.completedWithErrorsStatus,
                output: "INFO  - progress: 7258 of 7260 (99%)\rERROR - finished with errors, count: 149"
            )
        ))
        let outputDirectory = try makeOutputDirectory()

        let message = try await service.decompile(
            jadx: jadxURL,
            apk: URL(fileURLWithPath: "/Users/test/app.apk"),
            outputDirectory: outputDirectory
        )

        XCTAssertTrue(message.contains("149 个方法反编译出错"), message)
        XCTAssertTrue(message.contains(outputDirectory.path), message)
    }

    func testRealFailureThrowsWithoutProgressNoise() async throws {
        let recorder = APKCommandRecorder()
        let service = APKService(runner: APKRecordingRunner(
            recorder: recorder,
            result: result(
                status: 1,
                output: "INFO  - progress: 0 of 10 (0%)\rERROR - failed to load input file"
            )
        ))
        let outputDirectory = try makeOutputDirectory()

        do {
            _ = try await service.decompile(
                jadx: jadxURL,
                apk: URL(fileURLWithPath: "/Users/test/app.apk"),
                outputDirectory: outputDirectory
            )
            XCTFail("Expected jadx failure to be thrown")
        } catch {
            let description = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
            XCTAssertTrue(description.contains("退出码 1"), description)
            XCTAssertTrue(description.contains("failed to load input file"), description)
            XCTAssertFalse(description.contains("progress"), description)
        }
    }

    func testErrorCountParsesSummaryLine() {
        XCTAssertEqual(JADXOutput.errorCount(in: "ERROR - finished with errors, count: 137"), 137)
        XCTAssertNil(JADXOutput.errorCount(in: "ERROR - failed"))
    }
}
