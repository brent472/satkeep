// swift-tools-version: 5.9
import PackageDescription

// The Swift side of satkeep-mobile. `build.sh` beside this folder makes the
// parts that aren't committed: the library (build/), the Swift that calls it
// (Sources/SatkeepMobile/Generated/) and the copy of the reference file
// (Sources/SatkeepMobile/Resources/).
let package = Package(
    name: "SatkeepMobile",
    // iOS 16.4 is what the app's Expo version needs. macOS is for the tests.
    platforms: [.iOS("16.4"), .macOS(.v13)],
    products: [.library(name: "SatkeepMobile", targets: ["SatkeepMobile"])],
    targets: [
        .binaryTarget(name: "satkeep_mobileFFI", path: "build/SatkeepMobileFFI.xcframework"),
        .target(
            name: "SatkeepMobile",
            dependencies: ["satkeep_mobileFFI"],
            resources: [.copy("Resources/savings-addresses.json")]
        ),
        .testTarget(name: "SatkeepMobileTests", dependencies: ["SatkeepMobile"]),
    ]
)
