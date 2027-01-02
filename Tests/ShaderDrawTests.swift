import AVFoundation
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

    @Test(arguments: ["FSRCNNX_x2_16-0-4-1.glsl", "ravu-zoom-ar-r3.glsl", "CuNNy-4x16-DS.glsl", "SSimSuperRes.glsl", "Anime4K_Restore_CNN_M.glsl",
                      "ArtCNN_C4F16_Film.glsl", "ArtCNN_C4F16_Anime.glsl"])
    func theAppsOwnDraw(name: String) throws {
        let dots = try draw([name]), plain = try draw([])
        #expect(dots.allSatisfy({ $0.isFinite }))
        #expect(apart(dots, plain) > 0.0001 && apart(dots, plain) < 0.05)
    }

    /// scripts/models/film.py writes its weights into three files, and one it was trained on from is still much like it.
    @Test func ownNetworkIsMuchLikeWhereItCameFrom() throws {
        let one = try draw(["ArtCNN_C4F16_Film.glsl"]), other = try draw(["ArtCNN_C4F16.glsl"]), plain = try draw([])
        #expect(apart(one, other) < 0.01 && apart(one, plain) < 0.02, "\(apart(one, other)) and \(apart(one, plain))")
    }

    // MARK: Less noise

    /// Numbers by chance, the same ones each time, spread as noise is.
    private struct Chance {
        var state: UInt64 = 7
        mutating func next() -> Double {
            (0..<12).reduce(-6) { sum, _ in
                state = state &* 6364136223846793005 &+ 1442695040888963407
                return sum + Double(state >> 40) / Double(1 << 24)
            }
        }
    }
    /// A plain wall on the left, and stripes three dots wide on the right, 512 by 288, with noise as strong as `noise`, of all from 0 to 1.
    private func wall(noise: Double) -> [Double] {
        var chance = Chance()
        return (0..<512 * 288).map { (at: Int) -> Double in
            let x = at % 512, base = x < 256 ? 0.4 + Double(at / 512) * 0.0002 : x / 3 % 2 == 0 ? 0.3 : 0.5
            return base + chance.next() * noise
        }
    }
    /// How much the dots of the wall differ from the wall without noise, and those of the stripes from theirs.
    private func left(_ seen: [Double]) -> (wall: Double, stripes: Double) {
        let clean = wall(noise: 0)
        func apart(_ columns: Range<Int>) -> Double {
            var sum = 0.0, count = 0.0
            for y in 16..<272 { for x in columns {
                let d = seen[y * 512 + x] - clean[y * 512 + x]
                (sum, count) = (sum + d * d, count + 1)
            } }
            return (sum / count).squareRoot()
        }
        return (apart(16..<236), apart(276..<496))
    }

    /// In the film's ten bits, on the way to where HDR films are made smaller.
    @Test func noiseComesOffAWallAndStripesStay() throws {
        let quieter = try #require(PPQuieter(device: device))
        func quiet(_ dots: [Double]) throws -> [Double] {
            let light = try texture(.r16Unorm, 512, 288), colour = try texture(.rg16Unorm, 256, 144), copy = try texture(.r16Uint, 512, 288)
            light.replace(region: MTLRegionMake2D(0, 0, 512, 288), mipmapLevel: 0, withBytes: dots.map { UInt16(($0 * 1023).rounded()) << 6 }, bytesPerRow: 1024)
            colour.replace(region: MTLRegionMake2D(0, 0, 256, 144), mipmapLevel: 0, withBytes: [UInt16](repeating: 512 << 6, count: 256 * 144 * 2), bytesPerRow: 1024)
            let commands = try #require(queue.makeCommandBuffer())
            try #require(quieter.quiet(light, colour: colour, on: commands))
            let made = try #require(quieter.light), blit = try #require(commands.makeBlitCommandEncoder())
            blit.copy(from: made, to: copy)
            blit.endEncoding()
            commands.commit()
            commands.waitUntilCompleted()
            #expect(commands.error == nil)
            var seen = [UInt16](repeating: 0, count: 512 * 288)
            copy.getBytes(&seen, bytesPerRow: 1024, from: MTLRegionMake2D(0, 0, 512, 288), mipmapLevel: 0)
            #expect(seen.allSatisfy { $0 & 63 == 0 }, "ten bits, as the film has them")
            return seen.map { Double($0 >> 6) / 1023 }
        }
        for noise in [0.004, 0.008, 0.015] {
            let film = wall(noise: noise), before = left(film), after = left(try quiet(film))
            #expect(after.wall < before.wall * 0.3 && after.stripes < before.stripes * 1.1, "\(noise): \(before) and \(after)")
        }
        // A step of the ten bits is 0.001.
        let clean = left(try quiet(wall(noise: 0)))
        #expect(clean.wall < 0.0008 && clean.stripes < 0.0008, "\(clean)")
    }

    /// The same for ordinary films, which are drawn.
    @Test func noiseComesOffAnOrdinaryFilm() throws {
        let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
        func draw(_ names: [String], _ dots: [Double]) throws -> [Double] {
            try #require(graph.prepare(names), Comment(rawValue: graph.failure ?? ""))
            let luma = try texture(.r8Unorm, 512, 288), chroma = try texture(.rg8Unorm, 256, 144), shown = try texture(.rgba16Float, 512, 288)
            luma.replace(region: MTLRegionMake2D(0, 0, 512, 288), mipmapLevel: 0, withBytes: dots.map { UInt8(($0 * 219 + 16).rounded()) }, bytesPerRow: 512)
            chroma.replace(region: MTLRegionMake2D(0, 0, 256, 144), mipmapLevel: 0, withBytes: [UInt8](repeating: 128, count: 256 * 144 * 2), bytesPerRow: 512)
            var buffer: CVPixelBuffer?
            CVPixelBufferCreate(nil, 512, 288, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, nil, &buffer)
            let commands = try #require(queue.makeCommandBuffer())
            #expect(graph.encodeVideo(luma, chroma: chroma, as: SMPVVideoOf(try #require(buffer)), to: shown, command: commands), Comment(rawValue: graph.failure ?? ""))
            commands.commit()
            commands.waitUntilCompleted()
            #expect(commands.error == nil)
            var seen = [Float16](repeating: 0, count: 512 * 288 * 4)
            shown.getBytes(&seen, bytesPerRow: 4096, from: MTLRegionMake2D(0, 0, 512, 288), mipmapLevel: 0)
            return stride(from: 1, to: seen.count, by: 4).map { Double(seen[$0]) }
        }
        let film = wall(noise: 0.008), before = left(try draw([], film)), after = left(try draw([Shaders.lessNoise], film)), old = left(try draw(["Anime4K_Denoise_Bilateral_Mode.glsl"], film))
        #expect(after.wall < before.wall * 0.3 && after.wall < old.wall * 0.5 && after.stripes < before.stripes * 1.1, "\(before), \(after), \(old) with Anime4K's")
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
        for names in [ShaderSet.anime4K(size: 1), ShaderSet.anime4K(size: 0), ["Anime4K_Denoise_Bilateral_Mode.glsl"] + ShaderSet.anime4K(size: 3), [Shaders.lessNoise] + ShaderSet.anime4K(size: 3),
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

    private func draw(_ frame: CVPixelBuffer, _ names: [String], _ larger: SMPVLarger?, waits: Bool = false, follows: Bool = false, drawn: Bool = false, to width: Int, _ height: Int) throws -> [Float16] {
        let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
        try #require(graph.prepare(names), Comment(rawValue: graph.failure ?? ""))
        (graph.larger, graph.waitsForLarger, graph.follows, graph.drawn) = (larger, waits, follows, drawn)
        let (luma, chroma) = try planes(frame), shown = try texture(.rgba16Float, width, height), commands = try #require(queue.makeCommandBuffer())
        #expect(graph.encodeVideo(luma, chroma: chroma, as: SMPVVideoOf(frame), to: shown, command: commands), Comment(rawValue: graph.failure ?? ""))
        commands.commit()
        commands.waitUntilCompleted()
        #expect(commands.error == nil)
        var dots = [Float16](repeating: 0, count: width * height * 4)
        shown.getBytes(&dots, bytesPerRow: width * 8, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        return dots
    }

    /// The curves as they are written down, worked out dot by dot: Lanczos to enlarge, the fitted waves to reduce (Kaiser's window beyond them), and for colour the same with
    /// its own dots in between, or Catmull-Rom where the film isn't larger than the picture both ways.
    private func byHand(_ frame: CVPixelBuffer, to width: Int, _ height: Int) throws -> [Float] {
        CVPixelBufferLockBaseAddress(frame, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(frame, .readOnly) }
        let film = (CVPixelBufferGetWidth(frame), CVPixelBufferGetHeight(frame))
        func plane(_ plane: Int, _ part: Int) throws -> (Int, Int) -> Double {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self)
            let row = CVPixelBufferGetBytesPerRowOfPlane(frame, plane), step = plane + 1
            return { x, y in Double(start[min(max(y, 0), film.1 / step - 1) * row + min(max(x, 0), film.0 / step - 1) * step + part]) }
        }
        func catmull(_ x: Double) -> Double { x < 1 ? (1.5 * x - 2.5) * x * x + 1 : x < 2 ? ((-0.5 * x + 2.5) * x - 4) * x + 2 : 0 }
        func bessel(_ x: Double) -> Double {
            var sum = 1.0, part = 1.0
            for k in 1..<25 {
                part *= x * x / Double(4 * k * k)
                sum += part
            }
            return sum
        }
        /// As far as six dots of the screen, and never more than twelve of the film.
        func window(_ x: Double, _ far: Double) -> Double {
            let waves = abs(far - 6) < 1e-6 ? [0.08327692, 0.16802312, 0.16470869, 0.16945526, 0.16259465, 0.17328906, 0.08348217, -0.00664444]
                : abs(far - 4) < 1e-6 ? [0.12479903, 0.25575259, 0.24089960, 0.26471258, 0.12201845, -0.01013610, 0.00499391, -0.00188000] : []
            if waves.isEmpty { return kaiser(x, far) }
            return x < far ? waves.enumerated().reduce(0) { $0 + $1.element * cos(.pi * Double($1.offset) * x / far) } : 0
        }
        func kaiser(_ x: Double, _ far: Double) -> Double {
            guard x < far else { return 0 }
            let at = Double.pi * 1.04 * x
            return (at < 1e-4 ? 1 : sin(at) / at) * bessel(4 * (1 - x * x / far / far).squareRoot())
        }
        func lanczos(_ x: Double) -> Double { x < 1e-4 ? 1 : x < 3 ? 3 * sin(.pi * x) * sin(.pi * x / 3) / (.pi * .pi * x * x) : 0 }
        /// One line of dots at another size, held back beside edges.
        func line(_ from: Int, _ to: Int, _ value: (Int) -> Double) -> [Double] {
            if from == to { return (0..<to).map(value) }
            let ratio = Double(to) / Double(from), larger = ratio > 1
            return (0..<to).map { at in
                let centre = (Double(at) + 0.5) / ratio - 0.5, near = Int(floor(centre)), far = min(6, 48 * ratio), reach = larger ? 3 : Int(ceil(far / ratio)) + 1
                var sum = 0.0, total = 0.0
                for i in near - reach...near + reach + 1 {
                    let away = abs(Double(i) - centre), share = larger ? lanczos(away) : window(away * ratio, far)
                    (sum, total) = (sum + share * value(i), total + share)
                }
                let more = larger ? 0 : max(1, Int(ceil(0.5 / ratio))), mixed = sum / total, sides = (Int(floor(centre + 1e-4)) - more...Int(ceil(centre - 1e-4)) + more).map(value)
                let held = larger ? 0.8 : 0.5
                return mixed * (1 - held) + held * min(max(mixed, sides.min()!), sides.max()!)
            }
        }
        let light = try plane(0, 0), blue = try plane(1, 0), red = try plane(1, 1)
        let downW = width < film.0, downH = height < film.1, isSmaller = downW && downH
        let isLarger = width > film.0 && height > film.1, isSig = isLarger && width * 4 >= film.0 * 5 && height * 4 >= film.1 * 5
        /// Brightness gets smaller as light, four dots of the screen to each side. Half of what a bright edge takes away would be a black line beside it, so
        /// nothing gets darker than the darkest of its neighbours.
        func lit(_ from: Int, _ to: Int, _ value: (Int) -> Double) -> [Double] {
            (0..<to).map { at in
                let step = Double(from) / Double(to), centre = (Double(at) + 0.5) * step - 0.5, far = min(4, 48 / step)
                var sum = 0.0, total = 0.0
                for i in Int(ceil(centre - far * step))...Int(floor(centre + far * step)) {
                    let share = kaiser(abs(Double(i) - centre) / step, far)
                    (sum, total) = (sum + share * value(i), total + share)
                }
                let half = max(1, Int(ceil(0.5 * step))), mixed = sum / total, sides = (Int(floor(centre + 1e-4)) - half...Int(ceil(centre - 1e-4)) + half).map(value)
                return mixed < sides.min()! ? sides.min()! : mixed * 0.5 + 0.5 * min(mixed, sides.max()!)
            }
        }
        func toLit(_ value: Double) -> Double { let share = (value - 16) / 219; return share == 0 ? 0 : (share < 0 ? -1 : 1) * pow(abs(share), 2.2) }
        func fromLit(_ value: Double) -> Double { (value == 0 ? 0 : (value < 0 ? -1 : 1) * pow(abs(value), 1 / 2.2)) * 219 + 16 }
        func toSig(_ value: Double) -> Double {
            let v = (value - 16) / 219
            guard v >= 0, v <= 1 else { return v }
            return 0.75 - log(1 / (v * v * 0.82790631 + 0.0075772347) - 1) / 6.5
        }
        func fromSig(_ s: Double) -> Double {
            let v = (s < 0 || s > 1) ? s : max((1 / (1 + exp(6.5 * (0.75 - s))) - 0.0075772347) / 0.82790631, 0).squareRoot()
            return v * 219 + 16
        }
        let rows = (0..<film.1).map { y in
            if downW && downH { return lit(film.0, width) { x in toLit(light(x, y)) } }
            if downW { return lit(film.0, width) { x in toLit(light(x, y)) }.map(fromLit) }
            if isSig { return line(film.0, width) { x in toSig(light(x, y)) } }
            return line(film.0, width) { x in light(x, y) }
        }
        let columns = (0..<width).map { x in
            let column = { (y: Int) in rows[min(max(y, 0), film.1 - 1)][x] }
            if downW && downH { return lit(film.1, height, column).map(fromLit) }
            if downH { return lit(film.1, height) { y in toLit(column(y)) }.map(fromLit) }
            if isSig { return line(film.1, height, column).map(fromSig) }
            return line(film.1, height, column)
        }
        // The colour of a film that changes size both ways, one way at a time, `step` dots of its own apart.
        func tint(_ to: Int, _ step: Double, _ begin: Double, _ grow: Bool, _ value: (Int) -> Double) -> [Double] {
            (0..<to).map { at in
                let centre = begin + Double(at) * step, wide = max(1, step), far = min(4 * wide, 48)
                var sum = 0.0, total = 0.0
                if grow {
                    let from = Int(floor(centre)) - 2
                    for i in from..<from + 6 {
                        let share = lanczos(abs(Double(i) - centre))
                        (sum, total) = (sum + share * value(i), total + share)
                    }
                } else {
                    for i in Int(ceil(centre - far))...Int(floor(centre + far)) {
                        let share = window(abs(Double(i) - centre) / wide, far / wide)
                        (sum, total) = (sum + share * value(i), total + share)
                    }
                }
                let half = grow ? 0 : max(1, Int(ceil(0.5 * wide))), mixed = sum / total, sides = (Int(floor(centre + 1e-4)) - half...Int(ceil(centre - 1e-4)) + half).map(value)
                let held = grow ? 0.8 : 0.5
                return mixed * (1 - held) + held * min(max(mixed, sides.min()!), sides.max()!)
            }
        }
        let across = Double(film.0) / Double(width) / 2, down = Double(film.1) / Double(height) / 2
        let tints: [[[Double]]] = !(isSmaller || isLarger) ? [] : [blue, red].map { part in
            let rows = (0..<film.1 / 2).map { y in tint(width, across, across / 2 - 0.25, isLarger) { part($0, y) } }
            return (0..<width).map { x in tint(height, down, down / 2 - 0.5, isLarger) { rows[min(max($0, 0), rows.count - 1)][x] } }
        }
        var dots = [Float]()
        for y in 0..<height {
            for x in 0..<width {
                // The colour's first dot is at the left edge of the film's first, between its first two rows.
                let across = ((Double(x) + 0.5) * Double(film.0) / Double(width) - 0.5) / 2
                let down = ((Double(y) + 0.5) * Double(film.1) / Double(height) - 0.5) / 2 - 0.25
                var colour = (0.0, 0.0)
                for j in Int(floor(down)) - 1...Int(floor(down)) + 2 {
                    for i in Int(floor(across)) - 1...Int(floor(across)) + 2 {
                        let share = catmull(abs(Double(i) - across)) * catmull(abs(Double(j) - down))
                        colour = (colour.0 + share * blue(i, j), colour.1 + share * red(i, j))
                    }
                }
                if isSmaller || isLarger { colour = (tints[0][x][y], tints[1][x][y]) }
                let bright = (columns[x][y] - 16) / 219, b = (colour.0 - 128) / 224, r = (colour.1 - 128) / 224
                let colours: [Double] = [bright + 1.5748 * r, bright - 0.187324 * b - 0.468124 * r, bright + 1.8556 * b]
                dots += colours.map { Float($0) }
            }
        }
        return dots
    }

    @Test(arguments: [(200, 112), (256, 144), (100, 60), (99, 61), (128, 72), (160, 72), (128, 90), (80, 72), (128, 46), (40, 22), (24, 14)], [false, true])
    func sizesAsTheCurvesSay(size: (width: Int, height: Int), throughAShader: Bool) throws {
        let (width, height) = size
        let frame = try drawing(128, 72)
        CVBufferSetAttachment(frame, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        // Colour that a shader had in its hands is sized as well as the film's own.
        let same = throughAShader ? [try own("//!HOOK CHROMA\n//!BIND HOOKED\n//!DESC same\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n", "same.glsl")] : []
        let drawn = try draw(frame, same, nil, to: width, height), right = try byHand(frame, to: width, height)
        // The chip mixes two dots in steps of 1/256, which can show in colour, and once more where a shader reads them before.
        let off = right.indices.map { abs(right[$0] - Float(drawn[$0 / 3 * 4 + $0 % 3])) }, worst = right.indices.max { off[$0] < off[$1] } ?? 0
        #expect(off[worst] < (throughAShader ? 0.009 : 0.006), "\(width) by \(height): \(off[worst]) at \(worst / 3 % width), \(worst / 3 / width), part \(worst % 3): \(drawn[worst / 3 * 4 + worst % 3]) instead of \(right[worst])")
    }

    /// Stripes nearly as fine as the smaller picture can show. The plain way keeps four fifths of them.
    @Test func fineDetailStaysWhenAFilmGetsSmaller() throws {
        let (width, height, to, high) = (384, 32, 242, 20)
        let frame = try drawing(width, height)
        CVPixelBufferLockBaseAddress(frame, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self)
            for y in 0..<height / (plane + 1) {
                for x in 0..<width { start[y * CVPixelBufferGetBytesPerRowOfPlane(frame, plane) + x] = plane == 0 ? UInt8((16 + 219 * stripe(x, 1.5868)).rounded()) : 128 }
            }
        }
        CVPixelBufferUnlockBaseAddress(frame, [])
        let dots = try draw(frame, [], nil, to: to, high)
        try keepsStripes((0..<to).map { Float(dots[(high / 2 * to + $0) * 4]) })
    }

    /// Stripes too fine for the screen become the grey that the eye makes of them, which has half the light and not half the number.
    @Test func whatIsTooFineKeepsItsLight() throws {
        let (width, height, to, high) = (384, 32, 242, 20)
        let frame = try drawing(width, height)
        CVPixelBufferLockBaseAddress(frame, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self)
            for y in 0..<height / (plane + 1) {
                for x in 0..<width { start[y * CVPixelBufferGetBytesPerRowOfPlane(frame, plane) + x] = plane == 1 ? 128 : x % 2 == 0 ? 60 : 200 }
            }
        }
        CVPixelBufferUnlockBaseAddress(frame, [])
        let dots = try draw(frame, [], nil, to: to, high), row = (12..<to - 12).map { Double(dots[(high / 2 * to + $0) * 4]) }
        let dark = 44.0 / 219, bright = 184.0 / 219, right = pow((pow(dark, 2.2) + pow(bright, 2.2)) / 2, 1 / 2.2)
        #expect(abs(row.reduce(0, +) / Double(row.count) - right) < 0.01, "\(row.reduce(0, +) / Double(row.count)) instead of \(right)")
    }

    private func stripe(_ x: Int, _ step: Float) -> Float { 0.5 + 0.05 * sin(Float.pi * 0.8 / step * Float(x) + 0.3) }
    private func keepsStripes(_ all: [Float]) throws {
        let row = all[12..<all.count - 12], mean = row.reduce(0, +) / Float(row.count)
        let kept = (row.map { ($0 - mean) * ($0 - mean) }.reduce(0, +) / Float(row.count) * 2).squareRoot() / 0.05
        #expect(kept > 0.9 && kept < 1.04, "\(kept) of the stripes")
        #expect(abs(mean - 0.5) < 0.004, "as bright as before: \(mean)")
    }

    /// HDR and Dolby Vision keep the film's own values and all it says about each picture, and only its size is another.
    @Test(arguments: [true, false]) func hdrGetsSmallerWithAllThatTheFilmSays(full: Bool) throws {
        let (width, height) = (384, 216), step = 1.5868, dots = PPSmaller.dots(for: CGSize(width: 242, height: 136.1), in: CGSize(width: 242, height: 167))
        #expect(dots == CGSize(width: 242, height: 136) && PPSmaller.dots(for: CGSize(width: 300, height: 167), in: CGSize(width: 242, height: 167)) == CGSize(width: 242, height: 166))
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
                            [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        let film = try #require(made), says = Data([1, 2, 3])
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self)
            let row = CVPixelBufferGetBytesPerRowOfPlane(film, plane) / 2
            for y in 0..<height / (plane + 1) {
                for x in 0..<width {
                    let light = UInt16((64 + 876 * stripe(x, Float(step))).rounded()), colour: UInt16 = x % 2 == 0 ? 400 : 600
                    start[y * row + x] = (plane == 0 ? light : colour) << 6
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        CVBufferSetAttachment(film, "DolbyVisionRPUData" as CFString, says as CFData, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferChromaLocationTopFieldKey, kCVImageBufferChromaLocation_Left, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferCleanApertureKey, [kCVImageBufferCleanApertureWidthKey: width, kCVImageBufferCleanApertureHeightKey: height] as CFDictionary, .shouldPropagate)
        let smaller = try #require(PPSmaller(device: device)), textures = try #require(PPFrameTextures(device: device)), commands = try #require(queue.makeCommandBuffer())
        smaller.full = full
        let held = NSMutableArray()
        let light = try #require(textures.texture(of: film, plane: 0, format: .r16Uint, usage: .shaderRead, keep: held))
        let colour = try #require(textures.texture(of: film, plane: 1, format: .rg16Uint, usage: .shaderRead, keep: held))
        var result = kCVReturnSuccess
        let small = try #require(smaller.encode(light, colour: colour, like: film, to: dots, step: step, on: commands, keep: held, result: &result))
        #expect(result == kCVReturnSuccess)
        commands.commit()
        commands.waitUntilCompleted()
        #expect(commands.error == nil && CVPixelBufferGetWidth(small) == 242 && CVPixelBufferGetHeight(small) == 136)
        #expect(CVBufferCopyAttachment(small, "DolbyVisionRPUData" as CFString, nil) as? Data == says)
        #expect(CVBufferCopyAttachment(small, kCVImageBufferTransferFunctionKey, nil) as? String == kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ as String)
        #expect(CVBufferCopyAttachment(small, kCVImageBufferCleanApertureKey, nil) == nil)
        #expect(smaller.full == full && CVPixelBufferGetPixelFormatType(small) == (full ? kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange))
        #expect(CVPixelBufferGetWidthOfPlane(small, 1) == (full ? 242 : 121) && CVPixelBufferGetHeightOfPlane(small, 1) == (full ? 136 : 68))
        #expect((CVBufferCopyAttachment(small, kCVImageBufferChromaLocationTopFieldKey, nil) == nil) == full)
        CVPixelBufferLockBaseAddress(small, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(small, .readOnly) }
        let first = try #require(CVPixelBufferGetBaseAddressOfPlane(small, 0)).assumingMemoryBound(to: UInt16.self) + 70 * (CVPixelBufferGetBytesPerRowOfPlane(small, 0) / 2)
        try keepsStripes((0..<242).map { (Float(first[$0] >> 6) - 64) / 876 })
        let second = try #require(CVPixelBufferGetBaseAddressOfPlane(small, 1)).assumingMemoryBound(to: UInt16.self) + 40 * (CVPixelBufferGetBytesPerRowOfPlane(small, 1) / 2)
        #expect((0..<(full ? 484 : 242)).allSatisfy { abs(Int(second[$0] >> 6) - ($0 % 2 == 0 ? 400 : 600)) <= 1 })
    }

    /// Each way two lines are made at once. Slopes stay slopes, and which way they go shows whether every dot came to its place, in light and both colours.
    /// Two are in another shape than the film, lower and higher than its own. The last ones get larger, or stay as large as they are.
    @Test(arguments: [(true, true, 242, 136), (true, false, 242, 136), (false, true, 242, 136), (false, false, 242, 136), (true, true, 242, 96), (false, true, 242, 240),
                      (true, true, 484, 272), (true, false, 484, 272), (true, true, 384, 216), (true, false, 384, 216)])
    func hdrIsSizedWithEveryDotInItsPlace(full: Bool, isHLG: Bool, to: Int, high: Int) throws {
        let (width, height) = (384, 216), step = 384 / Double(to), rows = [136, 272, 216].contains(high) ? step : 216 / Double(high)
        let slopes: [(across: Double, down: Double, start: Double)] = [(1, 2, 100), (2, 0.5, 200), (-1.5, 3, 500)]
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
                            [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        let film = try #require(made)
        func dots(_ picture: CVPixelBuffer, _ part: Int) throws -> (UnsafeMutablePointer<UInt16>, row: Int, every: Int) {
            let plane = min(part, 1), start = try #require(CVPixelBufferGetBaseAddressOfPlane(picture, plane)).assumingMemoryBound(to: UInt16.self)
            return (start + (part == 2 ? 1 : 0), CVPixelBufferGetBytesPerRowOfPlane(picture, plane) / 2, plane + 1)
        }
        CVPixelBufferLockBaseAddress(film, [])
        for part in 0..<3 {
            let (start, row, every) = try dots(film, part), slope = slopes[part]
            for y in 0..<height / every {
                for x in 0..<width / every { start[y * row + x * every] = UInt16((slope.start + slope.across * Double(x) + slope.down * Double(y)).rounded()) << 6 }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        if isHLG {
            CVBufferSetAttachment(film, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_ITU_R_2100_HLG, .shouldPropagate)
            // As Apple's decoder hands over a film that doesn't say where its colour lies. In HDR that is on the upper row.
            CVBufferSetAttachment(film, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_2020, .shouldPropagate)
            CVBufferSetAttachment(film, kCVImageBufferChromaLocationTopFieldKey, kCVImageBufferChromaLocation_Left, .shouldPropagate)
        } else { CVBufferSetAttachment(film, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate) }
        let smaller = try #require(PPSmaller(device: device)), textures = try #require(PPFrameTextures(device: device)), commands = try #require(queue.makeCommandBuffer())
        smaller.full = full
        smaller.down = rows
        let held = NSMutableArray()
        let light = try #require(textures.texture(of: film, plane: 0, format: .r16Uint, usage: .shaderRead, keep: held))
        let colour = try #require(textures.texture(of: film, plane: 1, format: .rg16Uint, usage: .shaderRead, keep: held))
        var result = kCVReturnSuccess
        let small = try #require(smaller.encode(light, colour: colour, like: film, to: CGSize(width: to, height: high), step: step, on: commands, keep: held, result: &result))
        commands.commit()
        commands.waitUntilCompleted()
        #expect(commands.error == nil)
        #expect((CVBufferCopyAttachment(small, kCVImageBufferChromaLocationTopFieldKey, nil) as? String == kCVImageBufferChromaLocation_TopLeft as String) == (isHLG && !full))
        CVPixelBufferLockBaseAddress(small, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(small, .readOnly) }
        // Around the middle of both. Colour begins at the left edge, between two rows or on the upper one.
        let below = isHLG ? 0 : 0.5
        let left = Double(width) / 2 - 0.5 - (Double(to) / 2 - 0.5) * step, top = Double(height) / 2 - 0.5 - (Double(high) / 2 - 0.5) * rows
        for part in 0..<3 {
            // In full colour has as many dots as light, still two values beside each other.
            let (start, row, every) = try dots(small, part), slope = slopes[part], half = part > 0, each = full ? 1 : every
            var (most, sum, count) = (0.0, 0.0, 0.0)
            for y in 12..<high / each - 12 {
                for x in 12..<to / each - 12 {
                    let across = half ? (left + Double(each * x) * step) / 2 : left + Double(x) * step
                    let down = half ? (top + (Double(each * y) + (full ? 0 : below)) * rows - below) / 2 : top + Double(y) * rows
                    let off = Double(start[y * row + x * every] >> 6) - slope.start - slope.across * across - slope.down * down
                    most = max(most, abs(off))
                    sum += off
                    count += 1
                }
            }
            // As many dots as the film has are the film's own.
            if to == width, part == 0 { #expect(most <= 0.5, "light changed by \(most)") }
            #expect(most < (to > width ? 2.6 : 1.6), "part \(part): \(most) of 1023")
            // Every second value of colour lay between two whole ones and went up. Colour from another row would be off by more than that on average.
            #expect(abs(sum / count - (half ? 0.25 : 0)) < 0.2, "part \(part): \(sum / count) on average")
        }
    }

    /// Bars of other colours, some of them only three of the film's dots wide, as a disc would hold them: light for every dot, and colour for every fourth.
    private func bars(_ width: Int, _ height: Int) throws -> CVPixelBuffer {
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
                            [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        let film = try #require(made), kinds: [[Double]] = [[300, 460, 640], [620, 610, 420], [480, 400, 560], [700, 520, 500]]
        var dots = [[Double]](), wide = 3, kind = 0
        while dots.count < width { for _ in 0..<wide { dots.append(kinds[kind % 4]) }; kind += 1; wide = 3 + (wide * 5 + kind) % 11 }
        let shares: [(Int, Double)] = [(-3, -1), (-1, 9), (0, 16), (1, 9), (3, -1)]
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self), row = CVPixelBufferGetBytesPerRowOfPlane(film, plane) / 2
            for y in 0..<height / (plane + 1) {
                for x in 0..<width {
                    // Every sixteen rows the bars are a dot further, so that the picture isn't the same all the way down.
                    func own(_ at: Int, _ part: Int) -> Double { dots[min(max(at + y * (plane + 1) / 16, 0), width - 1)][part] }
                    let value = plane == 0 ? own(x, 0) : shares.reduce(0) { $0 + own(x / 2 * 2 + $1.0, 1 + x % 2) * $1.1 } / 32
                    start[y * row + x] = UInt16(value.rounded()) << 6
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        CVBufferSetAttachment(film, kCVImageBufferChromaLocationTopFieldKey, kCVImageBufferChromaLocation_TopLeft, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ, .shouldPropagate)
        return film
    }

    /// The film made as large as the screen: light, blue and red of every dot.
    private func sized(_ film: CVPixelBuffer, to: Int, _ high: Int, step: Double, follows: Bool, drawn: Bool, sharper: Double = 1) throws -> [[Float]] {
        let smaller = try #require(PPSmaller(device: device)), textures = try #require(PPFrameTextures(device: device)), commands = try #require(queue.makeCommandBuffer())
        #expect(smaller.follows)
        smaller.follows = follows
        smaller.drawn = drawn
        smaller.sharper = sharper
        let held = NSMutableArray()
        let light = try #require(textures.texture(of: film, plane: 0, format: .r16Uint, usage: .shaderRead, keep: held))
        let colour = try #require(textures.texture(of: film, plane: 1, format: .rg16Uint, usage: .shaderRead, keep: held))
        var result = kCVReturnSuccess
        let small = try #require(smaller.encode(light, colour: colour, like: film, to: CGSize(width: to, height: high), step: step, on: commands, keep: held, result: &result))
        commands.commit()
        commands.waitUntilCompleted()
        #expect(commands.error == nil)
        return try inTenBits(small)
    }

    /// Colour gets back what a disc or stream doesn't store, where it goes together with light. The dual-scale graphics pipeline must match the CPU reference at clean and compressed settings.
    @Test(arguments: [true, false], [1.0, 1.5]) func hdrColourFollowsLight(isDrawn: Bool, sharper: Double) throws {
        let (width, height, to, high) = (384, 216, 242, 136), film = try bars(width, height)
        let without = try sized(film, to: to, high, step: 1.5868, follows: false, drawn: isDrawn, sharper: sharper)
        let with = try sized(film, to: to, high, step: 1.5868, follows: true, drawn: isDrawn, sharper: sharper)
        try lightStays(without[0], with[0], isDrawn)
        try followsMS(film, without, with, to, high, beside: 0.2307, two: -0.0603, sharper: Float(sharper), trust: isDrawn ? 10 : nil, place: (0, 0))
    }

    /// A red vest on a navy jacket, which are nearly equally light, with grain in light alone. Along the edge that grain once became teeth of red and green, even at heavy compression.
    @Test(arguments: [1.0, 2.3]) func grainStaysOutOfColour(sharper: Double) throws {
        let (width, height, to, high) = (384, 216, 242, 136), film = try bars(width, height)
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self), row = CVPixelBufferGetBytesPerRowOfPlane(film, plane) / 2
            for y in 0..<height / (plane + 1) {
                for x in 0..<width {
                    // The edge is slanted, and as soft as a film stores it.
                    let across = Double(plane == 0 ? x : x / 2 * 2) - 150 - Double(y * (plane + 1)) * 0.3, red = min(max(across / 4 + 0.5, 0), 1)
                    let grain = Double((x * 7 + y * 13 + x * y * 5) % 23 - 11) * 1.5
                    let value = plane == 0 ? 190 + 30 * red + grain : x % 2 == 0 ? 525 - 25 * red : 512 + 170 * red
                    start[y * row + x] = UInt16(value.rounded()) << 6
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        let without = try sized(film, to: to, high, step: 1.5868, follows: false, drawn: false, sharper: sharper)
        func changed(_ drawn: Bool) throws -> Float {
            let with = try sized(film, to: to, high, step: 1.5868, follows: true, drawn: drawn, sharper: sharper)
            return sqrt(zip(with[2], without[2]).reduce(0) { $0 + ($1.0 - $1.1) * ($1.0 - $1.1) } / Float(to * high))
        }
        let (now, drawn) = (try changed(false), try changed(true))
        #expect(now < 2.5 && drawn < 6, "sharper \(sharper): red changed by \(now), and by \(drawn) as in a drawn film")
    }

    /// Regression test for the uncorrelated chroma-blurring bug: a pure-chroma high-frequency grating with flat luma (r² = 0)
    /// must not lose its own chroma detail when live-action PPFollower runs.
    @Test func liveActionChromaIsNotBlurredWhenUncorrelated() throws {
        let (width, height, to, high) = (384, 216, 242, 136), film = try bars(width, height)
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self), row = CVPixelBufferGetBytesPerRowOfPlane(film, plane) / 2
            for y in 0..<height / (plane + 1) {
                for x in 0..<width {
                    if plane == 0 {
                        // Flat luma with tiny uncorrelated variation so r² stays well below 0.2.
                        start[y * row + x] = UInt16(400 + (x * 7 + y * 13) % 5) << 6
                    } else {
                        let stripe = ((x / 2) % 2 == 0) ? 40 : -40
                        start[y * row + x] = UInt16(512 + (x % 2 == 0 ? stripe : -stripe)) << 6
                    }
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        let without = try sized(film, to: to, high, step: 1.5868, follows: false, drawn: false)
        let with = try sized(film, to: to, high, step: 1.5868, follows: true, drawn: false)
        for part in 1...2 {
            let diff = zip(with[part], without[part]).map { abs($0 - $1) }.max() ?? 0
            #expect(diff < 1.5, "uncorrelated chroma part \(part) changed by \(diff)")
        }
    }

    /// When horizontal and vertical scale ratios differ, PPFollower must use each axis's own softness weights.
    @Test func anisotropicFollowerUsesPerAxisSoftness() throws {
        let (width, height, to, high) = (384, 216, 242, 90), film = try bars(width, height)
        let stepAcross = Double(width) / Double(to), stepDown = Double(height) / Double(high)
        func run(_ follows: Bool) throws -> [[Float]] {
            let smaller = try #require(PPSmaller(device: device)), textures = try #require(PPFrameTextures(device: device)), commands = try #require(queue.makeCommandBuffer())
            smaller.follows = follows
            smaller.drawn = false
            smaller.down = stepDown
            let held = NSMutableArray()
            let light = try #require(textures.texture(of: film, plane: 0, format: .r16Uint, usage: .shaderRead, keep: held))
            let colour = try #require(textures.texture(of: film, plane: 1, format: .rg16Uint, usage: .shaderRead, keep: held))
            var result = kCVReturnSuccess
            let small = try #require(smaller.encode(light, colour: colour, like: film, to: CGSize(width: to, height: high), step: stepAcross, on: commands, keep: held, result: &result))
            commands.commit()
            commands.waitUntilCompleted()
            #expect(commands.error == nil)
            return try inTenBits(small)
        }
        // Fitted table values from PPFollower.mm at step 1.5868 (across) and step 2.4 (down).
        let without = try run(false), with = try run(true)
        try followsMS(film, without, with, to, high, step: stepAcross, stepDown: stepDown, beside: 0.2307, two: -0.0603, besideDown: 0.1518, twoDown: -0.0378,
                      sharper: 1, trust: nil, place: (0, 0))
    }

    /// Strong downscales (iPhone portrait 0.307 and small Mac window 0.18) stay sharp, energy-preserving, and free of dark-side ringing.
    @Test(arguments: [(118, 66), (70, 40)]) func strongDownscaleKeepsLightAndStaysClean(target: (to: Int, high: Int)) throws {
        let (width, height) = (384, 216), (to, high) = target, step = Double(width) / Double(to)
        let frame = try drawing(width, height)
        CVBufferSetAttachment(frame, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        // Left half: 1px alternating dark/bright stripes; right half: bright bar on dark background (tests dark-side anti-ringing).
        let dark8: UInt8 = 40, bright8: UInt8 = 210
        CVPixelBufferLockBaseAddress(frame, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRowOfPlane(frame, plane)
            for y in 0..<height / (plane + 1) {
                for x in 0..<width {
                    if plane == 1 { start[y * row + x] = 128; continue }
                    if x < width / 2 { start[y * row + x] = x % 2 == 0 ? dark8 : bright8 }
                    else { start[y * row + x] = (x > width * 3 / 4 - 24 && x < width * 3 / 4 + 24) ? bright8 : dark8 }
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(frame, [])
        let dots = try draw(frame, [], nil, to: to, high)
        let d = Double(dark8 - 16) / 219, b = Double(bright8 - 16) / 219
        let expected = pow((pow(d, 2.2) + pow(b, 2.2)) / 2, 1 / 2.2)
        let stripeRow = (6..<to / 2 - 6).map { Double(dots[(high / 2 * to + $0) * 4]) }
        let mean = stripeRow.reduce(0, +) / Double(stripeRow.count)
        let ripple = stripeRow.map { abs($0 - mean) }.max() ?? 1
        #expect(abs(mean - expected) < 0.015 && ripple < 0.02, "ratio \(Double(to)/Double(width)): mean \(mean) vs \(expected), ripple \(ripple)")
        let darkSideMin = (to / 2 + 4..<to - 4).map { Double(dots[(high / 2 * to + $0) * 4]) }.min() ?? 0
        #expect(darkSideMin >= d - 0.01, "dark-side ringing at \(to)x\(high): \(darkSideMin) < \(d)")

        // Same strong downscale in PPSmaller (HDR 10-bit).
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
                            [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        let hdr = try #require(made)
        CVBufferSetAttachment(hdr, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ, .shouldPropagate)
        CVPixelBufferLockBaseAddress(hdr, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(hdr, plane)).assumingMemoryBound(to: UInt16.self), row = CVPixelBufferGetBytesPerRowOfPlane(hdr, plane) / 2
            for y in 0..<height / (plane + 1) {
                for x in 0..<width { start[y * row + x] = (plane == 1 ? 512 : (x > width / 2 - 24 && x < width / 2 + 24 ? 850 : 120)) << 6 }
            }
        }
        CVPixelBufferUnlockBaseAddress(hdr, [])
        let out = try sized(hdr, to: to, high, step: step, follows: false, drawn: false)
        #expect((out[0].min() ?? 0) >= 118.5, "HDR strong downscale dipped to \(out[0].min() ?? 0)")
    }

    /// PPSmaller handles 8-bit and 10-bit SDR inputs without shifting video range, downscaling in gamma-2.2 linear light with dark-side anti-ringing.
    @Test(arguments: [8, 10]) func sdrSmallerKeepsVideoRangeAndLinearLight(bits: Int) throws {
        let (width, height, to, high) = (384, 216, 242, 136), step = Double(width) / Double(to)
        var made: CVPixelBuffer?
        let fmt: OSType = bits == 8 ? kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
        CVPixelBufferCreate(nil, width, height, fmt, [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        let film = try #require(made)
        CVBufferSetAttachment(film, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_ITU_R_709_2, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        // Top half: flat mid-grey (128 / 512) with chroma (100, 160); bottom half: 1px dark/bright stripes (60/200 in 8-bit).
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let rowBytes = CVPixelBufferGetBytesPerRowOfPlane(film, plane)
            if bits == 8 {
                let p = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt8.self)
                for y in 0..<height / (plane + 1) {
                    for x in 0..<width {
                        if plane == 0 { p[y * rowBytes + x] = y < height / 2 ? 128 : (x % 2 == 0 ? 60 : 200) }
                        else { p[y * rowBytes + x] = x % 2 == 0 ? 100 : 160 }
                    }
                }
            } else {
                let p = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self), row = rowBytes / 2
                for y in 0..<height / (plane + 1) {
                    for x in 0..<width {
                        if plane == 0 { p[y * row + x] = (y < height / 2 ? 512 : (x % 2 == 0 ? 240 : 800)) << 6 }
                        else { p[y * row + x] = (x % 2 == 0 ? 400 : 640) << 6 }
                    }
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        let smaller = try #require(PPSmaller(device: device)), textures = try #require(PPFrameTextures(device: device)), commands = try #require(queue.makeCommandBuffer())
        let held = NSMutableArray()
        let light = try #require(textures.texture(of: film, plane: 0, format: bits == 8 ? .r8Uint : .r16Uint, usage: .shaderRead, keep: held))
        let colour = try #require(textures.texture(of: film, plane: 1, format: bits == 8 ? .rg8Uint : .rg16Uint, usage: .shaderRead, keep: held))
        var result = kCVReturnSuccess
        let small = try #require(smaller.encode(light, colour: colour, like: film, to: CGSize(width: to, height: high), step: step, on: commands, keep: held, result: &result))
        commands.commit()
        commands.waitUntilCompleted()
        #expect(commands.error == nil && CVPixelBufferGetPixelFormatType(small) == kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange)
        let dots = try inTenBits(small)
        // Flat top half stays exact 512 luma and 400/640 chroma (zero range shift).
        let flatY = dots[0][high / 4 * to + to / 2], flatCb = dots[1][high / 4 * to + to / 2], flatCr = dots[2][high / 4 * to + to / 2]
        #expect(abs(flatY - 512) <= 1 && abs(flatCb - 400) <= 1 && abs(flatCr - 640) <= 1, "\(bits)-bit flat: Y=\(flatY) Cb=\(flatCb) Cr=\(flatCr)")
        // Bottom half 1px stripes average in gamma-2.2 linear light.
        let d = 176.0 / 876, b = 736.0 / 876, right = 64 + 876 * pow((pow(d, 2.2) + pow(b, 2.2)) / 2, 1 / 2.2)
        let stripeRow = (12..<to - 12).map { Double(dots[0][high * 3 / 4 * to + $0]) }
        let mean = stripeRow.reduce(0, +) / Double(stripeRow.count)
        #expect(abs(mean - right) < 6, "\(bits)-bit stripes: \(mean) vs \(right)")
    }

    /// PPTruer with `standard = true` (50/60 fps SDR through PPSmaller) keeps the bright-edge white-text halo guard (`waves.end > 0`), matching the RGB SDR path.
    @Test func sdrTruerGuardsBrightTextEdges() throws {
        let (width, height, to, high) = (384, 216, 242, 136), step = Double(width) / Double(to)
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
                            [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        let film = try #require(made)
        CVBufferSetAttachment(film, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_ITU_R_709_2, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let p = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self)
            let row = CVPixelBufferGetBytesPerRowOfPlane(film, plane) / 2
            for y in 0..<height / (plane + 1) {
                for x in 0..<width {
                    if plane == 1 { p[y * row + x] = 512 << 6; continue }
                    // Left half: sharp white-on-black text stroke (64 vs 940); right half: gentle contrast edge (420 vs 520).
                    let v: UInt16
                    if x < width / 2 { v = (x >= 80 && x < 112 && y >= 48 && y < 168) ? 940 : 64 }
                    else { v = (x >= 272 && x < 304 && y >= 48 && y < 168) ? 520 : 420 }
                    p[y * row + x] = v << 6
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        let without = try sized(film, to: to, high, step: step, follows: false, drawn: false, sharper: 3.0)[0]
        let with = try sized(film, to: to, high, step: step, follows: true, drawn: false, sharper: 3.0)[0]
        // Around the high-contrast white-on-black stroke (x ~ 50..71 in 242px), standard SDR must guard against dark/bright ringing halos.
        var maxBrightDiff: Float = 0, maxGentleDiff: Float = 0
        for y in 40..<96 {
            for x in 42..<78 { maxBrightDiff = max(maxBrightDiff, abs(with[y * to + x] - without[y * to + x])) }
            for x in 164..<200 { maxGentleDiff = max(maxGentleDiff, abs(with[y * to + x] - without[y * to + x])) }
        }
        #expect(maxBrightDiff <= 2.5, "SDR white-text edge changed by \(maxBrightDiff) of 1023")
        #expect(maxGentleDiff >= 2.0, "SDR gentle edge was barely touched (\(maxGentleDiff))")
    }

    /// POSTKERNEL downscales (after a MAIN shader) and single-axis downscales also run in gamma-2.2 linear light with dark-side anti-ringing.
    @Test func postKernelAndSingleAxisDownscaleKeepDarkEdgesAndLinearLight() throws {
        let (width, height) = (128, 72)
        let frame = try drawing(width, height)
        CVBufferSetAttachment(frame, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        // Top half: 1px horizontal/vertical stripes (60/200); bottom half: bright bar (220) on dark floor (40).
        CVPixelBufferLockBaseAddress(frame, [])
        for plane in 0..<2 {
            let p = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRowOfPlane(frame, plane)
            for y in 0..<height / (plane + 1) {
                for x in 0..<width {
                    if plane == 1 { p[y * row + x] = 128; continue }
                    if y < height / 2 { p[y * row + x] = ((x + y) % 2 == 0) ? 60 : 200 }
                    else { p[y * row + x] = (x >= 48 && x < 80 && y >= 48 && y < 60) ? 220 : 40 }
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(frame, [])
        let mainPass = try own("//!HOOK MAIN\n//!BIND HOOKED\n//!DESC id\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n", "main_id.glsl")
        let d = 44.0 / 219, b = 184.0 / 219, right = pow((pow(d, 2.2) + pow(b, 2.2)) / 2, 1 / 2.2), floor = 24.0 / 219
        // POSTKERNEL 2-axis downscale, horizontal-only downscale, vertical-only downscale.
        for (names, to, high) in [([mainPass], 80, 46), ([], 80, 72), ([], 128, 46)] {
            let dots = try draw(frame, names, nil, to: to, high)
            var topSum = 0.0, topCount = 0.0, bottomMin = 1.0
            for y in 6..<high / 2 - 6 {
                for x in 6..<to - 6 { topSum += Double(dots[(y * to + x) * 4 + 1]); topCount += 1 }
            }
            for y in high / 2 + 4..<high - 4 {
                for x in 4..<to - 4 { bottomMin = min(bottomMin, Double(dots[(y * to + x) * 4 + 1])) }
            }
            #expect(abs(topSum / topCount - right) < 0.02, "\(names) \(to)x\(high): linear avg \(topSum / topCount) vs \(right)")
            #expect(bottomMin >= floor - 0.01, "\(names) \(to)x\(high): dark-side dip \(bottomMin) < \(floor)")
        }
    }

    /// The same where a network has made light and colour larger. What it would make doesn't matter here, so it gives the film's own dots.
    @Test(arguments: [true, false]) func colourOfALargerFilmFollowsLight(isDrawn: Bool) throws {
        let (width, height, to, high, step) = (384, 216, 484, 272, 0.7934), film = try bars(width, height), larger = SMPVLarger()
        (larger.width, larger.height, larger.scale, larger.offset, larger.tintRows) = (UInt(width), UInt(height), 1, 0, UInt(height))
        let dots = try inTenBits(film)
        func given(_ rows: Int, _ value: (Int, Int) -> Float) throws -> MTLTexture {
            let what = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .r32Float, width: width, height: rows, mipmapped: false), one = try #require(device.makeTexture(descriptor: what))
            one.replace(region: MTLRegionMake2D(0, 0, width, rows), mipmapLevel: 0, withBytes: (0..<width * rows).map { value($0 % width, $0 / width) }, bytesPerRow: width * 4)
            return one
        }
        larger.luma = try given(height) { x, y in
            let light: Float = dots[0][y * width + x]
            return (light - 64) / 876
        }
        // Blue, and red below it.
        larger.tint = try given(height * 2) { x, y in
            let row = y % height / 2, colour: Float = dots[1 + y / height][row * (width / 2) + x / 2]
            return (colour - 512) / 896
        }
        func made(_ follows: Bool) throws -> [[Float]] {
            let sizer = try #require(PPLarger(device: device)), commands = try #require(queue.makeCommandBuffer()), held = NSMutableArray()
            #expect(sizer.follows)
            sizer.follows = follows
            sizer.drawn = isDrawn
            var result = kCVReturnSuccess
            let picture = try #require(sizer.encode(larger, like: film, to: CGSize(width: to, height: high), step: step, on: commands, keep: held, result: &result))
            commands.commit()
            commands.waitUntilCompleted()
            #expect(commands.error == nil)
            return try inTenBits(picture)
        }
        let without = try made(false), with = try made(true)
        try lightStays(without[0], with[0], isDrawn)
        try follows(film, without, with, to, high, step: step, beside: 0.2046, two: -0.0453, more: 1.5, sharp: 4, instead: 1, least: 10, trust: isDrawn ? 6.5 : nil, place: (0, 0))
    }

    /// In a drawn film light stays as it was. In others what compression left behind is taken off, which is a step or two in most places, and strong waves
    /// get a little stronger. These hard bars are nothing but strong ones.
    private func lightStays(_ without: [Float], _ with: [Float], _ isDrawn: Bool) throws {
        let off = zip(without, with).map { abs($0 - $1) }, mean = off.reduce(0, +) / Float(off.count)
        #expect(isDrawn ? off.allSatisfy { $0 < 2 } : mean > 0.05 && mean < 6, "light changed by \(mean)")
    }

    /// A network's colour stays near the film's own. A white word on black has none, and whatever the network puts there would be its coloured edge.
    @Test(arguments: [true, false]) func aNetworksColourStaysNearTheFilms(isHDR: Bool) throws {
        let (width, height, to, high) = (384, 216, 484, 272), film = try bars(width, height), larger = SMPVLarger()
        (larger.width, larger.height, larger.scale, larger.offset, larger.tintRows) = (UInt(width), UInt(height), 1, 0, UInt(height))
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self), row = CVPixelBufferGetBytesPerRowOfPlane(film, plane) / 2
            for y in 0..<height / (plane + 1) { for x in 0..<width { start[y * row + x] = (plane == 0 ? (x / 6 % 2 == 0 ? 64 : 940) : 512) << 6 } }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        func given(_ rows: Int, _ value: (Int, Int) -> Float) throws -> MTLTexture {
            let what = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .r32Float, width: width, height: rows, mipmapped: false), one = try #require(device.makeTexture(descriptor: what))
            one.replace(region: MTLRegionMake2D(0, 0, width, rows), mipmapLevel: 0, withBytes: (0..<width * rows).map { value($0 % width, $0 / width) }, bytesPerRow: width * 4)
            return one
        }
        larger.luma = try given(height) { x, _ in x / 6 % 2 == 0 ? 0 : 1 }
        larger.tint = try given(height * 2) { x, y in x / 6 % 2 == 0 ? 0.08 : -0.08 }
        let commands = try #require(queue.makeCommandBuffer()), held = NSMutableArray()
        var colours = [Float]()
        if isHDR {
            let sizer = try #require(PPLarger(device: device))
            var result = kCVReturnSuccess
            let picture = try #require(sizer.encode(larger, like: film, to: CGSize(width: to, height: high), step: 0.7934, on: commands, keep: held, result: &result))
            commands.commit()
            commands.waitUntilCompleted()
            let dots = try inTenBits(picture)
            colours = dots[1] + dots[2]
        } else {
            CVBufferSetAttachment(film, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
            let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
            try #require(graph.prepare([]), Comment(rawValue: graph.failure ?? ""))
            graph.larger = larger
            let textures = try #require(PPFrameTextures(device: device))
            let luma = try #require(textures.texture(of: film, plane: 0, format: .r16Unorm, usage: .shaderRead, keep: held))
            let chroma = try #require(textures.texture(of: film, plane: 1, format: .rg16Unorm, usage: .shaderRead, keep: held)), shown = try texture(.rgba16Float, to, high)
            #expect(graph.encodeVideo(luma, chroma: chroma, as: SMPVVideoOf(film), to: shown, command: commands), Comment(rawValue: graph.failure ?? ""))
            commands.commit()
            commands.waitUntilCompleted()
            var dots = [Float16](repeating: 0, count: to * high * 4)
            shown.getBytes(&dots, bytesPerRow: to * 8, from: MTLRegionMake2D(0, 0, to, high), mipmapLevel: 0)
            for i in 0..<to * high {
                let (r, g, b) = (Float(dots[i * 4]), Float(dots[i * 4 + 1]), Float(dots[i * 4 + 2])), y = 0.2126 * r + 0.7152 * g + 0.0722 * b
                colours += [(b - y) / 1.8556 * 896 + 512, (r - y) / 1.5748 * 896 + 512]
            }
        }
        #expect(commands.error == nil)
        // The film has none at all, so one step of eight bits is what is left. Without that it would be 72 of ten bits.
        let most = colours.map { abs($0 - 512) }.max() ?? 1000
        #expect(most < 7, "colour of \(most) steps where the film has none")
    }

    /// Where dark lies beside bright in HDR, a film that gets smaller has no line there that is darker than both.
    @Test func noBlackLineBesideBrightEdges() throws {
        let (width, height, to, high) = (384, 216, 242, 136), film = try bars(width, height)
        // 1 nit and 100 nits.
        let (dark, bright) = (195, 509)
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self), row = CVPixelBufferGetBytesPerRowOfPlane(film, plane) / 2
            for y in 0..<height / (plane + 1) { for x in 0..<width { start[y * row + x] = UInt16(plane == 0 ? ((x / 37 + y / 41) % 2 == 0 ? dark : bright) : 512) << 6 } }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        let light = try sized(film, to: to, high, step: 1.5868, follows: false, drawn: false)[0], darkest = light.min() ?? 0
        #expect(darkest >= Float(dark) - 1.5, "\(darkest) where the film has \(dark)")
    }

    /// Light, blue and red of a picture in ten bits, each by itself.
    private func inTenBits(_ picture: CVPixelBuffer) throws -> [[Float]] {
        CVPixelBufferLockBaseAddress(picture, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(picture, .readOnly) }
        return try (0..<3).map { part in
            let plane = min(part, 1), start = try #require(CVPixelBufferGetBaseAddressOfPlane(picture, plane)).assumingMemoryBound(to: UInt16.self)
            let row = CVPixelBufferGetBytesPerRowOfPlane(picture, plane) / 2, wide = CVPixelBufferGetWidthOfPlane(picture, plane), high = CVPixelBufferGetHeightOfPlane(picture, plane)
            return (0..<wide * high).map { Float(start[$0 / wide * row + $0 % wide * (plane + 1) + (part == 2 ? 1 : 0)] >> 6) }
        }
    }

    /// The same for ordinary films, whose light and colour have met by then: 4K, and one that is enlarged.
    @Test(arguments: [(242, 136), (484, 272)], [true, false]) func colourFollowsLight(size: (to: Int, high: Int), isDrawn: Bool) throws {
        let (to, high) = size
        let (width, height) = (384, 216), film = try bars(width, height), smaller = to < width
        CVBufferSetAttachment(film, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferChromaLocationTopFieldKey, kCVImageBufferChromaLocation_Left, .shouldPropagate)
        func drawn(_ follows: Bool) throws -> [[Float]] {
            let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
            try #require(graph.prepare([]), Comment(rawValue: graph.failure ?? ""))
            graph.follows = follows
            graph.drawn = isDrawn
            let textures = try #require(PPFrameTextures(device: device)), held = NSMutableArray(), commands = try #require(queue.makeCommandBuffer())
            let luma = try #require(textures.texture(of: film, plane: 0, format: .r16Unorm, usage: .shaderRead, keep: held))
            let chroma = try #require(textures.texture(of: film, plane: 1, format: .rg16Unorm, usage: .shaderRead, keep: held)), shown = try texture(.rgba16Float, to, high)
            #expect(graph.encodeVideo(luma, chroma: chroma, as: SMPVVideoOf(film), to: shown, command: commands), Comment(rawValue: graph.failure ?? ""))
            commands.commit()
            commands.waitUntilCompleted()
            #expect(commands.error == nil)
            var dots = [Float16](repeating: 0, count: to * high * 4)
            shown.getBytes(&dots, bytesPerRow: to * 8, from: MTLRegionMake2D(0, 0, to, high), mipmapLevel: 0)
            // Back to light, blue and red in ten bits.
            var all = [[Float]](repeating: [], count: 3)
            for i in 0..<to * high {
                let (r, g, b) = (Float(dots[i * 4]), Float(dots[i * 4 + 1]), Float(dots[i * 4 + 2])), y = 0.2126 * r + 0.7152 * g + 0.0722 * b
                all[0].append(y * 876 + 64)
                all[1].append((b - y) / 1.8556 * 896 + 512)
                all[2].append((r - y) / 1.5748 * 896 + 512)
            }
            return all
        }
        let without = try drawn(false), with = try drawn(true)
        try lightStays(without[0], with[0], isDrawn)
        try follows(film, without, with, to, high, step: Double(width) / Double(to), beside: smaller ? 0.2307 : 0.2046, two: smaller ? -0.0603 : -0.0453,
                    more: 1, sharp: smaller ? 1 : 2, instead: smaller ? 0.25 : 0.5, least: 10, trust: isDrawn ? 4 : nil, place: (0, 0.25), wide: 2)
    }

    /// Works it out dot by dot, as it is written down in PPFollower.mm: how light and colour go together from the film's own dots, and what comes of it
    /// from the picture without it. Without `trust` the film has real people in it, and the two have to go together closely. `place` is where the first dot of colour lies, in dots of colour.
    private func follows(_ film: CVPixelBuffer, _ without: [[Float]], _ with: [[Float]], _ to: Int, _ high: Int, step: Double = 1.5868, stepDown: Double? = nil, beside: Float, two: Float,
                         besideDown: Float? = nil, twoDown: Float? = nil, more: Float, sharp: Float,
                         instead most: Float, least: Float, trust: Float?, place: (across: Double, down: Double), wide size: Int = 4) throws {
        let own = try inTenBits(film), (width, height) = (CVPixelBufferGetWidth(film), CVPixelBufferGetHeight(film)), (half, low) = (width / 2, height / 2)
        // Light as soft as colour, where the film's dots of colour are.
        func shares(_ place: Double) -> [Float] { place > 0 ? [0, 0.5, 0.5] : [0.25, 0.5, 0.25] }
        let (beyond, below) = (shares(place.across), shares(place.down))
        let light: [Float] = (0..<half * low).map { at in
            var sum: Float = 0
            for b in 0..<3 { for a in 0..<3 {
                let (x, y) = (min(max(at % half * 2 + a - 1, 0), width - 1), min(max(at / half * 2 + b - 1, 0), height - 1))
                sum += beyond[a] * below[b] * own[0][y * width + x]
            } }
            return sum - 512
        }
        let (across, down) = ((half + size - 1) / size, (low + size - 1) / size)
        func taps(_ b: Float, _ t: Float) -> ([Float], [Float]) {
            let line = [t, b, 1 - 2 * (b + t), b, t]
            let wide: [Float] = [(b + 2 * t) / 3, (line[2] + b + t) / 3, (line[2] + 2 * b) / 3, (line[2] + b + t) / 3, (b + 2 * t) / 3]
            return (line, wide)
        }
        let (lineA, wideA) = taps(beside, two), (lineD, wideD) = taps(besideDown ?? beside, twoDown ?? two)
        // Light is as it is in the end, and colour as it was before.
        let shown = [with[0], without[1], without[2]]
        func dot(_ part: Int, _ x: Int, _ y: Int) -> Float { shown[part][min(max(y, 0), high - 1) * to + min(max(x, 0), to - 1)] - 512 }
        func softer(_ ax: [Float], _ ay: [Float]) -> [Float] {
            (0..<to * high).map { at in
                var sum: Float = 0
                for b in 0..<5 { for a in 0..<5 { sum += ax[a] * ay[b] * dot(0, at % to + a - 2, at / to + b - 2) } }
                return sum
            }
        }
        let soft = softer(lineA, lineD), softest = softer(wideA, wideD)
        for part in 1...2 {
            func tint(_ x: Int, _ y: Int) -> Float { own[part][min(y, low - 1) * half + min(x, half - 1)] - 512 }
            func lit(_ x: Int, _ y: Int) -> Float { light[min(y, low - 1) * half + min(x, half - 1)] }
            // What a dot has that the four it is one of don't all have.
            func fine(_ value: (Int, Int) -> Float, _ x: Int, _ y: Int) -> Float {
                let (a, b) = (x / 2 * 2, y / 2 * 2), sum: Float = value(a, b) + value(a + 1, b) + value(a, b + 1) + value(a + 1, b + 1)
                return value(x, y) - sum / 4
            }
            // Means of light and colour, their products, and those of what is finest.
            let blocks: [[Float]] = (0..<across * down).map { block in
                var sums = [Float](repeating: 0, count: 7)
                for i in 0..<size * size {
                    let (x, y) = (block % across * size + i % size, block / across * size + i / size), l = lit(x, y), c = tint(x, y), detail = fine(lit, x, y), other = fine(tint, x, y)
                    for (k, value) in [l, c, l * l, l * c, c * c, detail * detail, detail * other].enumerated() { sums[k] += value / Float(size * size) }
                }
                return sums
            }
            func change(_ block: Int) -> [Float] {
                var m = [Float](repeating: 0, count: 7)
                for b in -1...1 { for a in -1...1 {
                    let share: Float = (a == 0 ? 0.5 : 0.25) * (b == 0 ? 0.5 : 0.25)
                    let row = min(max(block / across + b, 0), down - 1), column = min(max(block % across + a, 0), across - 1), near = blocks[row * across + column]
                    for k in 0..<7 { m[k] += near[k] * share }
                } }
                let both: Float = m[3] - m[0] * m[1], light: Float = max(m[2] - m[0] * m[0], 0) + 5, tint: Float = max(m[4] - m[1] * m[1], 0) + 1
                let slope: Float = min(max(both / light, -4), 4), sure: Float = min(both * both / (light * tint), 1)
                // Three paints in one block of a drawing, or iso-luminant cloth: colour that light doesn't explain.
                let rest: Float = (tint - 1) * (1 - sure) / 400, calm: Float = 1 / (1 + rest * rest)
                var close: Float = trust.map { min(sure * $0, 1) } ?? min(max((sure - 0.2) * 4, 0), 1)
                if trust == nil { close /= 1 + 2 * slope * slope * (1 - sure) }
                let gate: Float = trust == nil ? close * calm : calm, instead: Float = most * sure * gate
                let has: Float = slope * m[6] / (slope * slope * m[5] + least)
                let gone: Float = (1 - min(max(has, 0), 1)) * close, kept: Float = slope * gate
                return [kept * (1 + more * gone), kept * (sharp * gone) + slope * instead, instead]
            }
            let changes = (0..<across * down).map(change)
            // Between the middles of blocks, whose own is half a block after its beginning. Both pictures have the same middle.
            func block(_ at: Int, _ dots: Int, _ film: Int, _ place: Double, _ by: Double) -> Float {
                let there = Double(film) / 2 - 0.5 + (Double(at) - Double(dots) / 2 + 0.5) * by
                return Float((there / 2 - place - Double(size - 1) / 2) / Double(size))
            }
            var off: Float = 0, worst: Float = 0, changed: Float = 0
            for y in 0..<high { for x in 0..<to {
                let (u, v) = (block(x, to, width, place.across, step), block(y, high, height, place.down, stepDown ?? step)), (a, b) = (Int(u.rounded(.down)), Int(v.rounded(.down)))
                func near(_ k: Int) -> Float {
                    func one(_ i: Int, _ j: Int) -> Float { changes[min(max(b + j, 0), down - 1) * across + min(max(a + i, 0), across - 1)][k] }
                    let (p, q) = (u - Float(a), v - Float(b))
                    let above: Float = one(0, 0) * (1 - p) + one(1, 0) * p, below: Float = one(0, 1) * (1 - p) + one(1, 1) * p
                    return above * (1 - q) + below * q
                }
                var around: Float = 0
                for j in -1...1 { for i in -1...1 { around += dot(part, x + i, y + j) } }
                let at = y * to + x, l: Float = dot(0, x, y) - soft[at], detail: Float = soft[at] - softest[at], tint: Float = dot(part, x, y) - around / 9
                let more: Float = near(0) * l + near(1) * detail - near(2) * tint, wanted: Float = dot(part, x, y) + 512 + min(max(more, -60), 60), is_ = with[part][at]
                off += abs(is_ - wanted); worst = max(worst, abs(is_ - wanted)); changed += abs(is_ - without[part][at])
            } }
            let count = Float(to * high)
            #expect(off / count < 0.7 && worst < 5, "part \(part): \(off / count) of 1023, \(worst) at most")
            // Bars of any colour beside each other are what light explains least, so calm holds both drawings and live-action back.
            #expect(changed / count > 0.3, "part \(part): only \(changed / count) of 1023 were changed")
        }
    }

    /// Exact CPU reference for the dual-scale (2x2 + 4x4) guided HDR downscale follower in PPFollower.mm.
    private func followsMS(_ film: CVPixelBuffer, _ without: [[Float]], _ with: [[Float]], _ to: Int, _ high: Int, step: Double = 1.5868, stepDown: Double? = nil,
                           beside: Float, two: Float, besideDown: Float? = nil, twoDown: Float? = nil, sharper: Float, trust: Float?, place: (across: Double, down: Double)) throws {
        let own = try inTenBits(film), (width, height) = (CVPixelBufferGetWidth(film), CVPixelBufferGetHeight(film)), (half, low) = (width / 2, height / 2)
        func shares(_ place: Double) -> [Float] { place > 0 ? [0, 0.5, 0.5] : [0.25, 0.5, 0.25] }
        let (beyond, below) = (shares(place.across), shares(place.down))
        let light: [Float] = (0..<half * low).map { at in
            var sum: Float = 0
            for b in 0..<3 { for a in 0..<3 {
                let (x, y) = (min(max(at % half * 2 + a - 1, 0), width - 1), min(max(at / half * 2 + b - 1, 0), height - 1))
                sum += beyond[a] * below[b] * own[0][y * width + x]
            } }
            return sum - 512
        }
        let (w2, h2) = ((half + 1) / 2, (low + 1) / 2), (w4, h4) = ((w2 + 1) / 2, (h2 + 1) / 2)
        func nearTaps(_ b: Float, _ t: Float) -> [Float] { [t, b, 1 - 2 * (b + t), b, t] }
        let (lineA, lineD) = (nearTaps(beside, two), nearTaps(besideDown ?? beside, twoDown ?? two))
        let shown = [with[0], without[1], without[2]]
        func dot(_ part: Int, _ x: Int, _ y: Int) -> Float { shown[part][min(max(y, 0), high - 1) * to + min(max(x, 0), to - 1)] - 512 }
        let soft: [Float] = (0..<to * high).map { at in
            var sum: Float = 0
            for b in 0..<5 { for a in 0..<5 { sum += lineA[a] * lineD[b] * dot(0, at % to + a - 2, at / to + b - 2) } }
            return sum
        }
        let comp: Float = min(max((sharper - 1) / 0.30, 0), 1)
        func tentSolve(_ blk: [[Float]], _ bw: Int, _ bh: Int, _ x: Int, _ y: Int) -> (Float, Float, Float, Float, Float) {
            let here = blk[y * bw + x]
            var (m0, m1, vy, cyc, vc): (Float, Float, Float, Float, Float) = (0, 0, 0, 0, 0)
            for dy in -1...1 { for dx in -1...1 {
                let s: Float = (dx == 0 ? 0.5 : 0.25) * (dy == 0 ? 0.5 : 0.25)
                let p = blk[min(max(y + dy, 0), bh - 1) * bw + min(max(x + dx, 0), bw - 1)]
                let oy = p[0] - here[0], oc = p[1] - here[1]
                m0 += s * oy; m1 += s * oc; vy += s * (p[2] + oy * oy); cyc += s * (p[3] + oy * oc); vc += s * (p[4] + oc * oc)
            } }
            let mg = here[0] + m0, mt = here[1] + m1
            let lVar = max(vy - m0 * m0, 0) + 5, both = cyc - m0 * m1, tVar = max(vc - m1 * m1, 0) + 1
            let slope = min(max(both / lVar, -4), 4), sure = min(max(both * both / (lVar * tVar), 0), 1)
            let rest = (tVar - 1) * (1 - sure) / 400, calm = 1 / (1 + rest * rest)
            var close: Float = trust.map { min(sure * $0, 1) } ?? min(max((sure - 0.2) * 4, 0), 1)
            if trust == nil { close /= 1 + 2 * slope * slope * (1 - sure) }
            return (slope, sure, trust == nil ? close * calm : calm, mg, mt)
        }
        for part in 1...2 {
            func tint(_ x: Int, _ y: Int) -> Float { own[part][min(y, low - 1) * half + min(x, half - 1)] - 512 }
            func lit(_ x: Int, _ y: Int) -> Float { light[min(y, low - 1) * half + min(x, half - 1)] }
            var b2 = [[Float]](repeating: [0, 0, 0, 0, 0], count: w2 * h2)
            for y2 in 0..<h2 { for x2 in 0..<w2 {
                var (my, mc, yy, yc, cc): (Float, Float, Float, Float, Float) = (0, 0, 0, 0, 0)
                for j in 0..<2 { for i in 0..<2 {
                    let l = lit(x2 * 2 + i, y2 * 2 + j), c = tint(x2 * 2 + i, y2 * 2 + j)
                    my += l * 0.25; mc += c * 0.25; yy += l * l * 0.25; yc += l * c * 0.25; cc += c * c * 0.25
                } }
                b2[y2 * w2 + x2] = [my, mc, max(yy - my * my, 0), yc - my * mc, cc - mc * mc]
            } }
            var b4 = [[Float]](repeating: [0, 0, 0, 0, 0], count: w4 * h4), dn4 = [(Float, Float)](repeating: (0, 0), count: w4 * h4)
            for y4 in 0..<h4 { for x4 in 0..<w4 {
                let here = b2[min(y4 * 2, h2 - 1) * w2 + min(x4 * 2, w2 - 1)]
                var (m0, m1, vy, cyc, vc, d, n): (Float, Float, Float, Float, Float, Float, Float) = (0, 0, 0, 0, 0, 0, 0)
                for j in 0..<2 { for i in 0..<2 {
                    let p = b2[min(y4 * 2 + j, h2 - 1) * w2 + min(x4 * 2 + i, w2 - 1)]
                    let oy = p[0] - here[0], oc = p[1] - here[1]
                    m0 += 0.25 * oy; m1 += 0.25 * oc; vy += 0.25 * (p[2] + oy * oy); cyc += 0.25 * (p[3] + oy * oc); vc += 0.25 * (p[4] + oc * oc)
                    d += 0.25 * p[2]; n += 0.25 * p[3]
                } }
                b4[y4 * w4 + x4] = [here[0] + m0, here[1] + m1, max(vy - m0 * m0, 0), cyc - m0 * m1, vc - m1 * m1]
                dn4[y4 * w4 + x4] = (d, n)
            } }
            var c4 = [[Float]](repeating: [], count: w4 * h4)
            for y4 in 0..<h4 { for x4 in 0..<w4 {
                let (s4, r4, g4, mg4, mt4) = tentSolve(b4, w4, h4, x4, y4)
                var (d4, n4): (Float, Float) = (0, 0)
                for dy in -1...1 { for dx in -1...1 {
                    let s: Float = (dx == 0 ? 0.5 : 0.25) * (dy == 0 ? 0.5 : 0.25)
                    let dn = dn4[min(max(y4 + dy, 0), h4 - 1) * w4 + min(max(x4 + dx, 0), w4 - 1)]
                    d4 += s * dn.0; n4 += s * dn.1
                } }
                c4[y4 * w4 + x4] = [s4, r4, g4, mg4, mt4, d4, n4]
            } }
            func sample(_ grid: [[Float]], _ gw: Int, _ gh: Int, _ u: Float, _ v: Float, _ k: Int) -> Float {
                let a = Int(u.rounded(.down)), b = Int(v.rounded(.down)), p = u - Float(a), q = v - Float(b)
                func one(_ i: Int, _ j: Int) -> Float { grid[min(max(b + j, 0), gh - 1) * gw + min(max(a + i, 0), gw - 1)][k] }
                return (one(0, 0) * (1 - p) + one(1, 0) * p) * (1 - q) + (one(0, 1) * (1 - p) + one(1, 1) * p) * q
            }
            var raw2 = [[Float]](repeating: [], count: w2 * h2)
            for y2 in 0..<h2 { for x2 in 0..<w2 {
                let (s2, r2, g2s, mg2, mt2) = tentSolve(b2, w2, h2, x2, y2)
                let (u4, v4) = ((Float(x2) + 0.5) * 0.5 - 0.5, (Float(y2) + 0.5) * 0.5 - 0.5)
                let s4 = sample(c4, w4, h4, u4, v4, 0), r4 = sample(c4, w4, h4, u4, v4, 1), g4 = sample(c4, w4, h4, u4, v4, 2)
                let mg4 = sample(c4, w4, h4, u4, v4, 3), mt4 = sample(c4, w4, h4, u4, v4, 4), D4 = sample(c4, w4, h4, u4, v4, 5), N4 = sample(c4, w4, h4, u4, v4, 6)
                let w2v = min(max((r2 - r4) * 4, 0), 1)
                let slope = s4 + (s2 - s4) * w2v, gate = g4 + (g2s - g4) * w2v, mg = mg4 + (mg2 - mg4) * w2v, mt = mt4 + (mt2 - mt4) * w2v
                let s2D = slope * slope * D4
                let kept = min(max(slope * N4 / (s2D + 1e-4), 0), 1)
                let missClean = min(max(((1 - kept) * (D4 / (D4 + 2)) - 0.25) / 0.75, 0), 1)
                let has = min(max(slope * N4 / (s2D + 3), 0), 1)
                let missEnc = min(max((1 - has - 0.15) / 0.85, 0), 1)
                let g2 = min(max(max(missClean, comp) * gate, 0), 1)
                let slopeEff = slope * (1 + 1.3 * comp * missEnc * gate)
                raw2[y2 * w2 + x2] = [slopeEff * gate, slopeEff * g2, (mt - slopeEff * mg) * g2, g2]
            } }
            var coeff2 = [[Float]](repeating: [0, 0, 0, 0], count: w2 * h2)
            for y2 in 0..<h2 { for x2 in 0..<w2 {
                var sum: [Float] = [0, 0, 0, 0]
                for dy in -1...1 { for dx in -1...1 {
                    let s: Float = (dx == 0 ? 0.5 : 0.25) * (dy == 0 ? 0.5 : 0.25)
                    let r = raw2[min(max(y2 + dy, 0), h2 - 1) * w2 + min(max(x2 + dx, 0), w2 - 1)]
                    for k in 0..<4 { sum[k] += s * r[k] }
                } }
                coeff2[y2 * w2 + x2] = sum
            } }
            func coord(_ at: Int, _ dots: Int, _ film: Int, _ place: Double, _ by: Double) -> Float {
                let there = Double(film) / 2 - 0.5 + (Double(at) - Double(dots) / 2 + 0.5) * by
                return Float((there / 2 - place - 0.5) / 2)
            }
            var (off, worst, changed): (Float, Float, Float) = (0, 0, 0)
            for y in 0..<high { for x in 0..<to {
                let u = coord(x, to, width, place.across, step), v = coord(y, high, height, place.down, stepDown ?? step)
                let at = y * to + x, l = dot(0, x, y), ln = soft[at], dl = l - ln, c = dot(part, x, y)
                let k0 = sample(coeff2, w2, h2, u, v, 0), k1 = sample(coeff2, w2, h2, u, v, 1), k2 = sample(coeff2, w2, h2, u, v, 2), k3 = sample(coeff2, w2, h2, u, v, 3)
                let more = min(max(k0 * dl + k1 * ln + k2 - k3 * c, -120), 120), wanted = min(max((c + 512 + more).rounded(), 0), 1023), is_ = with[part][at]
                off += abs(is_ - wanted); worst = max(worst, abs(is_ - wanted)); changed += abs(is_ - without[part][at])
            } }
            let count = Float(to * high)
            #expect(off / count < 0.7 && worst < 5, "ms part \(part): \(off / count) of 1023, \(worst) at most")
            #expect(changed / count > 0.3, "ms part \(part): only \(changed / count) of 1023 were changed")
        }
    }

    /// The steps are worked out once and repeated, so what comes next has to be as good as the first of its own graph.
    @Test(arguments: [[], ShaderSet.anime4K(size: 1), ["FSRCNNX_x2_16-0-4-1.glsl"], ["SSimSuperRes.glsl"]])
    func theNextPictureIsNotTheOneBefore(set: [String]) throws {
        let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
        try #require(graph.prepare(set))
        let frames = try [drawing(320, 180), drawing(320, 180), drawing(200, 120), drawing(320, 180)]
        for frame in frames[1...] {
            // Every other row darker, so that it is another picture.
            CVPixelBufferLockBaseAddress(frame, [])
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, 0)).assumingMemoryBound(to: UInt8.self)
            for at in 0..<CVPixelBufferGetBytesPerRowOfPlane(frame, 0) * CVPixelBufferGetHeight(frame) { start[at] = start[at] / 2 + 20 }
            CVPixelBufferUnlockBaseAddress(frame, [])
        }
        var seen = [[Float16]]()
        for (index, frame) in (frames + [frames[0]]).enumerated() {
            graph.bypass = index == 3
            let (luma, chroma) = try planes(frame), shown = try texture(.rgba16Float, 512, 288), commands = try #require(queue.makeCommandBuffer())
            #expect(graph.encodeVideo(luma, chroma: chroma, as: SMPVVideoOf(frame), to: shown, command: commands), Comment(rawValue: graph.failure ?? ""))
            commands.commit()
            commands.waitUntilCompleted()
            var dots = [Float16](repeating: 0, count: 512 * 288 * 4)
            shown.getBytes(&dots, bytesPerRow: 512 * 8, from: MTLRegionMake2D(0, 0, 512, 288), mipmapLevel: 0)
            seen.append(dots)
            #expect(dots == (try draw(frame, index == 3 ? [] : set, nil, to: 512, 288)), "picture \(index)")
        }
        #expect(seen[0] != seen[1] && seen[0] == seen[4])
    }

    /// Where only a mouth moves, only that is drawn, and the picture is the one that comes from drawing all of it.
    @Test(arguments: [0, 1, 2, 3], [1024, 1280]) func onlyWhatChangedIsDrawn(size: Int, width: Int) throws {
        let set = ShaderSet.anime4K(size: size), height = width * 9 / 16
        let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
        try #require(graph.prepare(set), Comment(rawValue: graph.failure ?? ""))
        try #require(graph.reach < 64)
        let areas = [PPArea(x: 288, y: 160, width: 64, height: 32), PPArea(x: 0, y: 0, width: 32, height: 32), PPArea(x: 608, y: 320, width: 32, height: 40)]
        let before = try drawing(640, 360), after = try drawing(640, 360), other = try drawing(640, 360)
        for (frame, places) in [(after, areas), (other, [PPArea(x: 0, y: 0, width: 640, height: 360)])] {
            CVPixelBufferLockBaseAddress(frame, [])
            defer { CVPixelBufferUnlockBaseAddress(frame, []) }
            for plane in 0..<2 {
                let start = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRowOfPlane(frame, plane)
                for place in places {
                    for y in Int(place.y) / (plane + 1)..<Int(place.y + place.height) / (plane + 1) { for x in Int(place.x)..<Int(place.x + place.width) { start[y * row + x] = 255 - start[y * row + x] } }
                }
            }
        }
        func draw(_ frame: CVPixelBuffer, _ parts: [PPArea]?, on shown: MTLTexture) throws -> [Float16] {
            graph.areas = parts.map { parts in parts.withUnsafeBytes { Data($0) } }
            let (luma, chroma) = try planes(frame), commands = try #require(queue.makeCommandBuffer())
            #expect(graph.encodeVideo(luma, chroma: chroma, as: SMPVVideoOf(frame), to: shown, command: commands), Comment(rawValue: graph.failure ?? ""))
            commands.commit()
            commands.waitUntilCompleted()
            #expect(commands.error == nil)
            var dots = [Float16](repeating: 0, count: width * height * 4)
            shown.getBytes(&dots, bytesPerRow: width * 8, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
            return dots
        }
        let shown = try texture(.rgba16Float, width, height), spare = try texture(.rgba16Float, width, height)
        let whole = try draw(after, nil, on: spare), old = try draw(before, nil, on: shown)
        // What the steps in between leave behind is from quite another picture.
        _ = try draw(other, nil, on: spare)
        let part = try draw(after, areas, on: shown)
        #expect(part == whole, "\(zip(part, whole).map { abs(Float($0) - Float($1)) }.max() ?? 0) apart")
        #expect(part != old)
        // Far from there nothing is touched.
        shown.replace(region: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0, withBytes: [Float16](repeating: 7, count: width * height * 4), bytesPerRow: width * 8)
        let alone = try draw(after, areas, on: shown)
        #expect(alone[(height * 2 / 3 * width + width / 4) * 4] == 7)
        #expect(Double(alone.filter { $0 == 7 }.count) > Double(alone.count) * 0.4)
        #expect(graph.part > 0.05 && graph.part < 0.7, "\(graph.part)")
        // The same where the neural engine does the lower rows.
        guard size > 1 else { return }
        for from in [40, 170, 300] {
            _ = try draw(before, nil, on: shown)
            graph.larger = try lower(after, set, from: from)
            let both = try draw(after, areas, on: shown)
            graph.larger = nil
            let most = zip(both, whole).map { abs(Float($0) - Float($1)) }.max() ?? 1
            #expect(most < 0.004 && graph.part < 0.8, "\(most) apart from row \(from), \(graph.part) of the work")
        }
    }

    /// Anime4K makes a picture smaller before a second network enlarges it again. Without a second one that only costs detail.
    @Test func nothingIsMadeSmallerForNothing() throws {
        let frame = try drawing(160, 90), set = ["Anime4K_Upscale_CNN_x2_M.glsl", "Anime4K_AutoDownscalePre_x4.glsl"]
        #expect(try draw(frame, set, nil, to: 448, 252) == draw(frame, [set[0]], nil, to: 448, 252))
        let more = set + ["Anime4K_Upscale_CNN_x2_S.glsl"]
        #expect(try draw(frame, more, nil, to: 448, 252) != draw(frame, [more[0], more[2]], nil, to: 448, 252))
    }

    /// While the neural engine gets ready only its own network is left out.
    @Test func waitsForTheNeuralEngineWithoutItsNetwork() throws {
        let frame = try drawing(320, 180), set = ShaderSet.anime4K(size: 3)
        let waiting = try draw(frame, set, nil, waits: true, to: 512, 288)
        let without = try draw(frame, set.filter { !$0.contains("Restore_CNN") }, nil, to: 512, 288)
        #expect(waiting == without)
        #expect(apart(waiting, try draw(frame, set, nil, to: 512, 288)) > 0.002)
    }

    /// The lower rows of a picture as the neural engine hands them over, but restored by the shader.
    private func lower(_ frame: CVPixelBuffer, _ set: [String], from: Int) throws -> SMPVLarger {
        let width = CVPixelBufferGetWidth(frame), height = CVPixelBufferGetHeight(frame), margin = 4, above = 8
        let restored = try draw(frame, [set[1]], nil, to: width, height)
        let across = width + margin * 2, rows = height - from + above + margin
        // What lies around the part is never looked at.
        var planes = [Float16](repeating: 7, count: across * rows * 3)
        for colour in 0..<3 {
            for y in from..<height { for x in 0..<width { planes[((y - from + above) + colour * rows) * across + x + margin] = restored[(y * width + x) * 4 + colour] } }
        }
        let part = try texture(.r16Float, across, rows * 3), larger = SMPVLarger()
        part.replace(region: MTLRegionMake2D(0, 0, across, rows * 3), mipmapLevel: 0, withBytes: planes, bytesPerRow: across * 2)
        (larger.luma, larger.width, larger.height, larger.scale) = (part, UInt(width), UInt(height), 1)
        (larger.rows, larger.margin, larger.from, larger.above) = (UInt(rows), UInt(margin), UInt(from), UInt(above))
        return larger
    }

    /// The lower rows restored elsewhere and the others here are the same picture as all of them here, also right where they meet.
    @Test(arguments: [2, 3], [37, 96, 150]) func aPictureInTwoPartsIsTheSame(size: Int, from: Int) throws {
        let (width, height) = (320, 180), frame = try drawing(width, height), set = ShaderSet.anime4K(size: size), larger = try lower(frame, set, from: from)
        let two = try draw(frame, set, larger, to: 512, 288), one = try draw(frame, set, nil, to: 512, 288)
        let most = zip(two, one).map { abs(Float($0) - Float($1)) }.max() ?? 1
        #expect(most < 0.004, "\(most)")
        // And the part does come from there.
        let part = try #require(larger.luma), across = part.width, rows = part.height
        part.replace(region: MTLRegionMake2D(0, 0, across, rows), mipmapLevel: 0, withBytes: [Float16](repeating: 0.5, count: across * rows), bytesPerRow: across * 2)
        let other = try draw(frame, set, larger, to: 512, 288), seam = from * 288 / height, row = 512 * 4
        #expect(other[..<((seam - 24) * row)] == one[..<((seam - 24) * row)])
        #expect(apart(Array(other[((seam + 24) * row)...]), Array(one[((seam + 24) * row)...])) > 0.05)
    }

    /// The picture has to be the one that the shaders draw, only from elsewhere. All of it, or the lower part.
    @Test(.enabled(if: SMPVFrameStage.engineSpeed > 0), arguments: [ShaderSet.anime4K(size: 2), ShaderSet.anime4K(size: 2, soft: true), ShaderSet.anime4K(size: 3), ShaderSet.anime4K(size: 3, soft: true)], [1, 0.5])
    func theNeuralEngineDrawsTheSameAnime4K(set: [String], share: Double) async throws {
        try await compareWithTheNeuralEngine(set, share: share, film: (640, 360), screen: (1024, 576))
    }

    /// Colour that comes with the brightness is as large as the film. Each of its dots has to land where the film's own dot is.
    @Test func colourFromANetworkComesToItsPlace() throws {
        let (width, height) = (128, 72), frame = try drawing(width, height), larger = SMPVLarger()
        CVBufferSetAttachment(frame, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        let light = try texture(.r16Float, width * 2, height * 2), tint = try texture(.r16Float, width, height * 2)
        light.replace(region: MTLRegionMake2D(0, 0, width * 2, height * 2), mipmapLevel: 0, withBytes: [Float16](repeating: 0.5, count: width * height * 4), bytesPerRow: width * 4)
        func blue(_ x: Double, _ y: Double) -> Double { 0.1 * sin(x / 9) + 0.001 * y }
        func red(_ x: Double, _ y: Double) -> Double { 0.1 * cos(y / 7) - 0.001 * x }
        // It has to stay near the film's own colour. That goes up and down around it here, and not evenly, so that taking the film's would be seen.
        CVPixelBufferLockBaseAddress(frame, [])
        let own = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, 1)).assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRowOfPlane(frame, 1)
        for y in 0..<height / 2 {
            for x in 0..<width {
                let across = Double(x / 2 * 2), down = Double(y * 2) + 0.5, value = (x % 2 == 0 ? blue(across, down) : red(across, down)) + (x / 2 % 2 == 0 ? -0.015 : 0.04)
                own[y * row + x] = UInt8((128 + 224 * value).rounded())
            }
        }
        CVPixelBufferUnlockBaseAddress(frame, [])
        let dots = (0..<height * 2).flatMap { y in (0..<width).map { x in Float16(y < height ? blue(Double(x), Double(y)) : red(Double(x), Double(y - height))) } }
        tint.replace(region: MTLRegionMake2D(0, 0, width, height * 2), mipmapLevel: 0, withBytes: dots, bytesPerRow: width * 2)
        (larger.luma, larger.width, larger.height, larger.scale) = (light, UInt(width * 2), UInt(height * 2), 1)
        (larger.tint, larger.tintRows) = (tint, UInt(height))
        // With the shader's place taken by the network alone, and with bands smoothed before it.
        for (names, to) in [(["ArtCNN_C4F16_Film.glsl"], 200), (["ArtCNN_C4F16_Film.glsl"], 128), (["Deband", "ArtCNN_C4F16_Film.glsl"], 200)] {
            let high = to * 9 / 16, drawn = try draw(frame, names, larger, to: to, high)
            var most = 0.0
            for y in 8..<high - 8 {
                for x in 8..<to - 8 {
                    let across = (Double(x) + 0.5) * Double(width) / Double(to) - 0.5, down = (Double(y) + 0.5) * Double(height) / Double(high) - 0.5, at = (y * to + x) * 4
                    most = max(most, abs(Double(drawn[at]) - 0.5 - 1.5748 * red(across, down)), abs(Double(drawn[at + 2]) - 0.5 - 1.8556 * blue(across, down)))
                }
            }
            #expect(most < 0.01, "\(names) to \(to): \(most)")
        }
        // A shader for colour works on the film's own instead.
        let names = ["ArtCNN_C4F16_Film.glsl", "KrigBilateral.glsl"], with = try draw(frame, names, larger, to: 200, 112)
        larger.tint = nil
        #expect(with == (try draw(frame, names, larger, to: 200, 112)))
        // Where a film has its colour on the upper row (TopLeft), what the network makes lies a quarter of a dot higher and must be brought back.
        larger.tint = tint
        CVBufferSetAttachment(frame, kCVImageBufferChromaLocationTopFieldKey, kCVImageBufferChromaLocation_TopLeft, .shouldPropagate)
        let topDots = (0..<height * 2).flatMap { y in (0..<width).map { x in Float16(y < height ? blue(Double(x), Double(y) - 0.25) : red(Double(x), Double(y - height) - 0.25)) } }
        tint.replace(region: MTLRegionMake2D(0, 0, width, height * 2), mipmapLevel: 0, withBytes: topDots, bytesPerRow: width * 2)
        let topDrawn = try draw(frame, ["ArtCNN_C4F16_Film.glsl"], larger, to: 200, 112)
        var topMost = 0.0
        for y in 8..<104 {
            for x in 8..<192 {
                let across = (Double(x) + 0.5) * Double(width) / 200 - 0.5, down = (Double(y) + 0.5) * Double(height) / 112 - 0.5, at = (y * 200 + x) * 4
                topMost = max(topMost, abs(Double(topDrawn[at]) - 0.5 - 1.5748 * red(across, down)), abs(Double(topDrawn[at + 2]) - 0.5 - 1.8556 * blue(across, down)))
            }
        }
        #expect(topMost < 0.012, "TopLeft tint off by \(topMost)")
    }

    /// Skin with a red line down and one across it, or other paints, both three dots wide in light that is twice as large as the film and has hard edges, as the
    /// network for anime draws it. The film has a mean of every four of those dots, and stores colour as films do. Beside the light lies something else, which nobody should see.
    private func redLines(_ paints: [[Float]] = [[240, 200, 175], [150, 30, 40]], thick: Int = 3) throws -> (film: CVPixelBuffer, larger: SMPVLarger) {
        let (width, height, more) = (192, 108, 16)
        // Light from 0 to 1, and blue and red around zero.
        let values: [[Float]] = paints.map { paint in
            let r: Float = paint[0] / 255, g: Float = paint[1] / 255, b: Float = paint[2] / 255, y: Float = 0.2126 * r + 0.7152 * g + 0.0722 * b
            return [y, (b - y) / 1.8556, (r - y) / 1.5748]
        }
        func drawn(_ x: Int, _ y: Int, _ part: Int) -> Float { values[(131..<131 + thick).contains(x) || (61..<61 + thick).contains(y) ? 1 : 0][part] }
        func filmed(_ x: Int, _ y: Int, _ part: Int) -> Float {
            let (a, b) = (min(max(x, 0), width - 1) * 2, y * 2)
            let above: Float = drawn(a, b, part) + drawn(a + 1, b, part), below: Float = drawn(a, b + 1, part) + drawn(a + 1, b + 1, part)
            return (above + below) / 4
        }
        let film = try drawing(width, height), larger = SMPVLarger()
        CVBufferSetAttachment(film, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        CVPixelBufferLockBaseAddress(film, [])
        let light = try #require(CVPixelBufferGetBaseAddressOfPlane(film, 0)).assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRowOfPlane(film, 0)
        for y in 0..<height { for x in 0..<width { light[y * row + x] = UInt8((16 + 219 * filmed(x, y, 0)).rounded()) } }
        let colour = try #require(CVPixelBufferGetBaseAddressOfPlane(film, 1)).assumingMemoryBound(to: UInt8.self), line = CVPixelBufferGetBytesPerRowOfPlane(film, 1)
        for y in 0..<height / 2 {
            for x in 0..<width / 2 {
                for part in 1...2 {
                    // On every other dot of light, from those on both sides as well, and between two rows.
                    var sum: Float = 0
                    for down in 0..<2 { sum += filmed(x * 2 - 1, y * 2 + down, part) + 2 * filmed(x * 2, y * 2 + down, part) + filmed(x * 2 + 1, y * 2 + down, part) }
                    colour[y * line + x * 2 + part - 1] = UInt8((128 + 224 * sum / 8).rounded())
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        let across = width * 2 + more, rows = height * 2 + more, crisp = try texture(.r16Float, across, rows)
        var dots = [Float16](repeating: 7, count: across * rows)
        for y in 0..<height * 2 { for x in 0..<width * 2 { dots[y * across + x] = Float16(drawn(x, y, 0)) } }
        crisp.replace(region: MTLRegionMake2D(0, 0, across, rows), mipmapLevel: 0, withBytes: dots, bytesPerRow: across * 2)
        (larger.luma, larger.width, larger.height, larger.scale) = (crisp, UInt(width * 2), UInt(height * 2), 1)
        larger.leads = true
        return (film, larger)
    }

    /// Colour of the film is half as large, so red lies beside a crisp line as well. It goes after the line at any size, also where the older way has nothing to do.
    /// With anti-ringed Lanczos chroma, red beside the line without the step is already down to 1.3 at 302x170 (from 2.4 with Catmull-Rom), and the step
    /// brings it further down to ~1.0, and to ~0.8 and ~1.0 at 384x216 and 480x270.
    @Test(arguments: [(302, 170, 0.85 as Float), (384, 216, 0.25), (480, 270, 0.25)]) func colourGoesAfterTheCrispLinesOfAnime(size: (to: Int, high: Int, most: Float)) throws {
        let (to, high, most) = size, (film, larger) = try redLines(), names = ["ArtCNN_C4F16_Anime.glsl"]
        // Of 255, how much more red than green there is than in the skin.
        func red(_ dots: [Float16], _ x: Int, _ y: Int) -> Float { (Float(dots[(y * to + x) * 4]) - Float(dots[(y * to + x) * 4 + 1])) * 255 - 40 }
        let middle: Float = 132.5 * Float(to) / 384, rows = high * 3 / 4..<high * 19 / 20
        func beside(_ dots: [Float16]) -> Float {
            var sum: Float = 0, count: Float = 0
            for y in rows {
                for x in 0..<to {
                    let far: Float = abs(Float(x) + 0.5 - middle)
                    guard far >= 3, far <= 6.5 else { continue }
                    (sum, count) = (sum + abs(red(dots, x, y)), count + 1)
                }
            }
            return sum / count
        }
        let plain = try draw(film, names, larger, drawn: true, to: to, high), led = try draw(film, names, larger, follows: true, drawn: true, to: to, high)
        #expect(beside(led) < beside(plain) * most && beside(led) < 2, "\(beside(plain)) beside the line without it, \(beside(led)) with it")
        let (faint, strong) = (red(plain, Int(middle), rows.lowerBound) + 40, red(led, Int(middle), rows.lowerBound) + 40)
        #expect(strong > faint * 1.2 && strong < 145, "the line was \(faint) and is \(strong)")
        // Far from the lines nothing changes, and neither does light anywhere.
        var flat: Float = 0, light: Float = 0
        for y in 0..<high {
            for x in 0..<to {
                let at = (y * to + x) * 4, off: [Float] = (0..<3).map { Float(led[at + $0]) - Float(plain[at + $0]) }
                let sum: Float = 0.2126 * off[0] + 0.7152 * off[1] + 0.0722 * off[2]
                light = max(light, abs(sum))
                if x < to / 6, y < high / 10 { flat = max(flat, abs(off[0]), abs(off[1]), abs(off[2])) }
            }
        }
        #expect(flat < 0.001 && light < 0.002, "\(flat) in flat places, \(light) in light")
        // It compares the light that is shown, also when a shader had that in its hands or when it is stored in another way.
        let same = try own("//!HOOK LUMA\n//!BIND HOOKED\n//!DESC same\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n", "same.glsl")
        let passed = try draw(film, names + [same], larger, follows: true, drawn: true, to: to, high)
        #expect(beside(passed) < beside(plain) * most, "\(beside(passed)) beside the line after a shader")
        let crisp = try #require(larger.luma), (across, down) = (crisp.width, crisp.height), halved = try texture(.r16Float, across, down)
        var dots = [Float16](repeating: 0, count: across * down)
        crisp.getBytes(&dots, bytesPerRow: across * 2, from: MTLRegionMake2D(0, 0, across, down), mipmapLevel: 0)
        for at in dots.indices { dots[at] = dots[at] / 2 + 0.125 }
        halved.replace(region: MTLRegionMake2D(0, 0, across, down), mipmapLevel: 0, withBytes: dots, bytesPerRow: across * 2)
        (larger.luma, larger.scale, larger.offset) = (halved, 2, -0.25)
        let again = try draw(film, names, larger, follows: true, drawn: true, to: to, high)
        #expect(beside(again) < beside(plain) * most, "\(beside(again)) beside the line from light with another scale")
    }

    /// Light on a thin black line in something green falls so far that colour would go past grey, and the line would be purple: by 6, 14 and 14 of 255 at
    /// these sizes, from the kernels themselves on a processor. The film's colour alone leaves it 48 too green.
    @Test(arguments: [(302, 170), (384, 216), (480, 270)]) func blackLinesOnGreenDontTurnPurple(size: (to: Int, high: Int)) throws {
        let (to, high) = size, (film, larger) = try redLines([[120, 170, 110], [20, 24, 18]], thick: 1), names = ["ArtCNN_C4F16_Anime.glsl"]
        // Of 255, how much more red and blue than green there is.
        func purple(_ dots: [Float16], _ at: Int) -> Float {
            let r = Float(dots[at * 4]), g = Float(dots[at * 4 + 1]), b = Float(dots[at * 4 + 2])
            return ((r + b) / 2 - g) * 255
        }
        let plain = try draw(film, names, larger, drawn: true, to: to, high), led = try draw(film, names, larger, follows: true, drawn: true, to: to, high)
        let line = high * 3 / 4 * to + Int(131.5 * Float(to) / 384), most = (0..<to * high).map { purple(led, $0) }.max() ?? 0
        #expect(most < 1, "\(most) more red and blue than green")
        #expect(purple(plain, line) < -40 && purple(led, line) > -8, "the line was \(purple(plain, line)) and is \(purple(led, line))")
    }

    /// Only for what that network drew: not for light from elsewhere, not for real people, and not where a shader works on the whole picture later. There it is as it was.
    @Test(arguments: [(302, 170), (576, 324)]) func onlyThatNetworkLeadsColour(size: (to: Int, high: Int)) throws {
        let (to, high) = size, (film, larger) = try redLines(), names = ["ArtCNN_C4F16_Anime.glsl"], whole = names + ["SSimSuperRes.glsl"]
        func seen(_ leads: Bool, _ names: [String], drawn: Bool = true) throws -> [Float16] {
            larger.leads = leads
            return try draw(film, names, larger, follows: true, drawn: drawn, to: to, high)
        }
        let before = try seen(false, names), without = try draw(film, names, larger, drawn: true, to: to, high)
        #expect(try seen(true, names) != before)
        #expect(try seen(true, names, drawn: false) == seen(false, names, drawn: false))
        #expect(try seen(true, whole) == seen(false, whole))
        // The older way reaches 2.5 times (PPFollower's Larger table), so at three times the size it doesn't run.
        #expect((before == without) == (to == 576))
        // Colour from a network is the network's, as with the one for films.
        let tint = try texture(.r16Float, 192, 216)
        tint.replace(region: MTLRegionMake2D(0, 0, 192, 216), mipmapLevel: 0, withBytes: [Float16](repeating: 0.01, count: 192 * 216), bytesPerRow: 384)
        (larger.tint, larger.tintRows) = (tint, 108)
        #expect(try seen(true, names) == seen(false, names))
    }

    /// PPlay's own networks for films and for anime make brightness and colour in one go. The one for films is much like what the graphics chip draws
    /// without it, and closer in colour. The one for anime is another network than its shader, which is smaller, so it may be further from that.
    @Test(.enabled(if: SMPVFrameStage.engineSpeed > 0), arguments: [("ArtCNN_C4F16_Film", 0.008 as Float), ("ArtCNN_C4F16_Anime", 0.03), ("ArtCNN_C4F16_Anime_S2", 0.03), ("ArtCNN_C4F16_Anime_S1", 0.03),
                                                                     ("ArtCNN_C4F16_Anime_B1", 0.03), ("ArtCNN_C4F16_Anime_B2", 0.03)], [(640, 360), (1920, 1080), (1280, 536)])
    func theNeuralEngineMakesTheColourToo(network: (name: String, limit: Float), size: (Int, Int)) async throws {
        let (width, height) = size, frame = try drawing(width, height), set = [network.name + ".glsl"], name = try #require(SMPVFrameStage.engine(for: set))
        CVBufferSetAttachment(frame, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        // The same picture with ten bits goes in by another way.
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
                            [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        let ten = try #require(made)
        for buffer in [frame, ten] { CVPixelBufferLockBaseAddress(buffer, []) }
        for plane in 0..<2 {
            let from = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self), to = try #require(CVPixelBufferGetBaseAddressOfPlane(ten, plane)).assumingMemoryBound(to: UInt16.self)
            for y in 0..<height / (plane + 1) {
                for x in 0..<width { to[y * CVPixelBufferGetBytesPerRowOfPlane(ten, plane) / 2 + x] = UInt16(from[y * CVPixelBufferGetBytesPerRowOfPlane(frame, plane) + x]) << 8 }
            }
        }
        for buffer in [frame, ten] { CVPixelBufferUnlockBaseAddress(buffer, []) }
        CVBufferSetAttachment(ten, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        let to = width * 5 / 4, high = height * 5 / 4, here = try draw(frame, set, nil, to: to, high), flat = try draw(frame, [], nil, to: to, high)
        var seen = [[Float16]]()
        for (picture, bits) in [(frame, Int32(8)), (ten, 10)] {
            var why: NSString?
            let stage = try #require(SMPVFrameStage(name: name, width: Int32(width), height: Int32(height), bits: bits, device: device, limit: 10_000, reason: &why), Comment(rawValue: "\(why ?? "")"))
            let larger: SMPVLarger? = await withCheckedContinuation { answer in
                DispatchQueue.main.async { stage.enlarge(picture, time: .zero) { answer.resume(returning: $0) } }
            }
            let result = try #require(larger)
            // The film's own colour is closer than what the network for anime makes of it.
            #expect(result.leads == name.contains("Anime"))
            if name.contains("Anime") { #expect(result.tint == nil) } else { #expect(result.tint != nil && result.tintRows >= UInt(height)) }
            seen.append(try draw(frame, set, result, to: to, high))
            print("PPlay: \(name) of \(width) by \(height) in \(bits) bits took \(stage.milliseconds) ms, \(apart(seen.last!, here)) from the shader")
        }
        #expect(seen.allSatisfy { $0.allSatisfy(\.isFinite) })
        #expect(apart(seen[0], seen[1]) < 0.0015, "\(apart(seen[0], seen[1])) between eight and ten bits")
        #expect(apart(seen[0], here) < network.limit && apart(seen[0], here) > 0.0001, "\(apart(seen[0], here)) from the shader")
        // Beyond the picture the network sees zeros. Once that drew a green line around every film (0.56 here; sharpening alone makes 0.2, and up to 0.35
        // with the boldest lines, inside too).
        var most: Float = 0, inside: Float = 0
        for y in 0..<high {
            for x in 0..<to {
                let far = min(x, y, to - 1 - x, high - 1 - y)
                guard far < 2 || far > 8 else { continue }
                for part in 0..<3 {
                    let off = abs(Float(seen[0][(y * to + x) * 4 + part]) - Float(flat[(y * to + x) * 4 + part]))
                    if far < 2 { most = max(most, off) } else { inside = max(inside, off) }
                }
            }
        }
        print("PPlay: \(name) of \(width) by \(height) is \(most) from plain sizing at most at the edge, \(inside) inside")
        #expect(most < max(0.3, inside * 1.15), "\(most) at the edge, \(inside) inside")
        // Red and blue stay apart, and nothing is moved or turned. What the network for anime makes is kept as bright as the film (PPKeeper.h); its shader draws
        // a little darker than that, so there the film itself is asked.
        let right = name.contains("Anime") ? flat : here
        for part in 0..<3 {
            // Added up in Double: past a million, each sum in Float is rounded to an eighth.
            let one = stride(from: part, to: right.count, by: 4).map { Double(seen[0][$0]) }, other = stride(from: part, to: right.count, by: 4).map { Double(right[$0]) }
            #expect(abs(one.reduce(0, +) - other.reduce(0, +)) / Double(one.count) < 0.004, "colour \(part) as bright as before")
        }
    }

    /// All five places of "Lines" are one network, and its stage becomes another one of them while it runs.
    @Test(.enabled(if: SMPVFrameStage.engineSpeed > 0)) func theSliderMakesLinesDeeperWhileTheNetworkRuns() async throws {
        let (width, height) = (640, 360), frame = try drawing(width, height)
        // Dark lines, two dots of the film thick, on light grey.
        CVPixelBufferLockBaseAddress(frame, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, plane)).assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRowOfPlane(frame, plane)
            for y in 0..<height / (plane + 1) { for x in 0..<width { start[y * row + x] = plane == 1 ? 128 : y % 24 == 10 || y % 24 == 11 ? 90 : 190 } }
        }
        CVPixelBufferUnlockBaseAddress(frame, [])
        CVBufferSetAttachment(frame, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        let sets = ["_S2", "_S1", "", "_B1", "_B2"].map { ["ArtCNN_C4F16_Anime\($0).glsl"] }, names = try sets.map { try #require(SMPVFrameStage.engine(for: $0)) }
        var why: NSString?
        let stage = try #require(SMPVFrameStage(name: names[0], width: Int32(width), height: Int32(height), bits: 8, device: device, limit: 10_000, reason: &why), Comment(rawValue: "\(why ?? "")"))
        #expect(!stage.becomes("Neural engine ArtCNN_C4F16_Film") && stage.name == names[0])
        var lines = [Double](), between = [Double]()
        for (set, name) in zip(sets, names) {
            let larger: SMPVLarger? = await withCheckedContinuation { answer in
                DispatchQueue.main.async {
                    let became = stage.becomes(name)
                    stage.enlarge(frame, time: .zero) { answer.resume(returning: became ? $0 : nil) }
                }
            }
            let seen = try draw(frame, set, try #require(larger), to: width * 2, height * 2)
            func mean(_ row: Int) -> Double {
                let from = (row + 48 * 7) * width * 2
                var sum = 0.0
                for x in 200..<width * 2 - 200 { sum += Double(seen[(from + x) * 4 + 1]) }
                return sum / Double(width * 2 - 400)
            }
            lines.append((mean(21) + mean(22)) / 2); between.append(mean(45))
        }
        print("PPlay: lines from the softest place to the boldest: \(lines), and between them \(between)")
        for (soft, bold) in zip(lines, lines.dropFirst()) { #expect(bold < soft - 0.005, "\(lines)") }
        #expect(between.allSatisfy { abs($0 - between[0]) < 0.004 }, "\(between)")
    }

    /// Where only a mouth or an arm is new, the network for anime makes one or two windows of the picture. They have to be what it makes of the whole picture,
    /// and the rest stays what it was.
    @Test(.enabled(if: SMPVFrameStage.engineSpeed > 0), arguments: [(1920, 1080), (1280, 536), (1440, 1080)], [8, 10])
    func theNetworkMakesOnlyWhatIsNew(size: (Int, Int), bits: Int) async throws {
        let (width, height) = size, before = try drawing(width, height, bits: bits), name = try #require(SMPVFrameStage.engine(for: ["ArtCNN_C4F16_Anime.glsl"]))
        var why: NSString?
        func stage() throws -> SMPVFrameStage {
            try #require(SMPVFrameStage(name: name, width: Int32(width), height: Int32(height), bits: Int32(bits), device: device, limit: 10_000, reason: &why), Comment(rawValue: "\(why ?? "")"))
        }
        let parts = try stage(), whole = try stage()
        #expect(!parts.hasWindows)
        let small = try #require(parts.forWindows())
        func enlarged(_ stage: SMPVFrameStage, _ frame: CVPixelBuffer, _ windows: [Int32] = [], on base: CVPixelBuffer? = nil) async throws -> [Float16] {
            nonisolated(unsafe) let stage = stage, frame = frame, base = base
            let larger: SMPVLarger? = await withCheckedContinuation { answer in
                DispatchQueue.main.async {
                    if let base {
                        stage.enlarge(frame, windows: windows.withUnsafeBytes { Data($0) }, on: base) { answer.resume(returning: $0) }
                    } else {
                        stage.enlarge(frame, time: .zero) { answer.resume(returning: $0) }
                    }
                }
            }
            let made = try #require(larger), light = try #require(made.luma)
            #expect(made.width == width * 2 && made.height == height * 2 && made.leads)
            var dots = [Float16](repeating: 0, count: width * height * 4)
            light.getBytes(&dots, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width * 2, height * 2), mipmapLevel: 0)
            return dots
        }
        await MainActor.run { parts.useWindows(of: small) }
        let first = try await enlarged(parts, before), same = try await enlarged(whole, before)
        #expect(zip(first, same).allSatisfy { abs($0 - $1) < 0.002 })
        // In the middle, in the upper left corner, and at the lower right edge. Each number of a window: where it begins, and the part that is taken from it.
        let (across, down) = ((Int((width + 15) & ~15) / 2 + 32 + 15) & ~15, (Int((height + 15) & ~15) / 2 + 32 + 15) & ~15)
        for places in [[(width / 2, height / 2)], [(0, 0), ((width - 160) & ~31, (height - 96) & ~31)]] {
            let after = try drawing(width, height, bits: bits, changed: places)
            let windows = places.map { place in
                let from = (max(0, place.0 & ~31 - 16), max(0, place.1 & ~31 - 16)), to = (min(width, place.0 & ~31 + 208), min(height, place.1 & ~31 + 144))
                let begin = (min(max(0, from.0 - 32) & ~15, (width + 15) & ~15 - across), min(max(0, from.1 - 32) & ~15, (height + 15) & ~15 - down))
                return [begin.0, begin.1, from.0, from.1, to.0 - from.0, to.1 - from.1].map(Int32.init)
            }
            _ = try await enlarged(parts, before)
            let some = try await enlarged(parts, after, windows.flatMap { $0 }, on: before), all = try await enlarged(whole, after)
            // And once more on that, back to the first drawing.
            let back = try await enlarged(parts, before, windows.flatMap { $0 }, on: after)
            var most: Float = 0, sum: Double = 0, beyond: Float = 0, changed: Float = 0, returned: Float = 0, count = 0
            for y in 0..<height * 2 {
                for x in 0..<width * 2 {
                    let at = y * width * 2 + x, isIn = windows.contains { x / 2 >= $0[2] && x / 2 < $0[2] + $0[4] && y / 2 >= $0[3] && y / 2 < $0[3] + $0[5] }
                    let off = abs(Float(some[at]) - Float(all[at]))
                    if isIn { (most, sum, count) = (max(most, off), sum + Double(off), count + 1) } else { beyond = max(beyond, off) }
                    changed = max(changed, abs(Float(all[at]) - Float(first[at])))
                    returned = max(returned, abs(Float(back[at]) - Float(first[at])))
                }
            }
            print("PPlay: \(width) by \(height) in \(bits) bits, \(places.count) windows: \(sum / Double(count)) from the whole picture, at most \(most), and \(beyond) beyond them. Changed by \(changed), \(returned) after that")
            #expect(changed > 0.3, "something is new")
            #expect(most < 0.03 && sum / Double(count) < 0.001 && beyond < 0.02 && returned < 0.03)
        }
        // Not on a picture that it never had: then all of it is made.
        let other = try drawing(width, height, bits: bits, changed: [(64, 64)]), anew = try await enlarged(parts, other, [0, 0, 0, 0, 16, 16], on: other), right = try await enlarged(whole, other)
        #expect(zip(anew, right).allSatisfy { abs($0 - $1) < 0.002 })
    }

    /// The same as `drawing`, in eight or ten bits, and with something new in these places, 160 by 96 dots large.
    private func drawing(_ width: Int, _ height: Int, bits: Int, changed places: [(Int, Int)] = []) throws -> CVPixelBuffer {
        let eight = try drawing(width, height)
        var made: CVPixelBuffer? = eight
        if bits == 10 {
            CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
                                [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        }
        let frame = try #require(made)
        CVPixelBufferLockBaseAddress(eight, [])
        if bits == 10 { CVPixelBufferLockBaseAddress(frame, []) }
        for plane in 0..<2 {
            let from = try #require(CVPixelBufferGetBaseAddressOfPlane(eight, plane)).assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRowOfPlane(eight, plane), step = plane + 1
            for place in places {
                let (left, top) = (place.0 & ~31, place.1 & ~31)
                for y in top / step..<min(height, top + 96) / step {
                    for x in left..<min(width, left + 160) {
                        let (u, v) = (Double(x - left - 80) / 80, Double(y * step - top - 48) / 48), far = u * u + v * v
                        if far < 1 { from[y * row + x] = plane == 1 ? (x % 2 == 0 ? 110 : 160) : far > 0.8 ? 25 : 210 }
                    }
                }
            }
            guard bits == 10, let to = CVPixelBufferGetBaseAddressOfPlane(frame, plane)?.assumingMemoryBound(to: UInt16.self) else { continue }
            for y in 0..<height / step { for x in 0..<width { to[y * CVPixelBufferGetBytesPerRowOfPlane(frame, plane) / 2 + x] = UInt16(from[y * row + x]) << 8 } }
        }
        if bits == 10 { CVPixelBufferUnlockBaseAddress(frame, []) }
        CVPixelBufferUnlockBaseAddress(eight, [])
        CVBufferSetAttachment(frame, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
        return frame
    }

    /// A large film is cut into more pieces, and this one is a little less wide than most.
    @Test(.enabled(if: SMPVFrameStage.engineSpeed > 0), arguments: [2, 3]) func theNeuralEngineDrawsTheSameLargeFilm(size: Int) async throws {
        try await compareWithTheNeuralEngine(ShaderSet.anime4K(size: size), share: 0.8, film: (1888, 1062), screen: (2360, 1328))
    }

    private func compareWithTheNeuralEngine(_ set: [String], share: Double, film: (Int, Int), screen: (Int, Int)) async throws {
        let frame = try drawing(film.0, film.1), name = try #require(SMPVFrameStage.engine(for: set))
        var why: NSString?
        let made = SMPVFrameStage(name: name, width: Int32(film.0), height: Int32(film.1), bits: 8, share: share, device: device, limit: 10_000, reason: &why)
        let stage = try #require(made, Comment(rawValue: "\(why ?? "")"))
        #expect(share == 1 ? stage.share == 1 : abs(stage.share - share) < 0.1)
        let larger: SMPVLarger? = await withCheckedContinuation { answer in
            DispatchQueue.main.async { stage.enlarge(frame, time: .zero) { answer.resume(returning: $0) } }
        }
        try #require(larger != nil)
        let (width, height) = screen, step = max(1, width / 1000)
        let there = try draw(frame, set, larger, to: width, height), here = try draw(frame, set, nil, to: width, height)
        let plain = try draw(frame, [], nil, to: width, height)
        // At the very edge of the film the two see something else beyond it.
        var most: Float = 0, sum: Float = 0, count: Float = 0
        for y in stride(from: 32, to: height - 32, by: step) {
            for x in 32..<width - 32 {
                for colour in 0..<3 {
                    let at = (y * width + x) * 4 + colour, apart = abs(Float(there[at]) - Float(here[at]))
                    (most, sum, count) = (max(most, apart), sum + apart, count + 1)
                }
            }
        }
        print("PPlay: \(name) with \(stage.share) of the picture is \(sum / count) from the shaders, at most \(most), and took \(stage.milliseconds) ms")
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

    /// Drawn between two dots, a film is softer than what the shaders made. Only the 13-inch iPad was spared of that.
    @Test(arguments: [(2420, 1668), (2752, 2064), (3024, 1890), (2556, 1179), (1728, 1117), (1001, 777)])
    func aFilmIsDrawnOnWholeDots(width: Int, height: Int) {
        for film in [CGSize(width: 1920, height: 1080), CGSize(width: 1920, height: 804), CGSize(width: 1440, height: 1080)] {
            for gravity in [AVLayerVideoGravity.resizeAspect, .resizeAspectFill, .resize] {
                let all = CGSize(width: width, height: height), place = SMPVEnhancedHDR.dots(of: film, in: all, gravity: gravity)
                #expect(place == CGRect(x: place.minX.rounded(), y: place.minY.rounded(), width: place.width.rounded(), height: place.height.rounded()))
                #expect(abs(place.midX - all.width / 2) <= 1 && abs(place.midY - all.height / 2) <= 1)
                #expect(gravity == .resize ? place.size == all : abs(place.width / place.height - film.width / film.height) < 0.01)
                #expect(gravity != .resizeAspect || place.width <= all.width && place.height <= all.height)
            }
        }
        #expect(SMPVEnhancedHDR.dots(of: CGSize(width: 1920, height: 1080), in: CGSize(width: 2420, height: 1668), gravity: .resizeAspect)
            == CGRect(x: 0, y: 153, width: 2420, height: 1361))
    }

    /// A drawing that stays is stored anew for every picture, so its values change a little. What moves, however small, is another picture.
    @Test(arguments: [false, true]) func aDrawingThatStaysIsRecognised(isDeep: Bool) throws {
        let width = 1280, height = 720
        func picture(_ change: (_ x: Int, _ y: Int) -> Int) throws -> CVPixelBuffer {
            var made: CVPixelBuffer?
            CVPixelBufferCreate(nil, width, height, isDeep ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, nil, &made)
            let picture = try #require(made)
            CVPixelBufferLockBaseAddress(picture, [])
            defer { CVPixelBufferUnlockBaseAddress(picture, []) }
            for plane in 0..<2 {
                let base = try #require(CVPixelBufferGetBaseAddressOfPlane(picture, plane)), row = CVPixelBufferGetBytesPerRowOfPlane(picture, plane)
                for y in 0..<height / (plane + 1) {
                    for x in 0..<width {
                        let value = 100 + (x / 40 + y / 40) % 5 * 20 + (plane == 0 ? change(x, y) : 0)
                        if isDeep { (base + y * row).storeBytes(of: UInt16(value << 8), toByteOffset: x * 2, as: UInt16.self) }
                            else { (base + y * row).storeBytes(of: UInt8(value), toByteOffset: x, as: UInt8.self) }
                    }
                }
            }
            return picture
        }
        let first = try picture { _, _ in 0 }
        func isSame(_ change: (Int, Int) -> Int) throws -> (drawn: Bool, filmed: Bool) {
            let next = try picture(change)
            return (SMPVEnhancedHDR.repeats(next, of: first, drawn: true), SMPVEnhancedHDR.repeats(next, of: first, drawn: false))
        }
        let same = try isSame { _, _ in 0 }, stored = try isSame { x, y in (x * 31 + y * 17) % 11 == 0 ? (x % 2 == 0 ? 1 : -1) : 0 }
        #expect(same.drawn && same.filmed)
        #expect(stored.drawn && !stored.filmed)
        // A mouth far away, the last corner of the picture, a fade of one step, and grain.
        #expect(try !isSame { x, y in (600..<608).contains(x) && (300..<304).contains(y) ? 40 : 0 }.drawn)
        #expect(try !isSame { x, y in x >= width - 6 && y >= height - 6 ? 30 : 0 }.drawn)
        #expect(try !isSame { _, _ in 1 }.drawn)
        #expect(try !isSame { x, y in (x * 31 + y * 17) % 7 - 3 }.drawn)
    }
}
