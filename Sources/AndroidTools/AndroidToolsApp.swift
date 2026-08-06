import SwiftUI

@main
struct AndroidToolsApp: App {
    @StateObject private var appState = AppState()

    var body: some Scene {
        WindowGroup("AndroidTools") {
            RootView()
                .environmentObject(appState)
                .frame(minWidth: 980, minHeight: 700)
                .task {
                    if appState.tools.resolvedURL(for: .adb) != nil {
                        await appState.refreshDevices()
                    }
                }
        }
        .windowStyle(.titleBar)
        .commands {
            CommandGroup(after: .appInfo) {
                Button("刷新设备") {
                    Task { await appState.refreshDevices() }
                }
                .keyboardShortcut("r", modifiers: [.command])
            }
        }
    }
}
