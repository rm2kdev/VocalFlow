// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "VocalFlow",
    platforms: [.macOS(.v15)],
    targets: [
        .target(name: "FlowCore"),
        .executableTarget(name: "VocalFlow", dependencies: ["FlowCore"]),
        .testTarget(name: "FlowCoreTests", dependencies: ["FlowCore"]),
        .testTarget(name: "SessionTests", dependencies: ["VocalFlow", "FlowCore"])
    ],
    swiftLanguageModes: [.v5]
)
