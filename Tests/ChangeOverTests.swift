import AVFoundation
import CoreImage
import ImageIO
import Testing
#if os(iOS)
import UIKit
#else
import AppKit
#endif
@testable import PPlay

/// How PPlay's own picture takes over from Apple's and goes again, and films that only Apple's picture shows upright.
@MainActor @Suite(.serialized) struct ChangeOverTests {
    private static let films = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films")
    private static let place = CGRect(x: 0, y: 0, width: 960, height: 540)

    /// A film in Apple's player on the screen, and what draws over it.
    @MainActor private final class Stage {
        let player: AVPlayer, layer: AVPlayerLayer
        private(set) var drawing = SMPVEnhancedHDR()
        private(set) var failed = false
        #if os(iOS)
        private let window = UIWindow(frame: ChangeOverTests.place)
        #else
        private let window = NSWindow(contentRect: ChangeOverTests.place, styleMask: .borderless, backing: .buffered, defer: false)
        #endif

        init(_ film: String) throws {
            player = AVPlayer(url: ChangeOverTests.films.appending(path: film))
            layer = AVPlayerLayer(player: player)
            player.isMuted = true
            player.actionAtItemEnd = .pause
            layer.frame = ChangeOverTests.place
            #if os(iOS)
            window.windowScene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
            window.isHidden = false
            window.layer.addSublayer(layer)
            #else
            window.isReleasedWhenClosed = false
            let content = try #require(window.contentView)
            content.wantsLayer = true
            content.layer?.addSublayer(layer)
            try TestWindow.show(window)
            #endif
        }

        func close() {
            drawing.stop()
            player.replaceCurrentItem(with: nil)
            #if os(iOS)
            window.isHidden = true
            #else
            window.close()
            #endif
        }

        func draw(_ set: [String], gamma: Float = 0) throws {
            drawing.stop()
            drawing = SMPVEnhancedHDR()
            (drawing.standard, drawing.bits, drawing.fps, drawing.keepsSize, drawing.filmGamma) = (true, 8, 24, true, gamma)
            #if os(macOS)
            drawing.view = window.contentView
            #endif
            let isDrawn = drawing.start(above: layer, scale: 1, failure: { [weak self] in self?.failed = true })
            try #require(isDrawn)
            drawing.applyChain(set)
            drawing.followScreen(60)
        }

        /// Plays from the beginning whenever the film is over.
        func plays(_ seconds: Double, every pause: Duration = .milliseconds(20), until done: () -> Bool) async throws -> Bool {
            let end = ContinuousClock.now + .seconds(seconds)
            while !done(), !failed, ContinuousClock.now < end {
                if player.rate == 0 {
                    await player.seek(to: .zero)
                    player.play()
                }
                try await Task.sleep(for: pause)
            }
            return done()
        }

