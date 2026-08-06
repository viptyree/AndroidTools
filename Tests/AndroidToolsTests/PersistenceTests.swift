import Foundation
import XCTest
@testable import AndroidTools

final class PersistenceTests: XCTestCase {
    @MainActor
    func testSelectedDeviceRestoresFromUserDefaults() {
        let suiteName = "AndroidToolsTests.Persistence.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suiteName)!
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let firstState = AppState(defaults: defaults)
        firstState.selectedDeviceSerial = "192.168.1.20:40211"

        XCTAssertEqual(
            defaults.string(forKey: PreferenceKeys.selectedDeviceSerial),
            "192.168.1.20:40211"
        )

        let restoredState = AppState(defaults: defaults)
        XCTAssertEqual(restoredState.selectedDeviceSerial, "192.168.1.20:40211")
    }

    func testStoredPathListRoundTrip() {
        let original = [
            URL(fileURLWithPath: "/Users/test/One File.txt"),
            URL(fileURLWithPath: "/Users/test/应用.apk")
        ]

        let encoded = StoredPathList.encode(original)
        let restored = StoredPathList.urls(from: encoded)

        XCTAssertEqual(restored.map(\.path), original.map(\.path))
    }

    func testInvalidStoredPathListFallsBackToEmpty() {
        XCTAssertEqual(StoredPathList.urls(from: "not-json"), [])
    }
}
