// swift-tools-version:5.9
import PackageDescription

// mpv, FFmpeg and what they need, all under the LGPL. scripts/mpv.sh update changes every url and checksum here, and
// scripts/mpv.sh restore is for the day a url is gone.

// For iPhone and iPad they come in one framework, built by streamyfin/MPVKit.
let phone = Target.binaryTarget(
    name: "MPVKit",
    url: "https://github.com/streamyfin/MPVKit/releases/download/1.1.1-av1/MPVKit.xcframework.zip",
    checksum: "6a377a3dfa45986febf3e1b3032bf735158a036938a9952c1d88a7eb9aecda1d"
)

// That one has nothing for the Mac. These are the same versions, from the project it is made from. LuaJIT is left out, see
// Sources/_MPV/NoLua.c.
let mac: [Target] = [
    .binaryTarget(name: "Libmpv", url: "https://github.com/mpvkit/MPVKit/releases/download/1.1.1/Libmpv.xcframework.zip",
                  checksum: "260b538f948e077afc1516b44ae3a4849651ceb4ee501392c54108b748398305"),
    .binaryTarget(name: "Libavcodec", url: "https://github.com/mpvkit/MPVKit/releases/download/1.1.1/Libavcodec.xcframework.zip",
                  checksum: "e597b100ea857e45dacad62672009a6370b0964ce1c39d0af79863708934b985"),
    .binaryTarget(name: "Libavdevice", url: "https://github.com/mpvkit/MPVKit/releases/download/1.1.1/Libavdevice.xcframework.zip",
                  checksum: "dacf84b1f6f7254ed73913b7d5db6f4ee6bfae3a8f6b0c49480cd76db47749eb"),
    .binaryTarget(name: "Libavfilter", url: "https://github.com/mpvkit/MPVKit/releases/download/1.1.1/Libavfilter.xcframework.zip",
                  checksum: "aebc37aa113344c4f153614e6f54ca605343b936f56dde4caaa4179be21a5091"),
    .binaryTarget(name: "Libavformat", url: "https://github.com/mpvkit/MPVKit/releases/download/1.1.1/Libavformat.xcframework.zip",
                  checksum: "1cfb7753d4b22a6e16ad25e575a3ad1d6c8198bd853d5b91e41e356bd35551f9"),
    .binaryTarget(name: "Libavutil", url: "https://github.com/mpvkit/MPVKit/releases/download/1.1.1/Libavutil.xcframework.zip",
                  checksum: "116a9a04bd6b5ff806bf81bfbf9522d9574a22fe734f79b9091afc1ae3c41e36"),
    .binaryTarget(name: "Libswresample", url: "https://github.com/mpvkit/MPVKit/releases/download/1.1.1/Libswresample.xcframework.zip",
                  checksum: "5bce241b231e006c31abb3023082b7b7474f8201bb126dfa93fc929ddf3aaef4"),
    .binaryTarget(name: "Libswscale", url: "https://github.com/mpvkit/MPVKit/releases/download/1.1.1/Libswscale.xcframework.zip",
                  checksum: "d81d4604a1020d4748e348d5316b4ab94efa04dced90a20fdd82a31ec99cd197"),
    .binaryTarget(name: "Libass", url: "https://github.com/mpvkit/libass-build/releases/download/0.17.5/Libass.xcframework.zip",
                  checksum: "3f4c576d2818ceb4544aa2a20e1f55846511c5e706fd19adc3ea9fd842270498"),
    .binaryTarget(name: "Libfreetype", url: "https://github.com/mpvkit/libass-build/releases/download/0.17.5/Libfreetype.xcframework.zip",
                  checksum: "496ca62488530e14b1e4624d20ee2b237c0bd675cd70c19da578a5768302d02d"),
    .binaryTarget(name: "Libfribidi", url: "https://github.com/mpvkit/libass-build/releases/download/0.17.5/Libfribidi.xcframework.zip",
                  checksum: "bc15e097b892f2f90424e4a27ba287070cc2f98a74a4da10e6d2481d15cf5ff9"),
    .binaryTarget(name: "Libharfbuzz", url: "https://github.com/mpvkit/libass-build/releases/download/0.17.5/Libharfbuzz.xcframework.zip",
                  checksum: "aa8e0b9ca0387dac74e3e93c86e34d11982bb013b28022d0e6966a8427a35b2e"),
    .binaryTarget(name: "Libunibreak", url: "https://github.com/mpvkit/libass-build/releases/download/0.17.5/Libunibreak.xcframework.zip",
                  checksum: "940d9833cf4477d0a260d9f2b4066125bc0ff7bbc111ac3c90e774765b77a559"),
    .binaryTarget(name: "Libplacebo", url: "https://github.com/mpvkit/libplacebo-build/releases/download/7.387.0/Libplacebo.xcframework.zip",
                  checksum: "91ac15e77a4c26e69234c0f5e6c727a900c157fdcb62504eb8ec2f800dde627f"),
    .binaryTarget(name: "Libshaderc_combined", url: "https://github.com/mpvkit/libshaderc-build/releases/download/2025.5.0/Libshaderc_combined.xcframework.zip",
                  checksum: "758047b615708575b580eb960a2d083f760a29dc462d6eaa360416c946ce433b"),
    .binaryTarget(name: "MoltenVK", url: "https://github.com/mpvkit/moltenvk-build/releases/download/1.4.2/MoltenVK.xcframework.zip",
                  checksum: "aee189c54ad7c62bf734a3dc51eb4cfad5685d1d63b0ec519ecd1b437c332418"),
    .binaryTarget(name: "lcms2", url: "https://github.com/mpvkit/lcms2-build/releases/download/2.17.0/lcms2.xcframework.zip",
                  checksum: "dc0dce0606f6ab6841a8ec5a6bd4448e2f3ef00661a050460f806c9393dc6982"),
    .binaryTarget(name: "Libdovi", url: "https://github.com/mpvkit/libdovi-build/releases/download/3.3.2/Libdovi.xcframework.zip",
                  checksum: "e693e239808350868e79c5448ef9f02e2716bc822dd8632a41a368a1eae5ca7d"),
    .binaryTarget(name: "Libdav1d", url: "https://github.com/mpvkit/libdav1d-build/releases/download/1.5.3/Libdav1d.xcframework.zip",
                  checksum: "d1a32ae6a1f0193e9f05c44c9176844af7f6d2a58cb33843f6f1b8dfd9224083"),
    .binaryTarget(name: "Libuavs3d", url: "https://github.com/mpvkit/libuavs3d-build/releases/download/1.2.1-fix/Libuavs3d.xcframework.zip",
                  checksum: "bd5256081486d16c51c868d755bf70266c424b54c895269580de44ec6707f789"),
    .binaryTarget(name: "Libuchardet", url: "https://github.com/mpvkit/libuchardet-build/releases/download/0.0.8/Libuchardet.xcframework.zip",
                  checksum: "ea4f548a230a755e059144657cc9e2ff563c1cdeae03974c38f8b6e1a40303fb"),
    .binaryTarget(name: "Libbluray", url: "https://github.com/mpvkit/libbluray-build/releases/download/1.4.0/Libbluray.xcframework.zip",
                  checksum: "bc037d34e2b0b5ab7f202fb371f5fb298136cc66fdf406c2172185d06f53f18d"),
    .binaryTarget(name: "gnutls", url: "https://github.com/mpvkit/gnutls-build/releases/download/3.8.11/gnutls.xcframework.zip",
                  checksum: "3dbec5809339189bf9679e218c6cff387ebf8fb72745927835afc2678f5c9f4d"),
    .binaryTarget(name: "nettle", url: "https://github.com/mpvkit/gnutls-build/releases/download/3.8.11/nettle.xcframework.zip",
                  checksum: "0fdf3ebf8bd7b8bc8eee837cf27261cb4c52ae520b6576a2f468656aa1691e02"),
    .binaryTarget(name: "hogweed", url: "https://github.com/mpvkit/gnutls-build/releases/download/3.8.11/hogweed.xcframework.zip",
                  checksum: "25727c9fa67287fa0a4f4722f88bb8be669b23cd7e837e2d00870eb8a25d3f27"),
    .binaryTarget(name: "gmp", url: "https://github.com/mpvkit/gnutls-build/releases/download/3.8.11/gmp.xcframework.zip",
                  checksum: "ad33c7a08f4cdcb9924c8f0e6d9a054dad33d7794b97667bf8b6fb2b236ae585"),
]

