import CoreVideo
import Metal
import Testing
@testable import PPlay

/// A film can be closed while the graphics chip still draws one of its pictures.
struct FrameTexturesTests {
    private let device: MTLDevice

    init() throws { device = try #require(MTLCreateSystemDefaultDevice()) }

    private func picture() throws -> CVPixelBuffer {
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, 64, 36, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                            [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        return try #require(made)
    }

    @Test func aTextureKeepsWhatItCameFrom() async throws {
        weak var left: PPFrameTextures?
        let held = NSMutableArray()
        try autoreleasepool {
            let textures = try #require(PPFrameTextures(device: device)), frame = try picture()
            left = textures
            let light = try #require(textures.texture(of: frame, plane: 0, format: .r8Unorm, usage: .shaderRead, keep: held))
            let colour = try #require(textures.texture(of: frame, plane: 1, format: .rg8Unorm, usage: .shaderRead, keep: held))
            #expect(light.width == 64 && light.height == 36 && colour.width == 32 && colour.height == 18)
        }
        #expect(held.count == 2 && left != nil, "it went before its textures did")
        // The graphics chip answers on a thread of its own.
        nonisolated(unsafe) let last = held
        await Task.detached { autoreleasepool { last.removeAllObjects() } }.value
        #expect(left == nil)
    }

    /// One thread gives back while another asks for more.
    @Test func manyAtOnce() async throws {
        nonisolated(unsafe) let textures = try #require(PPFrameTextures(device: device))
        let frames = try (0..<4).map { _ in try picture() }
        nonisolated(unsafe) let all = frames
        let made = await withTaskGroup(of: Int.self) { group in
            for one in all.indices {
                group.addTask {
                    (0..<400).reduce(0) { count, _ in
                        autoreleasepool {
                            let held = NSMutableArray()
                            return count + (textures.texture(of: all[one], plane: 0, format: .r8Unorm, usage: .shaderRead, keep: held) == nil ? 0 : 1)
                        }
                    }
                }
            }
            return await group.reduce(0, +)
        }
        #expect(made == 1600)
    }
}