        /// How light the stored picture is in the middle of its left half, from 0 to 255, as it is drawn now.
        func light() async throws -> Int {
            let picture = try #require(await withCheckedContinuation { answer in
                if !drawing.takePicture({ answer.resume(returning: $0) }) { answer.resume(returning: nil) }
            }, "nothing is drawn")
            return Int(try ChangeOverTests.dots(picture, 8, 8)[4 * 8 + 1])
        }
    }

    private static func dots(_ picture: CGImage, _ width: Int, _ height: Int) throws -> [UInt8] {
        var dots = [UInt8](repeating: 0, count: width * height * 4)
        // The memory is only there inside.
        try dots.withUnsafeMutableBytes { room in
            let context = try #require(CGContext(data: room.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                                 space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
            context.interpolationQuality = .none
            context.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
        }
        return stride(from: 0, to: dots.count, by: 4).map { dots[$0] }
    }

    @Test(.timeLimit(.minutes(3))) func oursFadesInOverApples() async throws {
        let stage = try Stage("counts.mp4")
        defer { stage.close() }
        #expect(try await stage.plays(30) { stage.layer.isReadyForDisplay })
        // Another suite can hold up the main thread for as long as it lasts, so it gets three goes.
        var fade: CABasicAnimation?
        for _ in 0..<3 where fade == nil {
            try stage.draw([], gamma: 2.2)
            let layer = try #require(stage.drawing.layers.first)
            #expect(layer.isHidden, "nothing is there yet")
            #expect(try await stage.plays(40, every: .milliseconds(4)) { !layer.isHidden })
            fade = layer.animation(forKey: "fade") as? CABasicAnimation
            #expect(layer.opacity == 1)
        }
        let found = try #require(fade, "it came at once")
        #expect(found.keyPath == "opacity" && found.fromValue as? Float == 0 && found.toValue as? Float == 1 && found.duration > 0.2 && found.duration < 1)
    }

    /// While it plays a greater contrast comes little by little, and when nothing is drawn any more ours fades before it goes.
    @Test(.timeLimit(.minutes(3))) func theToneChangesWithoutAJump() async throws {
        // Light on its left half as it is stored, and the same from beginning to end.
        let stage = try Stage("turned.mp4")
        defer { stage.close() }
        #expect(try await stage.plays(30) { stage.layer.isReadyForDisplay })
        try stage.draw([])
        #expect(try await stage.plays(40) { stage.drawing.settled })
        await stage.player.seek(to: .zero)
        stage.player.play()
        try await Task.sleep(for: .milliseconds(300))
        let before = try await stage.light(), start = ContinuousClock.now
        stage.drawing.filmGamma = 2.2
        var seen = [before], first: (light: Int, after: Duration)?
        while ContinuousClock.now - start < .seconds(1) {
            let light = try await stage.light()
            if first == nil { first = (light, ContinuousClock.now - start) }
            seen.append(light)
        }
        let after = try await stage.light()
        print("RESULT tone \(seen) and then \(after)")
        #expect(before - after > 5 && before - after < 14, "\(before) became \(after)")
        #expect(zip(seen, seen.dropFirst()).allSatisfy { $1 <= $0 + 1 }, "\(seen)")
        if let first, first.after < .milliseconds(150) { #expect(first.light > after + 2, "\(seen)") }

        let layer = try #require(stage.drawing.layers.first)
        stage.drawing.leave()
        #expect(layer.superlayer != nil && layer.animation(forKey: "fade") != nil, "Apple's picture took over at once")
        #expect(layer.opacity == 0, "and it doesn't come back at the end")
        #expect(try await stage.plays(10) { layer.superlayer == nil })
        #expect(!stage.failed && !stage.drawing.displaying)
    }

    /// Shaders that nobody used before take a while to compile. What was drawn until then goes on, or the picture stands still while the film runs.
    @Test(.timeLimit(.minutes(3))) func thePictureGoesOnUntilTheNextShadersAreThere() async throws {
        let stage = try Stage("counts.mp4")
        defer { stage.close() }
        #expect(try await stage.plays(30) { stage.layer.isReadyForDisplay })
        try stage.draw([])
        #expect(try await stage.plays(40) { stage.drawing.settled })
        let next = ["CfL_Prediction.glsl"]
        stage.drawing.applyChain(next)
        #expect(!stage.drawing.settled && stage.drawing.chain == [], "what it draws hasn't changed yet")
        _ = try await stage.light()
        #expect(try await stage.plays(40) { stage.drawing.settled })
        #expect(stage.drawing.chain == next && !stage.failed)
        _ = try await stage.light()
    }

    /// Compiling is no reason for a film to be without pictures, so nobody is told that it was too much work, and it is tried again.
    @Test(.timeLimit(.minutes(3))) func missingPicturesAreNoFaultOfTheNextShaders() async throws {
        let stage = try Stage("counts.mp4")
        defer { stage.close() }
        #expect(try await stage.plays(30) { stage.layer.isReadyForDisplay })
        try stage.draw([])
        #expect(try await stage.plays(40) { stage.drawing.settled })
        // The next shaders take as long as the test wants.
        let compiler = try #require(stage.drawing.value(forKey: "compiler") as? DispatchQueue)
        compiler.suspend()
        defer { compiler.resume() }
        stage.drawing.applyChain(["CfL_Prediction.glsl"])
        #expect(stage.drawing.status == "Preparing Metal shaders")
        _ = try await stage.plays(20) {
            // As if none had come for three seconds. One that comes in between sets it back.
            stage.drawing.setValue(3.0, forKey: "stale")
            return stage.failed
        }
        #expect(stage.failed && stage.drawing.status == nil, "it blames \(stage.drawing.status ?? "nothing")")
    }

    /// A playlist can turn out to have 50 pictures a second, which ends the drawing and asks again what is wanted. The fade outlives that.
    @Test(.timeLimit(.minutes(3))) func theFadeOutlivesWhatIsWantedNext() async throws {
        let player = AVPlayer(url: Self.films.appending(path: "counts.mp4")), surface = AppleSurface(frame: Self.place)
        player.isMuted = true
        player.actionAtItemEnd = .pause
        surface.video.player = player
        #if os(macOS)
        let window = NSWindow(contentRect: Self.place, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = surface
        try TestWindow.show(window)
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        try #require(windows.first).addSubview(surface)
        #endif
        defer {
            surface.removeFromSuperview()
            player.replaceCurrentItem(with: nil)
            #if os(macOS)
            window.close()
            #endif
        }
        func plays(_ seconds: Double, until done: () -> Bool) async throws -> Bool {
            let end = ContinuousClock.now + .seconds(seconds)
            while !done(), ContinuousClock.now < end {
                if player.rate == 0 {
                    await player.seek(to: .zero)
                    player.play()
                }
                try await Task.sleep(for: .milliseconds(20))
            }
            return done()
        }
        #expect(try await plays(30) { surface.video.isReadyForDisplay })
        // It fits its place, so it is only drawn for the contrast, and not at 50 pictures a second. That it is a drawn film is known all the same.
        let scale = try #require(surface.pixelScale), wishes = TrackWishes(title: nil)
        wishes.learn(isAnime: nil, isDrawn: true)
        let film = Film(codec: .h264, width: Int(Self.place.width * scale), height: Int(Self.place.height * scale))
        let effects = FilmEffects(film: film, fps: 24, megabits: 8, look: PictureLook(preset: .plain, lift: .off), wishes: wishes, on: surface)
        defer { effects.stop() }
        effects.refresh()
        func ours() -> CALayer? { surface.canvas.sublayers?.first { $0 is CAMetalLayer } }
        #expect(try await plays(40) { effects.isDrawing && ours()?.isHidden == false })
        let layer = try #require(ours())
        effects.paced(at: 50)
        #expect(!effects.isDrawing && effects.wish(on: Self.place.size).isEmpty)
        #expect(layer.superlayer != nil && layer.opacity == 0 && layer.animation(forKey: "fade") != nil, "Apple's picture took over at once")
        #expect(try await plays(10) { layer.superlayer == nil })
    }

    @Test func aStoredPictureIsSetUpright() throws {
        let (width, height) = (3, 2), greys: [UInt8] = [10, 50, 90, 130, 170, 210], space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
        let stored = Data(greys.flatMap { [$0, $0, $0, 255] }), source = try #require(CGDataProvider(data: stored as CFData))
        let picture = CIImage(cgImage: try #require(CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4, space: space,
                                                            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue), provider: source,
                                                            decode: nil, shouldInterpolate: false, intent: .defaultIntent)))
        let half = CGAffineTransform(a: -1, b: 0, c: 0, d: -1, tx: 3, ty: 2), mirrored = CGAffineTransform(a: -1, b: 0, c: 0, d: 1, tx: 3, ty: 0)
        for way in [.identity, CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: 2, ty: 0), half, CGAffineTransform(a: 0, b: -1, c: 1, d: 0, tx: 0, ty: 3), mirrored] {
            #expect(AppleBackend.turns(way) == (way != .identity))
            let upright = AppleBackend.upright(picture, by: way), turned = way.a == 0
            let (across, down) = turned ? (height, width) : (width, height)
            #expect(upright.extent == CGRect(x: 0, y: 0, width: across, height: down), "\(way)")
            let made = try #require(CIContext().createCGImage(upright, from: upright.extent, format: .RGBA8, colorSpace: space)), seen = try Self.dots(made, across, down)
            for y in 0..<height { for x in 0..<width {
                let to = CGPoint(x: Double(x) + 0.5, y: Double(y) + 0.5).applying(way)
                #expect(abs(Int(seen[Int(to.y) * across + Int(to.x)]) - Int(greys[y * width + x])) < 4, "\(x), \(y) by \(way)")
            } }
        }
        #expect(!AppleBackend.turns(CGAffineTransform(a: 1.5, b: 0, c: 0, d: 1, tx: 20, ty: 0)), "only wider")
    }

    /// What draws over Apple's picture gets a film as it is stored, so a video that was held upright would lie on its side.
    @Test(.timeLimit(.minutes(3))) func aTurnedVideoIsLeftToApple() async throws {
        UserDefaults.standard.register(defaults: ["silent": true])
        let name = "ChangeOverTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name)), format = PictureFormat.chosen
        PictureFormat.chosen = .png
        let model = PlayerModel(item: PlayerItem(url: Self.films.appending(path: "turned.mp4"), title: "A"), pick: .apple, reader: { AppleFilmReader() },
                                wishes: TrackWishes(title: "tt1", store: store))
        #if os(macOS)
        let window = NSWindow(contentRect: Self.place, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        #endif
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            #if os(macOS)
            window.close()
            #endif
            PictureFormat.chosen = format
            UserDefaults().removePersistentDomain(forName: name)
        }
        func wait(_ seconds: Double, _ what: Comment, until done: () -> Bool) async throws {
            let end = ContinuousClock.now + .seconds(seconds)
            while !done() {
                try #require(ContinuousClock.now < end, what)
                try await Task.sleep(for: .milliseconds(20))
            }
        }
        model.start(outOfSight: false)
        try await wait(40, "a player") { model.picture != nil && model.usesApple }
        let surface = try #require(model.picture as? AppleSurface)
        #if os(macOS)
        window.contentView = surface
        try TestWindow.show(window)
        #else
        surface.frame = Self.place
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        try #require(windows.first).addSubview(surface)
        #endif
        try await wait(40, "the picture") { model.showing && model.phase == .ready }
        let size = try #require(surface.video.player?.currentItem?.presentationSize)
        #expect(size == CGSize(width: 360, height: 640), "Apple turns it")

        model.pause()
        model.seek(to: 1)
        // The contrast of the room is reason enough to draw any other film of this kind.
        model.setPicture(PictureLook(preset: .own, shaders: ["CfL_Prediction.glsl"]))
        try await Task.sleep(for: .seconds(2))
        #expect(!(surface.canvas.sublayers ?? []).contains { $0 is CAMetalLayer }, "it is drawn over")
        #expect(!model.hasGrain && !model.hasRooms && !model.canSmoothMotion, "what can't work there isn't offered")
        if case .elsewhere = model.pictureState {} else { Issue.record("it doesn't say why: \(model.pictureState)") }
        model.setPicture(PictureLook())
        try await wait(5, "nothing more to say") { model.pictureState == .plain }

        let file = try #require(await withCheckedContinuation { answer in model.takePicture { answer.resume(returning: $0) } }, "No picture was saved")
        let source = try #require(CGImageSourceCreateWithURL(file as CFURL, nil)), picture = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
        #expect(picture.width == 360 && picture.height == 640)
        // White in the corner at the top left, light beside it, and dark below.
        let seen = try Self.dots(picture, 8, 8)
        #expect(seen[0] > 230 && seen[7] > 120 && seen[7] < 190 && seen[56] < 60 && seen[63] < 60, "\(seen)")
    }
}