func frameworks(_ names: String, on platforms: [Platform]? = nil) -> [LinkerSetting] {
    names.split(separator: " ").map { .linkedFramework(String($0), platforms.map { .when(platforms: $0) }) }
}

let package = Package(
    name: "MPV",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [.library(name: "MPV", targets: ["_MPV", "SPIRVCross"])],
    targets: [
        .target(
            name: "_MPV",
            dependencies: [.target(name: phone.name, condition: .when(platforms: [.iOS]))]
                + mac.map { .target(name: $0.name, condition: .when(platforms: [.macOS])) },
            path: "Sources/_MPV",
            linkerSettings: frameworks("Accelerate AVFoundation AudioToolbox CoreAudio CoreFoundation CoreGraphics CoreImage CoreMedia "
                                       + "CoreText CoreVideo Foundation IOSurface Metal QuartzCore Security VideoToolbox")
                + frameworks("OpenGLES UIKit", on: [.iOS])
                + frameworks("AppKit AudioUnit Carbon Cocoa CoreServices DiskArbitration IOKit MediaPlayer OpenGL", on: [.macOS])
                + ["bz2", "c++", "expat", "iconv", "resolv", "xml2", "z"].map { .linkedLibrary($0) }
        ),
        // Writes shaders for Metal, for those that viewers add themselves. MoltenVK has the same inside, but keeps it to itself.
        // From https://github.com/KhronosGroup/SPIRV-Cross at 41c2648c7d1d45b9c97922af2f6ad75e26802c29, Apache 2.0.
        .target(
            name: "SPIRVCross",
            path: "Sources/SPIRVCross",
            cxxSettings: [.define("SPIRV_CROSS_C_API_MSL", to: "1"), .define("SPIRV_CROSS_C_API_GLSL", to: "1"), .unsafeFlags(["-w"])]
        ),
        phone,
    ] + mac,
    cxxLanguageStandard: .cxx17
)
