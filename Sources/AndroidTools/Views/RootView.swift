import SwiftUI

struct RootView: View {
    enum AppTab: String, Hashable {
        case apk
        case adb
        case transfer
        case screenshots
        case settings
    }

    @EnvironmentObject private var app: AppState
    @AppStorage(PreferenceKeys.selectedTab) private var selectedTabRaw = AppTab.adb.rawValue

    private var selectedTab: Binding<AppTab> {
        Binding(
            get: { AppTab(rawValue: selectedTabRaw) ?? .adb },
            set: { selectedTabRaw = $0.rawValue }
        )
    }

    var body: some View {
        ZStack {
            TabView(selection: selectedTab) {
                APKView()
                    .tabItem { Label("APK", systemImage: "shippingbox") }
                    .tag(AppTab.apk)

                ADBView()
                    .tabItem { Label("ADB", systemImage: "cable.connector") }
                    .tag(AppTab.adb)

                FileTransferView()
                    .tabItem { Label("File Transfer", systemImage: "arrow.left.arrow.right") }
                    .tag(AppTab.transfer)

                ScreenshotsView()
                    .tabItem { Label("Screenshots", systemImage: "camera.viewfinder") }
                    .tag(AppTab.screenshots)

                SettingsView()
                    .tabItem { Label("Settings", systemImage: "gearshape") }
                    .tag(AppTab.settings)
            }

            if app.isBusy {
                VStack(spacing: 10) {
                    ProgressView()
                    Text("正在执行…")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(18)
                .background(.thickMaterial, in: RoundedRectangle(cornerRadius: 12))
                .shadow(radius: 12)
            }
        }
        .padding(8)
        .sheet(item: $app.presentedError) { error in
            VStack(alignment: .leading, spacing: 16) {
                Text(error.title).font(.headline)
                ScrollView {
                    Text(error.message)
                        .font(.system(.body, design: .monospaced))
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                HStack {
                    Button("复制详情") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(error.message, forType: .string)
                    }
                    Spacer()
                    Button("好") { app.presentedError = nil }
                        .keyboardShortcut(.defaultAction)
                        .keyboardShortcut(.cancelAction)
                }
            }
            .padding(24)
            .frame(width: 640, height: 420)
        }
    }
}

struct PageScaffold<Content: View>: View {
    let title: String
    let subtitle: String
    @ViewBuilder let content: Content

    init(title: String, subtitle: String, @ViewBuilder content: () -> Content) {
        self.title = title
        self.subtitle = subtitle
        self.content = content()
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VStack(alignment: .leading, spacing: 5) {
                    Text(title)
                        .font(.largeTitle.bold())
                    Text(subtitle)
                        .foregroundStyle(.secondary)
                }
                content
            }
            .padding(22)
            .frame(maxWidth: 1100, alignment: .leading)
        }
    }
}
