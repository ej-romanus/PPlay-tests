// swift-tools-version:5.9
import PackageDescription

// Sparkle lets the Mac app replace itself with a newer version. iPhones and iPads get nothing of it. A newer one:
// the url and checksum are in https://github.com/sparkle-project/Sparkle/blob/<version>/Package.swift
let package = Package(
    name: "Updates",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [.library(name: "Updates", targets: ["_Updates"])],
    targets: [
        .target(name: "_Updates", dependencies: [.target(name: "Sparkle", condition: .when(platforms: [.macOS]))]),
        .binaryTarget(name: "Sparkle", url: "https://github.com/sparkle-project/Sparkle/releases/download/2.11.1/Sparkle-for-Swift-Package-Manager.zip",
                      checksum: "a2117a9371eae8058cee212525e16c0613b553ab068e66e70642e3b0a3ef9628"),
    ]
)
