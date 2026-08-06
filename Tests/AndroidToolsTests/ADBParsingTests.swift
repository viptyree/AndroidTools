import XCTest
@testable import AndroidTools

final class ADBParsingTests: XCTestCase {
    func testParsesConnectedAndUnauthorizedDevices() {
        let output = """
        List of devices attached
        emulator-5554 device product:sdk_gphone64_x86_64 model:sdk_gphone64_x86_64 transport_id:1
        192.168.1.20:40211 unauthorized transport_id:2
        """

        let devices = ADBOutputParser.parseDevices(output)

        XCTAssertEqual(devices.count, 2)
        XCTAssertEqual(devices[0].serial, "emulator-5554")
        XCTAssertEqual(devices[0].state, .device)
        XCTAssertEqual(devices[0].model, "sdk gphone64 x86 64")
        XCTAssertEqual(devices[1].state, .unauthorized)
    }

    func testSingleConnectedDeviceIsResolvedAutomatically() throws {
        let devices = [
            ADBDevice(serial: "offline", state: .offline, product: nil, model: nil, transportID: nil),
            ADBDevice(serial: "phone", state: .device, product: nil, model: "Pixel", transportID: "1")
        ]

        let resolved = try DeviceResolver.resolve(from: devices, selectedSerial: nil)

        XCTAssertEqual(resolved.serial, "phone")
    }

    func testMultipleConnectedDevicesRequireSelection() {
        let devices = [
            ADBDevice(serial: "one", state: .device, product: nil, model: nil, transportID: nil),
            ADBDevice(serial: "two", state: .device, product: nil, model: nil, transportID: nil)
        ]

        XCTAssertThrowsError(try DeviceResolver.resolve(from: devices, selectedSerial: nil)) { error in
            guard case AndroidToolsError.multipleDevicesRequireSelection = error else {
                return XCTFail("Unexpected error: \(error)")
            }
        }
    }

    func testRemoteEntriesPutDirectoriesFirst() {
        let output = """
        photo.png
        Folder/
        app.apk
        """

        let entries = ADBOutputParser.parseRemoteEntries(output, basePath: "/sdcard/Download")

        XCTAssertEqual(entries.map(\.name), ["Folder", "app.apk", "photo.png"])
        XCTAssertTrue(entries[0].isDirectory)
        XCTAssertEqual(entries[0].path, "/sdcard/Download/Folder")
    }
}
