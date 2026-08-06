import SwiftUI

struct ADBView: View {
    @EnvironmentObject private var app: AppState
    @AppStorage(PreferenceKeys.pairAddress) private var pairAddress = ""
    @State private var pairCode = ""
    @AppStorage(PreferenceKeys.connectAddress) private var connectAddress = ""

    var body: some View {
        PageScaffold(
            title: "ADB",
            subtitle: "发现设备、管理 ADB Server，并通过无线调试进行配对和连接。"
        ) {
            SectionCard(title: "设备", subtitle: "单设备自动选择；多设备时请选择目标设备") {
                DevicePicker()

                if app.devices.isEmpty {
                    Text("尚未发现设备")
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(app.devices) { device in
                        HStack {
                            Image(systemName: device.isConnected ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                                .foregroundStyle(device.isConnected ? .green : .orange)
                            VStack(alignment: .leading) {
                                Text(device.displayName)
                                Text(device.state.rawValue)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Text(device.transportID.map { "transport \($0)" } ?? "")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            }

            HStack(alignment: .top, spacing: 18) {
                SectionCard(title: "无线配对", subtitle: "使用手机无线调试页面显示的配对地址和配对码") {
                    TextField("例如 192.168.1.20:37123", text: $pairAddress)
                        .textFieldStyle(.roundedBorder)
                    SecureField("六位配对码", text: $pairCode)
                        .textFieldStyle(.roundedBorder)
                    Button {
                        Task { await app.pair(address: pairAddress, code: pairCode) }
                    } label: {
                        Label("Pair", systemImage: "link.badge.plus")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(app.isBusy || pairAddress.isEmpty || pairCode.isEmpty)
                }

                SectionCard(title: "直接连接", subtitle: "输入无线调试连接地址，通常与配对端口不同") {
                    TextField("例如 192.168.1.20:40211", text: $connectAddress)
                        .textFieldStyle(.roundedBorder)
                    HStack {
                        Button {
                            Task { await app.connect(address: connectAddress) }
                        } label: {
                            Label("Connect", systemImage: "wifi")
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(app.isBusy || connectAddress.isEmpty)

                        Button("Disconnect") {
                            Task { await app.disconnect(address: connectAddress.isEmpty ? nil : connectAddress) }
                        }
                        .disabled(app.isBusy)
                    }
                }
            }

            SectionCard(title: "ADB Server", subtitle: "用于修复本地 ADB 服务无响应或设备列表异常") {
                HStack {
                    Button("Start Server") {
                        Task { await app.startADBServer() }
                    }
                    Button("Kill Server") {
                        Task { await app.killADBServer() }
                    }
                    Button("Refresh Devices") {
                        Task { await app.refreshDevices() }
                    }
                }
                .disabled(app.isBusy)
            }

            OperationLogView()
        }
    }
}
