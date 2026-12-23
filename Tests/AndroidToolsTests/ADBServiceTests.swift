import Foundation
import XCTest
@testable import AndroidTools

private struct RecordedCommand: Sendable, Equatable {
    let executable: URL
    let arguments: [String]
}

private actor CommandRecorder {
    private var commands: [RecordedCommand] = []

    func append(_ command: RecordedCommand) {
        commands.append(command)
    }

    func snapshot() -> [RecordedCommand] {
        commands
    }
}

private struct RecordingRunner: CommandRunning {
    let recorder: CommandRecorder
    let result: ProcessResult

    func run(
        executable: URL,
        arguments: [String],
        environment: [String: String]?
    ) async throws -> ProcessResult {
        await recorder.append(RecordedCommand(executable: executable, arguments: arguments))
        return result
    }
}

final class ADBServiceTests: XCTestCase {
    private let adbURL = URL(fileURLWithPath: "/usr/local/bin/adb")

    func testPairPassesAddressAndCodeAsSeparateArguments() async throws {
        let recorder = CommandRecorder()
        let service = ADBService(runner: RecordingRunner(
            recorder: recorder,
            result: successfulResult("Successfully paired")
        ))

        _ = try await service.pair(
            adb: adbURL,
            address: "192.168.1.20:37123",
            code: "123456"
        )

        let commands = await recorder.snapshot()
        let command = try XCTUnwrap(commands.first)
        XCTAssertEqual(command.executable, adbURL)
        XCTAssertEqual(command.arguments, ["pair", "192.168.1.20:37123", "123456"])
    }

    func testInstallUsesSelectedSerialAndReplaceFlag() async throws {
        let recorder = CommandRecorder()
        let service = ADBService(runner: RecordingRunner(
            recorder: recorder,
            result: successfulResult("Success")
        ))
        let apk = URL(fileURLWithPath: "/Users/test/My App.apk")

        _ = try await service.install(adb: adbURL, serial: "phone-1", apk: apk)

        let commands = await recorder.snapshot()
        let command = try XCTUnwrap(commands.first)
        XCTAssertEqual(
            command.arguments,
            ["-s", "phone-1", "install", "-r", "/Users/test/My App.apk"]
        )
    }

    func testPushFallsBackToSDCardDownloadWhenSavedDestinationIsMacPath() async throws {
        let recorder = CommandRecorder()
        let service = ADBService(runner: RecordingRunner(
            recorder: recorder,
            result: successfulResult("1 file pushed")
        ))
        let localFile = URL(fileURLWithPath: "/Users/test/book.epub")

        _ = try await service.push(
            adb: adbURL,
            serial: "phone-1",
            localURLs: [localFile],
            remoteDirectory: "/Users/test/book.epub"
        )

        let commands = await recorder.snapshot()
        let command = try XCTUnwrap(commands.first)
        XCTAssertEqual(
            command.arguments,
            ["-s", "phone-1", "push", "/Users/test/book.epub", "/sdcard/Download"]
        )
    }

    func testRemoteDirectoryIsQuotedInsideDeviceShellCommand() async throws {
        let recorder = CommandRecorder()
        let service = ADBService(runner: RecordingRunner(
            recorder: recorder,
            result: successfulResult("photo.png\n")
        ))

        let entries = try await service.listDirectory(
            adb: adbURL,
            serial: "phone-1",
            path: "/sdcard/John's Files"
        )

        let commands = await recorder.snapshot()
        let command = try XCTUnwrap(commands.first)
        XCTAssertEqual(command.arguments.prefix(3), ["-s", "phone-1", "shell"])
        XCTAssertEqual(command.arguments[3], "ls -1Ap -- '/sdcard/John'\\''s Files'")
        XCTAssertEqual(entries.first?.path, "/sdcard/John's Files/photo.png")
    }

    private func successfulResult(_ output: String) -> ProcessResult {
        ProcessResult(
            status: 0,
            standardOutput: Data(output.utf8),
            standardError: Data()
        )
    }
}
