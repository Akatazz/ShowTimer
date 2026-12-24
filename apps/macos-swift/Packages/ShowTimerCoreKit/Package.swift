// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "ShowTimerCoreKit",
    platforms: [
        .macOS(.v14),
        .iOS(.v17)
    ],
    products: [
        .library(
            name: "ShowTimerCoreKit",
            targets: ["ShowTimerCoreKit"]
        )
    ],
    targets: [
        .binaryTarget(
            name: "ShowTimerCoreFFI",
            path: "ShowTimerCore.xcframework"
        ),
        .target(
            name: "ShowTimerCoreKit",
            dependencies: ["ShowTimerCoreFFI"],
            path: "Sources/ShowTimerCoreKit"
        )
    ]
)
