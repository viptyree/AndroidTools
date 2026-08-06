import Foundation

struct ADBDevice: Identifiable, Hashable, Sendable {
    enum State: String, Sendable {
        case device
        case offline
        case unauthorized
        case unknown
    }

    let serial: String
    let state: State
    let product: String?
    let model: String?
    let transportID: String?

    var id: String { serial }
    var displayName: String {
        if let model, !model.isEmpty {
            return "\(model) (\(serial))"
        }
        return serial
    }

    var isConnected: Bool { state == .device }
}

struct RemoteEntry: Identifiable, Hashable, Sendable {
    let name: String
    let path: String
    let isDirectory: Bool

    var id: String { path }
}

struct OperationLog: Identifiable, Sendable {
    enum Level: String, Sendable {
        case info = "INFO"
        case success = "OK"
        case error = "ERROR"
    }

    let id = UUID()
    let date: Date
    let level: Level
    let message: String
}

struct PresentedError: Identifiable {
    let id = UUID()
    let title: String
    let message: String
}

enum AndroidToolsError: LocalizedError {
    case toolMissing(String)
    case noConnectedDevice
    case multipleDevicesRequireSelection
    case invalidInput(String)
    case commandFailed(executable: String, status: Int32, output: String)
    case homebrewMissing

    var errorDescription: String? {
        switch self {
        case .toolMissing(let name):
            return "未找到 \(name)。请在 Settings 中安装或设置工具路径。"
        case .noConnectedDevice:
            return "没有可用的 ADB 设备。请先连接或配对设备。"
        case .multipleDevicesRequireSelection:
            return "检测到多个设备，请先选择目标设备。"
        case .invalidInput(let message):
            return message
        case .commandFailed(let executable, let status, let output):
            let detail = output.trimmingCharacters(in: .whitespacesAndNewlines)
            return "\(executable) 执行失败（退出码 \(status)）\(detail.isEmpty ? "" : "：\(detail)")"
        case .homebrewMissing:
            return "未找到 Homebrew。请先安装 Homebrew，或手动安装工具后设置路径。"
        }
    }
}

enum DeviceResolver {
    static func resolve(from devices: [ADBDevice], selectedSerial: String?) throws -> ADBDevice {
        let connected = devices.filter(\.isConnected)

        if let selectedSerial,
           let selected = connected.first(where: { $0.serial == selectedSerial }) {
            return selected
        }

        if connected.count == 1, let only = connected.first {
            return only
        }

        if connected.isEmpty {
            throw AndroidToolsError.noConnectedDevice
        }

        throw AndroidToolsError.multipleDevicesRequireSelection
    }
}

enum ADBOutputParser {
    static func parseDevices(_ output: String) -> [ADBDevice] {
        output
            .split(whereSeparator: \.isNewline)
            .dropFirst()
            .compactMap { line -> ADBDevice? in
                let columns = line.split(whereSeparator: \.isWhitespace).map(String.init)
                guard columns.count >= 2 else { return nil }

                let serial = columns[0]
                let state = ADBDevice.State(rawValue: columns[1]) ?? .unknown
                var metadata: [String: String] = [:]

                for token in columns.dropFirst(2) {
                    guard let separator = token.firstIndex(of: ":") else { continue }
                    let key = String(token[..<separator])
                    let value = String(token[token.index(after: separator)...])
                    metadata[key] = value
                }

                return ADBDevice(
                    serial: serial,
                    state: state,
                    product: metadata["product"],
                    model: metadata["model"]?.replacingOccurrences(of: "_", with: " "),
                    transportID: metadata["transport_id"]
                )
            }
    }

    static func parseRemoteEntries(_ output: String, basePath: String) -> [RemoteEntry] {
        output
            .split(whereSeparator: \.isNewline)
            .map(String.init)
            .filter { !$0.isEmpty && $0 != "." && $0 != ".." }
            .map { rawName in
                let isDirectory = rawName.hasSuffix("/")
                let name = isDirectory ? String(rawName.dropLast()) : rawName
                let separator = basePath.hasSuffix("/") ? "" : "/"
                return RemoteEntry(
                    name: name,
                    path: "\(basePath)\(separator)\(name)",
                    isDirectory: isDirectory
                )
            }
            .sorted {
                if $0.isDirectory != $1.isDirectory { return $0.isDirectory }
                return $0.name.localizedStandardCompare($1.name) == .orderedAscending
            }
    }
}
