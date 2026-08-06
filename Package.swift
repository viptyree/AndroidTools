// swift-tools-version: 5.9

import PackageDescription

let package = Package(
    name: "AndroidTools",
    platforms: [
        .macOS(.v13)
    ],
    products: [
        .executable(name: "AndroidTools", targets: ["AndroidTools"])
    ],
    targets: [
        .executableTarget(
            name: "AndroidTools",
            path: "Sources/AndroidTools"
        ),
        .testTarget(
            name: "AndroidToolsTests",
            dependencies: ["AndroidTools"],
            path: "Tests/AndroidToolsTests"
        )
    ],
    swiftLanguageVersions: [.v5]
)
