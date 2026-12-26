import CoreVideo
import Foundation
import Metal
import Testing
@testable import PPlay

/// Draws with the shaders on a real graphics chip, as they are over Apple's player.
@Suite(.serialized) final class ShaderDrawTests {
    private let device: MTLDevice
    private let queue: MTLCommandQueue
    private let folder = FileManager.default.temporaryDirectory.appending(path: "shaders-\(UUID().uuidString)", directoryHint: .isDirectory)
    private let before = SMPVMetalGraph.shaderDirectory

    init() throws {
        device = try #require(MTLCreateSystemDefaultDevice())
        queue = try #require(device.makeCommandQueue())
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    deinit {
        SMPVMetalGraph.shaderDirectory = before
        try? FileManager.default.removeItem(at: folder)
    }

    private func texture(_ format: MTLPixelFormat, _ width: Int, _ height: Int) throws -> MTLTexture {
        let about = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: format, width: width, height: height, mipmapped: false)
        about.usage = [.shaderRead, .shaderWrite, .renderTarget]
        about.storageMode = .shared
        return try #require(device.makeTexture(descriptor: about))
    }

    /// A film of 64 by 36 with a slope in it, drawn larger. The answer is red, green and blue of each dot.
    private func draw(_ names: [String], to width: Int = 160, _ height: Int = 90) throws -> [Float16] {
        let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
        try #require(graph.prepare(names), Comment(rawValue: "\(names): \(graph.failure ?? "")"))
        let luma = try texture(.r8Unorm, 64, 36), chroma = try texture(.rg8Unorm, 32, 18), shown = try texture(.rgba16Float, width, height)
        let light: [UInt8] = (0..<64 * 36).map { (at: Int) -> UInt8 in UInt8(60 + at % 64 * 2 + at / 64 % 2 * 6) }
        luma.replace(region: MTLRegionMake2D(0, 0, 64, 36), mipmapLevel: 0, withBytes: light, bytesPerRow: 64)
        chroma.replace(region: MTLRegionMake2D(0, 0, 32, 18), mipmapLevel: 0, withBytes: [UInt8](repeating: 128, count: 32 * 18 * 2), bytesPerRow: 64)
        var buffer: CVPixelBuffer?
        CVPixelBufferCreate(nil, 64, 36, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, nil, &buffer)
        let commands = try #require(queue.makeCommandBuffer())
        #expect(graph.encodeVideo(luma, chroma: chroma, as: SMPVVideoOf(try #require(buffer)), to: shown, command: commands), Comment(rawValue: "\(names): \(graph.failure ?? "")"))
        commands.commit()
        commands.waitUntilCompleted()
        #expect(commands.error == nil, "\(names)")
        var dots = [Float16](repeating: 0, count: width * height * 4)
        shown.getBytes(&dots, bytesPerRow: width * 8, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        return dots
    }

    private func apart(_ one: [Float16], _ other: [Float16]) -> Float {
        zip(one, other).reduce(0) { $0 + abs(Float($1.0) - Float($1.1)) } / Float(max(1, one.count))
    }

    private func own(_ text: String, _ name: String = "own.glsl") throws -> String {
        try text.write(to: folder.appending(path: name), atomically: true, encoding: .utf8)
        SMPVMetalGraph.shaderDirectory = folder.path(percentEncoded: false)
        return name
    }

    @Test func plainSizingKeepsTheFilm() throws {
        let dots = try draw([])
        #expect(dots.allSatisfy({ $0.isFinite }))
        // Video range: 60 to 192 of 255.
        #expect(abs(Float(dots[160 * 45 * 4]) - (60 - 16) / 219) < 0.06 && abs(Float(dots[(160 * 46 - 1) * 4]) - (192 - 16) / 219) < 0.06)
    }

    @Test(arguments: ["FSRCNNX_x2_16-0-4-1.glsl", "ravu-zoom-ar-r3.glsl", "CuNNy-4x16-DS.glsl", "SSimSuperRes.glsl", "Anime4K_Restore_CNN_M.glsl"])
    func theAppsOwnDraw(name: String) throws {
        let dots = try draw([name]), plain = try draw([])
        #expect(dots.allSatisfy({ $0.isFinite }))
        #expect(apart(dots, plain) > 0.0001 && apart(dots, plain) < 0.05)
    }

    @Test func theViewersOwnIsTranslated() throws {
        let plain = try draw([])
        let half = try own("""
        //!PARAM amount
        //!TYPE float
        //!MINIMUM 0
        //!MAXIMUM 1
        0.5

        //!HOOK MAIN
        //!BIND HOOKED
        //!DESC darker
        vec4 hook() { vec4 c = HOOKED_texOff(vec2(0.0)); return vec4(c.rgb * amount, c.a); }
        """)
        let dots = try draw([half])
        #expect(zip(dots, plain).enumerated().allSatisfy { $0.offset % 4 == 3 || abs(Float($0.element.0) - Float($0.element.1) / 2) < 0.02 })
        // Changed, it is another shader.
        #expect(apart(try draw([try own("//!HOOK MAIN\n//!BIND HOOKED\n//!DESC same\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n")]), plain) < 0.003)
    }

    /// What goes to light or to where sizing is gentle has to come back as it was.
    @Test(arguments: ["LUMA", "CHROMA", "MAIN", "LINEAR", "SIGMOID", "PREKERNEL", "POSTKERNEL", "SCALED", "OUTPUT"])
    func everyPlaceIsThere(hook: String) throws {
        let same = try own("//!HOOK \(hook)\n//!BIND HOOKED\n//!DESC \(hook)\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n", "\(hook).glsl")
        #expect(apart(try draw([same]), try draw([])) < 0.003)
    }

    @Test func aBrokenOneSaysSo() throws {
        let broken = try own("//!HOOK MAIN\n//!BIND HOOKED\n//!DESC no\nvec4 hook() { return nothing; }\n")
        let path = folder.appending(path: broken).path(percentEncoded: false)
        #expect(SMPVMetalGraph.problem(with: path, directory: SMPVEnhancedHDR.directory(), needsMPV: nil) != nil)
        #expect(try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory())).prepare([broken]) == false)
    }

    // MARK: Anime4K on the neural engine

    /// Only where nothing changes the picture before it is restored.
    @Test func findsWhatTheNeuralEngineCanDoOfAnime4K() {
        func engine(_ names: [String]) -> String? { SMPVFrameStage.engine(for: names)?.replacingOccurrences(of: "Neural engine ", with: "") }
        #expect(engine(ShaderSet.anime4K(size: 3)) == "Anime4K_Restore_CNN_UL")
        #expect(engine(ShaderSet.anime4K(size: 3, soft: true)) == "Anime4K_Restore_CNN_Soft_UL")
        #expect(engine(ShaderSet.anime4K(size: 2)) == "Anime4K_Restore_CNN_VL")
        #expect(engine([Shaders.betweenPictures] + ShaderSet.anime4K(size: 2, soft: true)) == "Anime4K_Restore_CNN_Soft_VL")
        #expect(engine(["Anime4K_Restore_CNN_UL.glsl"]) == "Anime4K_Restore_CNN_UL")
        // The small ones are quick as they are.
        for names in [ShaderSet.anime4K(size: 1), ShaderSet.anime4K(size: 0), ["Anime4K_Denoise_Bilateral_Mode.glsl"] + ShaderSet.anime4K(size: 3),
                      ["Deband"] + ShaderSet.anime4K(size: 3), ShaderSet.anime4K(size: 3) + ["CfL_Prediction.glsl"], []] {
            #expect(engine(names) == nil, "\(names)")
        }
        #expect(engine(["ArtCNN_C4F16.glsl"]) == "ArtCNN_C4F16")
    }

    /// Flat shapes with lines around them and a little noise, in colour, as in a drawing.
    private func drawing(_ width: Int, _ height: Int) throws -> CVPixelBuffer {
        var made: CVPixelBuffer?
        let about = [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary
        CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, about, &made)
        let frame = try #require(made)
        CVPixelBufferLockBaseAddress(frame, [])
        defer { CVPixelBufferUnlockBaseAddress(frame, []) }
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self)
            let row = CVPixelBufferGetBytesPerRowOfPlane(frame, plane), step = plane + 1
            for y in 0..<height / step {
                for x in 0..<width / step {
                    let wave = sin(Double(x * step) / 23) + cos(Double(y * step) / 17)
                    if plane == 0 {
                        start[y * row + x] = UInt8((abs(wave) < 0.12 ? 30 : wave > 0 ? 180 : 90) + (x * 7 + y * 13) % 5)
                    } else {
                        start[y * row + x * 2] = wave > 0 ? 110 : 150
                        start[y * row + x * 2 + 1] = wave > 0 ? 160 : 115
                    }
                }
            }
        }
        return frame
    }

    private func planes(_ frame: CVPixelBuffer) throws -> (MTLTexture, MTLTexture) {
        CVPixelBufferLockBaseAddress(frame, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(frame, .readOnly) }
        let made = try (0..<2).map { plane in
            let width = CVPixelBufferGetWidthOfPlane(frame, plane), height = CVPixelBufferGetHeightOfPlane(frame, plane)
            let one = try texture(plane == 0 ? .r8Unorm : .rg8Unorm, width, height)
            one.replace(region: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0, withBytes: try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)),
                        bytesPerRow: CVPixelBufferGetBytesPerRowOfPlane(frame, plane))
            return one
        }
        return (made[0], made[1])
    }

    private func draw(_ frame: CVPixelBuffer, _ names: [String], _ larger: SMPVLarger?, waits: Bool = false, to width: Int, _ height: Int) throws -> [Float16] {
        let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
        try #require(graph.prepare(names), Comment(rawValue: graph.failure ?? ""))
        (graph.larger, graph.waitsForLarger) = (larger, waits)
        let (luma, chroma) = try planes(frame), shown = try texture(.rgba16Float, width, height), commands = try #require(queue.makeCommandBuffer())
        #expect(graph.encodeVideo(luma, chroma: chroma, as: SMPVVideoOf(frame), to: shown, command: commands), Comment(rawValue: graph.failure ?? ""))
        commands.commit()
        commands.waitUntilCompleted()
        #expect(commands.error == nil)
        var dots = [Float16](repeating: 0, count: width * height * 4)
        shown.getBytes(&dots, bytesPerRow: width * 8, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        return dots
    }

    /// While the neural engine gets ready only its own network is left out.
    @Test func waitsForTheNeuralEngineWithoutItsNetwork() throws {
        let frame = try drawing(320, 180), set = ShaderSet.anime4K(size: 3)
        let waiting = try draw(frame, set, nil, waits: true, to: 512, 288)
        let without = try draw(frame, set.filter { !$0.contains("Restore_CNN") }, nil, to: 512, 288)
        #expect(waiting == without)
        #expect(apart(waiting, try draw(frame, set, nil, to: 512, 288)) > 0.002)
    }

    /// The picture has to be the one that the shaders draw, only from elsewhere.
    @Test(.enabled(if: SMPVFrameStage.engineSpeed > 0), arguments: [ShaderSet.anime4K(size: 2), ShaderSet.anime4K(size: 2, soft: true), ShaderSet.anime4K(size: 3), ShaderSet.anime4K(size: 3, soft: true)])
    func theNeuralEngineDrawsTheSameAnime4K(set: [String]) async throws {
        let frame = try drawing(640, 360), name = try #require(SMPVFrameStage.engine(for: set))
        var why: NSString?
        let made = SMPVFrameStage(name: name, width: 640, height: 360, bits: 8, device: device, limit: 10_000, reason: &why)
        let stage = try #require(made, Comment(rawValue: "\(why ?? "")"))
        let larger: SMPVLarger? = await withCheckedContinuation { answer in
            DispatchQueue.main.async { stage.enlarge(frame, time: .zero) { answer.resume(returning: $0) } }
        }
        try #require(larger != nil)
        let (width, height) = (1024, 576)
        let there = try draw(frame, set, larger, to: width, height), here = try draw(frame, set, nil, to: width, height)
        let plain = try draw(frame, [], nil, to: width, height)
        // At the very edge of the film the two see something else beyond it.
        var most: Float = 0, sum: Float = 0, count: Float = 0
        for y in 32..<height - 32 {
            for x in 32..<width - 32 {
                for colour in 0..<3 {
                    let at = (y * width + x) * 4 + colour, apart = abs(Float(there[at]) - Float(here[at]))
                    (most, sum, count) = (max(most, apart), sum + apart, count + 1)
                }
            }
        }
        print("PPlay: \(name) is \(sum / count) from the shaders, at most \(most), and took \(stage.milliseconds) ms")
        #expect(sum / count < 0.002 && most < 0.05)
        #expect(apart(here, plain) > sum / count * 5, "it does something")
        // Nothing may be moved at the edge.
        #expect(apart(there, here) < 0.004)
    }

    #if os(macOS)
    /// Building them all takes a while, and it is the same on every device.
    @Test func allThatComeWithTheAppDraw() throws {
        for name in Shaders.all() where !Shaders.isOwn(name) { #expect(try draw([name]).allSatisfy({ $0.isFinite }), "\(name)") }
    }
    #endif
}
