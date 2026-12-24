// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "ShowTimerShared",
    platforms: [
        .macOS(.v14),
        .iOS(.v17)
    ],
    products: [
        .library(
            name: "ShowTimerShared",
            targets: ["ShowTimerShared"]
        )
    ],
    dependencies: [],
    targets: [
        .target(
            name: "ShowTimerShared",
            path: "Sources/ShowTimerShared"
        ),
        .testTarget(
            name: "ShowTimerSharedTests",
            dependencies: ["ShowTimerShared"],
            path: "Tests/ShowTimerSharedTests"
        )
    ]
)
