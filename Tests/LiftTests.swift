import AVFoundation
import Metal
import Testing
@testable import PPlay

/// Ordinary films in HDR, drawn on a real graphics chip.
@Suite(.serialized) @MainActor struct LiftTests {
    private let width = 256, height = 128

    /// The last of these pictures as it is drawn, after all of them were measured.
    private func draw(_ pictures: [[Float16]], with lift: SMPVLift, original: Bool = false, width: Int = 256) throws -> [Float16] {
        let height = (pictures.last?.count ?? 0) / width / 4
        let device = try #require(MTLCreateSystemDefaultDevice()), queue = try #require(device.makeCommandQueue())
        let commands = try #require(queue.makeCommandBuffer())
        func texture() throws -> MTLTexture {
            let about = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba16Float, width: width, height: height, mipmapped: false)
            (about.usage, about.storageMode) = ([.shaderRead, .renderTarget], .shared)
            return try #require(device.makeTexture(descriptor: about))
        }
        let screen = try texture()
        var film = screen
        for (index, dots) in pictures.enumerated() {
            if index == 0 || dots != pictures[index - 1] {
                film = try texture()
                film.replace(region: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0, withBytes: dots, bytesPerRow: width * 8)
            }
            lift.measure(film, on: commands)
        }
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = screen
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].storeAction = .store
        let encoder = try #require(commands.makeRenderCommandEncoder(descriptor: pass))
        lift.prepare(encoder, original: original)
        encoder.setFragmentTexture(film, index: 0)
        encoder.setFragmentBytes([UInt32](repeating: 0, count: 9), length: 36, index: 1)     // no colours of the viewer's
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        commands.commit()
        commands.waitUntilCompleted()
        #expect(commands.error == nil)
        var seen = [Float16](repeating: 0, count: width * height * 4)
        screen.getBytes(&seen, bytesPerRow: width * 8, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        return seen
    }

    /// A bright sky in eight bits, where each step is 120 dots wide, with a thin line through it.
    @Test func skiesHaveNoSteps() throws {
        let lift = try #require(SMPVLift(device: try #require(MTLCreateSystemDefaultDevice())))
        (lift.peak, lift.room, lift.converts) = (10, 10, true)
        let width = 960, height = 128
        let sky = (0..<width * height).flatMap { at -> [Float16] in
            let light = Float16(at / width == 20 ? 200 : 215 + at % width / 120) / 255
            return [light, light, light, 1]
        }
        /// How far the dots just left of an edge are from those just right of it, next to a whole step.
        func edge(_ dots: [Float16]) -> Float {
            func column(_ x: Int) -> Float { (40..<height).reduce(0) { $0 + Float(dots[($1 * width + x) * 4]) } }
            return abs(column(480) - column(479)) / abs(column(540) - column(420))
        }
        let before = try draw([sky], with: lift, width: width)
        lift.eightBits = true
        let after = try draw([sky], with: lift, width: width)
        #expect(edge(before) > 0.6 && edge(after) < 0.35, "\(edge(before)), then \(edge(after))")
        // The line stays.
        #expect((0..<width).allSatisfy { abs(before[(20 * width + $0) * 4] - after[(20 * width + $0) * 4]) < 0.06 })
    }

    /// The same for a film that stays as it is, after Anime4K or another shader. No dot changes by more than a step and a half, so a line stays.
    @Test func skiesHaveNoStepsWithoutHDREither() throws {
        let device = try #require(MTLCreateSystemDefaultDevice()), queue = try #require(device.makeCommandQueue())
        let draws = try #require(SMPVEnhancedHDR.drawing("enhance", as: .rgba16Float, on: device)), width = 960, height = 128
        let sky = (0..<width * height).flatMap { at -> [Float16] in
            let light = Float16(at / width == 20 ? 30 : 40 + at % width / 120) / 255
            return [light, light, light, 1]
        }
        func draw(step: Float) throws -> [Float] {
            let about = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba16Float, width: width, height: height, mipmapped: false)
            (about.usage, about.storageMode) = ([.shaderRead, .renderTarget], .shared)
            let film = try #require(device.makeTexture(descriptor: about)), screen = try #require(device.makeTexture(descriptor: about))
            film.replace(region: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0, withBytes: sky, bytesPerRow: width * 8)
            let commands = try #require(queue.makeCommandBuffer()), pass = MTLRenderPassDescriptor()
            pass.colorAttachments[0].texture = screen
            pass.colorAttachments[0].storeAction = .store
            let encoder = try #require(commands.makeRenderCommandEncoder(descriptor: pass))
            encoder.setRenderPipelineState(draws)
            encoder.setFragmentTexture(film, index: 0)
            encoder.setFragmentBytes([UInt32(5)], length: 4, index: 0)
            encoder.setFragmentBytes([UInt32](repeating: 0, count: 9), length: 36, index: 1)
            encoder.setFragmentBytes([step], length: 4, index: 2)
            encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            encoder.endEncoding()
            commands.commit()
            commands.waitUntilCompleted()
            #expect(commands.error == nil)
            var seen = [Float16](repeating: 0, count: width * height * 4)
            screen.getBytes(&seen, bytesPerRow: width * 8, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
            return stride(from: 0, to: seen.count, by: 4).map { Float(seen[$0]) * 255 }
        }
        func edge(_ dots: [Float]) -> Float {
            func column(_ x: Int) -> Float { (40..<height).reduce(0) { $0 + dots[$1 * width + x] } / Float(height - 40) }
            return abs(column(480) - column(479))
        }
        let before = try draw(step: 0), after = try draw(step: 2.1 / 255)
        #expect(edge(before) > 0.7 && edge(after) < 0.35, "\(edge(before)), then \(edge(after))")
        #expect((0..<width).allSatisfy { abs(after[20 * width + $0] - 30) < 1.6 })
    }

    /// Grain leaves a grey as bright as it was, is another in the next picture, and stays out of black.
    @Test func grainIsLikeAFilms() throws {
        let device = try #require(MTLCreateSystemDefaultDevice()), queue = try #require(device.makeCommandQueue())
        let draws = try #require(SMPVEnhancedHDR.drawing("enhance", as: .rgba16Float, on: device)), side = 256
        func draw(_ light: Float16, grain: Float, picture: UInt32) throws -> [Double] {
            let about = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba16Float, width: side, height: side, mipmapped: false)
            (about.usage, about.storageMode) = ([.shaderRead, .renderTarget], .shared)
            let film = try #require(device.makeTexture(descriptor: about)), screen = try #require(device.makeTexture(descriptor: about))
            film.replace(region: MTLRegionMake2D(0, 0, side, side), mipmapLevel: 0, withBytes: [Float16](repeating: light, count: side * side * 4), bytesPerRow: side * 8)
            let commands = try #require(queue.makeCommandBuffer()), pass = MTLRenderPassDescriptor()
            pass.colorAttachments[0].texture = screen
            pass.colorAttachments[0].storeAction = .store
            let encoder = try #require(commands.makeRenderCommandEncoder(descriptor: pass))
            encoder.setRenderPipelineState(draws)
            encoder.setFragmentTexture(film, index: 0)
            encoder.setFragmentBytes([UInt32(5)], length: 4, index: 0)
            encoder.setFragmentBytes([0, 0, 0, 0, 0, 0, 0, grain.bitPattern, picture], length: 36, index: 1)
            encoder.setFragmentBytes([Float(0)], length: 4, index: 2)
            encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            encoder.endEncoding()
            commands.commit()
            commands.waitUntilCompleted()
            #expect(commands.error == nil)
            var seen = [Float16](repeating: 0, count: side * side * 4)
            screen.getBytes(&seen, bytesPerRow: side * 8, from: MTLRegionMake2D(0, 0, side, side), mipmapLevel: 0)
            return stride(from: 1, to: seen.count, by: 4).map { Double(seen[$0]) }
        }
        func spread(_ dots: [Double]) -> (mean: Double, far: Double) {
            let mean = dots.reduce(0, +) / Double(dots.count)
            return (mean, (dots.reduce(0) { $0 + ($1 - mean) * ($1 - mean) } / Double(dots.count)).squareRoot())
        }
        let none = try draw(0.5, grain: 0, picture: 1), one = try draw(0.5, grain: 0.02, picture: 1), next = try draw(0.5, grain: 0.02, picture: 2)
        #expect(spread(none).far < 0.001 && abs(spread(one).mean - 0.5) < 0.001 && abs(spread(one).far - 0.02) < 0.002, "\(spread(one))")
        let both = zip(one, next).map { ($0 - 0.5) * ($1 - 0.5) }.reduce(0, +) / Double(one.count) / 0.0004
        #expect(abs(both) < 0.03, "as good as nothing in common: \(both)")
        #expect(try spread(draw(0, grain: 0.02, picture: 1)).far < 0.001)
    }

    /// What the screen gets for a picture in one colour with a box in another in its middle, 1 being ordinary white. Grain makes
    /// every second dot of the box brighter and the others darker, and `next` is the dot beside the middle. The picture may come
    /// after one with another ground, and may have been there for a while.
    private func shown(_ box: [Float], on ground: [Float] = [0, 0, 0], share: Int = 8, peak: Double = 2, room: Double = 8, original: Bool = false, converts: Bool = false,
                       isDrawn: Bool = true, recipe: HDRRecipe? = nil, grain: Float = 0, after earlier: [Float]? = nil, pictures: Int = 1,
                       in space: CFString = CGColorSpace.itur_709) throws -> (box: [Float], ground: [Float], next: [Float]) {
        let lift = try #require(SMPVLift(device: try #require(MTLCreateSystemDefaultDevice())))
        (lift.peak, lift.room, lift.converts, lift.drawn) = (peak, room, converts, isDrawn)
        let recipe = recipe ?? (isDrawn ? .anime : .others)
        (lift.recipe, lift.tints) = (recipe.engine, recipe.tints)
        lift.useColours(of: try #require(CGColorSpace(name: space)))
        let across = width / 2 - width / share / 2 ..< width / 2 + width / share / 2, down = height / 2 - height / share / 2 ..< height / 2 + height / share / 2
        func film(ground: [Float]) -> [Float16] {
            (0..<width * height).flatMap { at -> [Float16] in
                let more = (at % width + at / width) % 2 == 0 ? grain : -grain
                return ((across.contains(at % width) && down.contains(at / width) ? box.map { $0 + more } : ground) + [1]).map { Float16($0) }
            }
        }
        let seen = try draw((earlier.map { [film(ground: $0)] } ?? []) + [[Float16]](repeating: film(ground: ground), count: pictures), with: lift, original: original)
        func dot(_ x: Int, _ y: Int) -> [Float] { (0..<3).map { Float(seen[(y * width + x) * 4 + $0]) } }
        return (dot(width / 2, height / 2), dot(2, 2), dot(width / 2 + 1, height / 2))
    }

    /// The same colour as the system converts it.
    private func plain(_ colour: [Float], in space: CFString = CGColorSpace.itur_709) throws -> [Float] {
        let film = try #require(CGColorSpace(name: space)), screen = try #require(CGColorSpace(name: CGColorSpace.extendedLinearDisplayP3))
        let from = try #require(CGColor(colorSpace: film, components: colour.map { CGFloat($0) } + [1]))
        let to = try #require(from.converted(to: screen, intent: .relativeColorimetric, options: nil))
        return try #require(to.components).prefix(3).map { Float($0) }
    }

    private func apart(_ one: [Float], _ other: [Float]) -> Float { zip(one, other).map { abs($0 - $1) }.max() ?? 1 }

    /// Skin in shade, sky, grass, greys: they stay as the system shows them, drawn or filmed.
    @Test(arguments: [CGColorSpace.itur_709, CGColorSpace.sRGB, CGColorSpace.itur_2020])
    func whatIsNotBrightStays(space: CFString) throws {
        for colour in [[0, 0, 0], [0.05, 0.05, 0.05], [0.2, 0.2, 0.2], [0.5, 0.4, 0.3], [0.1, 0.3, 0.6], [0.43, 0.66, 0.27], [0.6, 0.6, 0.6]] as [[Float]] {
            for isDrawn in [true, false] {
                #expect(apart(try shown(colour, peak: 3.2, isDrawn: isDrawn, in: space).box, try plain(colour, in: space)) < 0.004, "\(colour)")
            }
        }
    }

    @Test func lightsGoAboveWhite() throws {
        #expect(apart(try shown([1, 1, 1]).box, [2, 2, 2]) < 0.05)
        #expect(apart(try shown([1, 1, 1], peak: 3.2).box, [3.2, 3.2, 3.2]) < 0.08)
        // Fire keeps its colour and gets brighter.
        let fire: [Float] = [1, 0.59, 0.12], more = try shown(fire).box, was = try plain(fire)
        let times = more[0] / was[0]
        #expect(times > 1.3 && times < 2)
        #expect(apart(more, was.map { $0 * times }) < 0.02)
    }

    /// A lamp may shine and a snowfield may not, and skin hardly changes in a close-up.
    @Test func largeBrightAreasGetLess() throws {
        let lamp = try shown([1, 1, 1]).box[0], snow = try shown([1, 1, 1], share: 1).box[0]
        #expect(snow > 1.2 && snow < 1.5 && lamp > snow + 0.4)
        let skin: [Float] = [1, 0.88, 0.78]
        #expect(try shown(skin, on: skin).box[0] / plain(skin)[0] < 1.25)
    }

    /// Never more than the screen can show, or bright tones would run into each other.
    @Test func theScreenSetsTheLimit() throws {
        #expect(apart(try shown([1, 1, 1], room: 1.4).box, [1.4, 1.4, 1.4]) < 0.04)
        #expect(try shown([0.95, 0.95, 0.95], room: 1.4).box[0] < 1.3)
        #expect(apart(try shown([1, 1, 1], room: 1).box, [1, 1, 1]) < 0.01)
        #expect(apart(try shown([1, 1, 1], original: true).box, [1, 1, 1]) < 0.01)
    }

    /// What films that exist in both have in HDR for these greys, in nits. Here 1 is 100 nits.
    @Test(arguments: [(HDRRecipe.anime, true), (.others, true), (.others, false)]) func looksLikeAnHDRRelease(recipe: HDRRecipe, isDrawn: Bool) throws {
        let dim: [Float] = [0.2, 0.2, 0.2], steps: [Float] = [0.1, 0.2, 0.3, 0.5, 0.6, 0.7, 0.8, 0.9, 1]
        let all: [Float] = recipe.kind == .anime ? [0.631, 2.9, 7.07, 21.8, 32.5, 45.6, 61.2, 79.3, 100] : [0.749, 3.42, 8.51, 30.6, 53.3, 91.9, 158, 268, 450]
        for (step, nits) in zip(steps, all) {
            let seen = try shown([step, step, step], on: dim, peak: 10, room: 1, converts: true, isDrawn: isDrawn, recipe: recipe).box[0] * 100
            #expect(abs(seen / nits - 1) < 0.05, "\(step): \(seen)")
            #expect(abs(recipe.light(step) * 100 / nits - 1) < 0.01, "\(step): \(recipe.light(step))")
        }
    }

    /// A title that went its own way is drawn by its own figures.
    @Test(arguments: [true, false]) func aTitleHasItsOwnRecipe(isDrawn: Bool) throws {
        let own = HDRRecipe(kind: .title, gamma: 2.3, base: 0.85, shade: 0.02, foot: 0.13, white: 4, power: 2.7)
        for step in [0.2, 0.5, 0.8, 1] as [Float] {
            let seen = try shown([step, step, step], on: [0.2, 0.2, 0.2], peak: 10, converts: true, isDrawn: isDrawn, recipe: own).box[0]
            #expect(abs(seen / own.light(step) - 1) < 0.05, "\(step): \(seen)")
        }
    }

    /// On top of its figures it has a table of 13 steps of red, of green and of blue. This one changes only what is full of red.
    @Test(arguments: [true, false]) func aTitleHasItsOwnColours(isDrawn: Bool) throws {
        let plain = HDRRecipe(kind: .title, gamma: 2.4, base: 1, shade: 0, foot: 1, white: 0, power: 1)
        var own = plain
        let plenty: [Int8] = [64, 0, -32], nothing: [Int8] = [0, 0, 0]
        var table: [Int8] = []
        for step in 0..<13 * 13 * 13 { table += step % 13 == 12 ? plenty : nothing }
        own.tints = table.withUnsafeBytes { Data($0) }
        func times(_ colour: [Float], original: Bool = false) throws -> [Float] {
            let both = try [own, plain].map { try shown(colour, on: [0.2, 0.2, 0.2], peak: 10, original: original, converts: true, isDrawn: isDrawn, recipe: $0).box }
            return zip(both[0], both[1]).map { $0 / $1 }
        }
        func more(_ step: Float) -> Float { exp(step / 127) }
        let red: [Float] = [more(64), 1, more(-32)], half: [Float] = [more(32), 1, more(-16)]
        #expect(apart(try times([1, 0.6, 0.6]), red) < 0.02)
        // Halfway from the last step but one.
        #expect(apart(try times([0.9583, 0.6, 0.6]), half) < 0.02)
        for other in [[0.6, 1, 0.6], [0.6, 0.6, 1], [0.9, 0.9, 0.9]] as [[Float]] { #expect(apart(try times(other), [1, 1, 1]) < 0.01) }
        #expect(apart(try times([1, 0.6, 0.6], original: true), [1, 1, 1]) < 0.01)
    }

    @Test func releasesHoldNothingBackAndKeepColours() throws {
        // A lamp, a flash that fills the screen, the names at the end, and a lamp in front of a bright wall.
        let lamp = try shown([1, 1, 1], on: [0.2, 0.2, 0.2], peak: 10, converts: true, isDrawn: false).box[0]
        #expect(abs(lamp - 4.5) < 0.05)
        for other in [try shown([1, 1, 1], share: 1, peak: 10, converts: true, isDrawn: false), try shown([1, 1, 1], share: 16, peak: 10, converts: true, isDrawn: false),
                      try shown([1, 1, 1], on: [0.84, 0.84, 0.84], peak: 10, converts: true, isDrawn: false)] { #expect(abs(other.box[0] / lamp - 1) < 0.01) }
        #expect(apart(try shown([0.5, 0.4, 0.3], peak: 10, original: true, converts: true).box, try plain([0.5, 0.4, 0.3])) < 0.004)
        // Red is that of ordinary video, and skin keeps its colour.
        let red = try shown([0.6, 0, 0], peak: 10, converts: true).box, usual = try plain([1, 0, 0])
        #expect(apart(red.map { $0 / red[0] }, usual.map { $0 / usual[0] }) < 0.01)
        let skin = try shown([0.6, 0.48, 0.4], peak: 10, converts: true, isDrawn: false).box, matrix = try [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map { try plain($0) }
        let wanted = (0..<3).map { row in zip([0.6, 0.48, 0.4] as [Float], matrix).reduce(Float(0)) { $0 + pow($1.0, 2.4) * $1.1[row] } }
        #expect(apart(skin.map { $0 / skin[0] }, wanted.map { $0 / wanted[0] }) < 0.01)
    }

    /// A lamp stays as bright as it was when the wall behind it slowly gets brighter, and changes at once with a cut.
    @Test func aSceneStaysSteady() throws {
        let grey: [Float] = [0.78, 0.78, 0.78], light: [Float] = [0.84, 0.84, 0.84], dark: [Float] = [0.16, 0.16, 0.16]
        func lamp(on ground: [Float], after earlier: [Float]? = nil, pictures: Int = 1) throws -> Float {
            try shown([1, 1, 1], on: ground, peak: 3.2, after: earlier, pictures: pictures).box[0]
        }
        let before = try lamp(on: grey), later = try lamp(on: light)
        try #require(later < before * 0.85, "or this would say nothing")
        #expect(abs(try lamp(on: light, after: grey) / before - 1) < 0.08)
        #expect(abs(try lamp(on: light, after: grey, pictures: 72) / later - 1) < 0.02)
        #expect(abs(try lamp(on: grey, after: light) / later - 1) < 0.05)
        #expect(abs(try lamp(on: light, after: dark) / later - 1) < 0.01, "a cut")
    }

    /// Bright skin, a white shirt by day and a red dress hardly change in what was filmed, and lamps do.
    @Test func whatWasFilmedIsTreatedWithCare() throws {
        for colour in [[0.88, 0.74, 0.65], [0.85, 0.84, 0.82], [0.85, 0.12, 0.12]] as [[Float]] {
            let (filmed, was) = (try shown(colour, peak: 1.7, isDrawn: false).box, try plain(colour))
            #expect(filmed[0] / was[0] < 1.08, "\(colour)")
        }
        #expect(apart(try shown([1, 1, 1], peak: 1.7, isDrawn: false).box, [1.7, 1.7, 1.7]) < 0.05)
    }

    @Test func grainStaysAsFineAsItWas() throws {
        let fine: Float = 0.02, was = try plain([0.92 + fine, 0.92 + fine, 0.92 + fine])[0] / plain([0.92 - fine, 0.92 - fine, 0.92 - fine])[0]
        let filmed = try shown([0.92, 0.92, 0.92], peak: 2.6, isDrawn: false, grain: fine), drawn = try shown([0.92, 0.92, 0.92], peak: 2.6, grain: fine)
        #expect(filmed.box[0] > 1.05, "it is lifted")
        #expect(abs(filmed.box[0] / filmed.next[0] - was) < 0.015)
        #expect(drawn.box[0] / drawn.next[0] > was + 0.04, "or this would say nothing")
    }

    @Test(arguments: [(true, HDRRecipe.anime), (true, .others), (false, .others)]) func brighterStaysBrighter(isDrawn: Bool, recipe: HDRRecipe) throws {
        var last: Float = -1
        for step in stride(from: Float(0), through: 1, by: 0.05) {
            let now = try shown([step, step, step], peak: 3.2, isDrawn: isDrawn).box[0]
            #expect(now > last)
            last = now
        }
        last = -1
        for step in stride(from: Float(0), through: 1, by: 0.05) {
            let now = try shown([step, step, step], on: [0.2, 0.2, 0.2], peak: 10, converts: true, isDrawn: isDrawn, recipe: recipe).box[0]
            #expect(now > last)
            last = now
        }
    }

    // MARK: Over Apple's player

    /// Two seconds of a white box on dark grey.
    private func clip() async throws -> URL {
        let file = FileManager.default.temporaryDirectory.appending(path: "lift-\(UUID().uuidString).mp4")
        let writer = try AVAssetWriter(outputURL: file, fileType: .mp4)
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: 640, AVVideoHeightKey: 360,
            AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                                        AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2]])
        let frames = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA, kCVPixelBufferWidthKey as String: 640, kCVPixelBufferHeightKey as String: 360])
        writer.add(input)
        try #require(writer.startWriting())
        writer.startSession(atSourceTime: .zero)
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, 640, 360, kCVPixelFormatType_32BGRA, nil, &made)
        let frame = try #require(made)
        CVPixelBufferLockBaseAddress(frame, [])
        let row = CVPixelBufferGetBytesPerRow(frame), dots = try #require(CVPixelBufferGetBaseAddress(frame)).assumingMemoryBound(to: UInt8.self)
        for y in 0..<360 { for x in 0..<640 { for c in 0..<4 { dots[y * row + x * 4 + c] = c == 3 || (280..<360).contains(x) && (150..<210).contains(y) ? 255 : 60 } } }
        CVPixelBufferUnlockBaseAddress(frame, [])
        for number in 0..<48 {
            while !input.isReadyForMoreMediaData { try await Task.sleep(for: .milliseconds(5)) }
            try #require(frames.append(frame, withPresentationTime: CMTime(value: CMTimeValue(number), timescale: 24)))
        }
        input.markAsFinished()
        await writer.finishWriting()
        try #require(writer.status == .completed)
        return file
    }

    /// The whole way: the film's layer, the measuring, the room of the screen, and a saved picture, which is an ordinary one.
    @Test(arguments: [(HDRLift.natural, false), (.release, false), (.release, true)]) func aFilmIsDrawnInHDR(lift: HDRLift, hasShaders: Bool) async throws {
        let converts = lift == .release
        let file = try await clip()
        defer { try? FileManager.default.removeItem(at: file) }
        let surface = AppleSurface(frame: CGRect(x: 0, y: 0, width: 640, height: 360)), player = AVPlayer(url: file)
        #if os(macOS)
        let window = NSWindow(contentRect: surface.frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = surface
        try TestWindow.show(window)
        defer { window.orderOut(nil) }
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        try #require(windows.first).addSubview(surface)
        defer { surface.removeFromSuperview() }
        #endif
        surface.video.player = player
        surface.place()
        player.isMuted = true
        player.actionAtItemEnd = .pause
        func wait(_ what: Comment, until done: () -> Bool) async throws {
            let start = ContinuousClock.now
            while !done() {
                try #require(ContinuousClock.now - start < .seconds(20), what)
                try await Task.sleep(for: .milliseconds(20))
            }
        }
        try await wait("the film") { player.currentItem?.status == .readyToPlay }
        let renderer = SMPVEnhancedHDR()
        (renderer.standard, renderer.bits, renderer.fps, renderer.lift) = (true, 8, 24, lift.peak(isDrawn: true))
        renderer.converts = converts
        renderer.drawn = true
        renderer.room = { 1.5 }
        #if os(macOS)
        renderer.view = surface
        #endif
        var failed = false
        try #require(renderer.start(above: surface.video, scale: hasShaders ? 2 : 1) { failed = true })
        defer { renderer.stop() }
        // The whole way, with Max running before the lift.
        let shaders = hasShaders ? ShaderSet.anime4K(size: 3) : []
        renderer.applyChain(shaders)
        player.play()
        try await wait("a picture") { renderer.displaying || failed }
        try await wait("all the room there is") { renderer.liftedTo > 1.49 || failed }
        #expect(renderer.chain == shaders)
        #expect(!failed && (converts ? renderer.liftedTo == 10 : renderer.liftedTo <= 1.5))
        let layer = try #require(renderer.layers.first as? CAMetalLayer)
        #expect(layer.wantsExtendedDynamicRangeContent && layer.pixelFormat == .rgba16Float)
        // Not every device has it, and the layer needn't keep it there.
        #expect((layer.edrMetadata != nil) == converts || !CAEDRMetadata.isAvailable)
        let picture: CGImage? = await withCheckedContinuation { answer in
            if !renderer.takePicture({ answer.resume(returning: $0) }) { answer.resume(returning: nil) }
        }
        let saved = try #require(picture)
        #expect(saved.width == (hasShaders ? 1280 : 640) && saved.bitsPerComponent == 8)
        var dots = [UInt8](repeating: 0, count: 640 * 360 * 4)
        let page = try #require(CGContext(data: &dots, width: 640, height: 360, bitsPerComponent: 8, bytesPerRow: 2560,
                                          space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
        page.draw(saved, in: CGRect(x: 0, y: 0, width: 640, height: 360))
        #expect(dots[(180 * 640 + 320) * 4] > 245 && dots[(20 * 640 + 20) * 4] < 90)
    }
}
