// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "ShowTimerMac",
    platforms: [
        .macOS(.v14)
    ],
    dependencies: [
        .package(path: "../Packages/ShowTimerShared"),
        .package(path: "../Packages/ShowTimerCoreKit")
    ],
    targets: [
        .executableTarget(
            name: "ShowTimerMac",
            dependencies: [
                .product(name: "ShowTimerShared", package: "ShowTimerShared"),
                .product(name: "ShowTimerCoreKit", package: "ShowTimerCoreKit")
            ],
            path: "Sources/ShowTimerMac"
        )
    ]
)
