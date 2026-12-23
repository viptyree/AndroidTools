import Combine
import Foundation

@MainActor
final class AppState: ObservableObject {
    @Published var devices: [ADBDevice] = []
    @Published var selectedDeviceSerial: String? {
        didSet {
            if let selectedDeviceSerial, !selectedDeviceSerial.isEmpty {
                defaults.set(selectedDeviceSerial, forKey: PreferenceKeys.selectedDeviceSerial)
            } else {
                defaults.removeObject(forKey: PreferenceKeys.selectedDeviceSerial)
            }
        }
    }
    @Published var remoteEntries: [RemoteEntry] = []
    @Published var remotePath = AndroidRemotePath.sdCardDownload
    @Published var loadedRemotePath: String?
    @Published var logs: [OperationLog] = []
    @Published var isBusy = false
    @Published var presentedError: PresentedError?

    let tools: ToolSettingsStore

    private let defaults: UserDefaults
    private let adbService: ADBService
    private let apkService: APKService
    private let toolInstaller: ToolInstaller

    init(
        runner: any CommandRunning = ProcessRunner(),
        defaults: UserDefaults = .standard
    ) {
        self.defaults = defaults
        tools = ToolSettingsStore(defaults: defaults)
        adbService = ADBService(runner: runner)
        apkService = APKService(runner: runner)
        toolInstaller = ToolInstaller(runner: runner)
        selectedDeviceSerial = defaults.string(forKey: PreferenceKeys.selectedDeviceSerial)
        appendLog(.info, "AndroidTools 已启动")
    }

    var connectedDevices: [ADBDevice] {
        devices.filter(\.isConnected)
    }

    func refreshDevices() async {
        guard let adb = tools.resolvedURL(for: .adb) else {
            devices = []
            selectedDeviceSerial = nil
            report(AndroidToolsError.toolMissing("adb"), title: "无法刷新设备")
            return
        }

        isBusy = true
        defer { isBusy = false }

        do {
            let found = try await adbService.devices(adb: adb)
            devices = found
            let connected = found.filter(\.isConnected)

            if connected.count == 1 {
                selectedDeviceSerial = connected[0].serial
            } else if let selectedDeviceSerial,
                      !connected.contains(where: { $0.serial == selectedDeviceSerial }) {
                self.selectedDeviceSerial = nil
            }

            appendLog(.success, "已刷新设备：\(connected.count) 台可用，\(found.count) 台已发现")
        } catch {
            report(error, title: "刷新设备失败")
        }
    }

    func pair(address: String, code: String) async {
        let succeeded = await perform("无线配对") {
            let adb = try self.requireTool(.adb)
            return try await self.adbService.pair(adb: adb, address: address, code: code)
        }
        if succeeded { await refreshDevices() }
    }

    func connect(address: String) async {
        let succeeded = await perform("连接设备") {
            let adb = try self.requireTool(.adb)
            return try await self.adbService.connect(adb: adb, address: address)
        }
        if succeeded { await refreshDevices() }
    }

    func disconnect(address: String?) async {
        let succeeded = await perform("断开设备") {
            let adb = try self.requireTool(.adb)
            return try await self.adbService.disconnect(adb: adb, address: address)
        }
        if succeeded { await refreshDevices() }
    }

    func startADBServer() async {
        _ = await perform("启动 ADB Server") {
            let adb = try self.requireTool(.adb)
            return try await self.adbService.startServer(adb: adb)
        }
    }

    func killADBServer() async {
        let succeeded = await perform("停止 ADB Server") {
            let adb = try self.requireTool(.adb)
            return try await self.adbService.killServer(adb: adb)
        }
        if succeeded {
            devices = []
            selectedDeviceSerial = nil
        }
    }

    func browseRemote(path: String) async {
        isBusy = true
        loadedRemotePath = nil
        remoteEntries = []
        defer { isBusy = false }

        do {
            let adb = try requireTool(.adb)
            let device = try selectedDevice()
            let entries = try await adbService.listDirectory(adb: adb, serial: device.serial, path: path)
            remotePath = normalizedRemotePath(path)
            remoteEntries = entries
            loadedRemotePath = remotePath
            appendLog(.success, "已读取 \(remotePath)：\(entries.count) 项")
        } catch {
            report(error, title: "读取手机目录失败")
        }
    }

