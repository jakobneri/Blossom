// swift-tools-version: 6.0
import PackageDescription

// Native macOS client for Blossom (Spec §15, ADR 0016). Builds with the Command Line Tools
// alone (`swift build`); `scripts/build-app.sh` wraps the binary into Blossom.app.
let package = Package(
    name: "Blossom",
    defaultLocalization: "en",
    platforms: [.macOS(.v14)],
    targets: [
        .executableTarget(
            name: "Blossom",
            path: "Sources/Blossom"
        ),
        .testTarget(
            name: "BlossomTests",
            dependencies: ["Blossom"],
            path: "Tests/BlossomTests"
        ),
    ]
)