    func push(localURLs: [URL], remoteDirectory: String) async {
        let succeeded = await perform("推送文件") {
            let adb = try self.requireTool(.adb)
            let device = try self.selectedDevice()
            return try await self.adbService.push(
                adb: adb,
                serial: device.serial,
                localURLs: localURLs,
                remoteDirectory: remoteDirectory
            )
        }
        if succeeded {
            await browseRemote(path: remoteDirectory)
        }
    }

    func pull(remotePaths: [String], destination: URL) async {
        _ = await perform("拉取文件") {
            let adb = try self.requireTool(.adb)
            let device = try self.selectedDevice()
            return try await self.adbService.pull(
                adb: adb,
                serial: device.serial,
                remotePaths: remotePaths,
                destination: destination
            )
        }
    }

    func installAPK(_ apk: URL) async {
        _ = await perform("安装 APK") {
            let adb = try self.requireTool(.adb)
            let device = try self.selectedDevice()
            return try await self.adbService.install(adb: adb, serial: device.serial, apk: apk)
        }
    }

    func captureScreenshot(to outputURL: URL) async {
        _ = await perform("截取屏幕") {
            let adb = try self.requireTool(.adb)
            let device = try self.selectedDevice()
            let data = try await self.adbService.captureScreenshot(adb: adb, serial: device.serial)
            try data.write(to: outputURL, options: .atomic)
            return "截图已保存：\(outputURL.path)"
        }
    }

    func pullLatestScreenshots(remoteDirectory: String, count: Int, destination: URL) async {
        _ = await perform("拉取最新截图") {
            let adb = try self.requireTool(.adb)
            let device = try self.selectedDevice()
            let paths = try await self.adbService.latestScreenshotPaths(
                adb: adb,
                serial: device.serial,
                directory: remoteDirectory,
                count: count
            )
            guard !paths.isEmpty else {
                throw AndroidToolsError.invalidInput("手机截图目录中没有可拉取的文件。")
            }
            return try await self.adbService.pull(
                adb: adb,
                serial: device.serial,
                remotePaths: paths,
                destination: destination
            )
        }
    }

    func decompile(apk: URL, outputDirectory: URL) async {
        _ = await perform("反编译 APK") {
            let jadx = try self.requireTool(.jadx)
            return try await self.apkService.decompile(jadx: jadx, apk: apk, outputDirectory: outputDirectory)
        }
    }

    func rebuild(projectDirectory: URL, outputAPK: URL) async {
        _ = await perform("重建 APK") {
            let apktool = try self.requireTool(.apktool)
            return try await self.apkService.rebuild(
                apktool: apktool,
                projectDirectory: projectDirectory,
                outputAPK: outputAPK
            )
        }
    }

    func installTool(_ kind: ToolKind) async {
        _ = await perform("安装 \(kind.displayName)") {
            guard let brew = self.tools.homebrewURL() else {
                throw AndroidToolsError.homebrewMissing
            }
            return try await self.toolInstaller.install(kind: kind, brew: brew)
        }
        tools.refresh()
    }

    func clearLogs() {
        logs.removeAll()
    }

    private func selectedDevice() throws -> ADBDevice {
        try DeviceResolver.resolve(from: devices, selectedSerial: selectedDeviceSerial)
    }

    private func requireTool(_ kind: ToolKind) throws -> URL {
        guard let url = tools.resolvedURL(for: kind) else {
            throw AndroidToolsError.toolMissing(kind.executableName)
        }
        return url
    }

    @discardableResult
    private func perform(_ title: String, operation: () async throws -> String) async -> Bool {
        isBusy = true
        appendLog(.info, "开始：\(title)")
        defer { isBusy = false }

        do {
            let output = try await operation()
            appendLog(.success, "\(title)完成\n\(limited(output))")
            return true
        } catch {
            report(error, title: "\(title)失败")
            return false
        }
    }

    private func report(_ error: Error, title: String) {
        let message = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
        appendLog(.error, "\(title)：\(message)")
        presentedError = PresentedError(title: title, message: message)
    }

    private func appendLog(_ level: OperationLog.Level, _ message: String) {
        logs.append(OperationLog(date: Date(), level: level, message: message))
        if logs.count > 200 {
            logs.removeFirst(logs.count - 200)
        }
    }

    private func limited(_ text: String) -> String {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.count > 4_000 else { return trimmed }
        return String(trimmed.prefix(4_000)) + "\n…输出已截断"
    }

    private func normalizedRemotePath(_ path: String) -> String {
        AndroidRemotePath.normalized(path)
    }
}
