import CoreGraphics
import Foundation
import ImageIO
import Metal
import QuartzCore
import Testing
@testable import PPlay

private let films = ProcessInfo.processInfo.environment["PPLAY_FILMS"].map { URL(filePath: $0, directoryHint: .isDirectory) }

/// Changes the picture of a small film in Apple's player, and looks at what is drawn over it. Only runs when asked, with the
/// folder of RealFilmTests, and a second one for the pictures that can be left out:
///     TEST_RUNNER_PPLAY_FILMS=<folder> TEST_RUNNER_PPLAY_PICTURES=<folder> xcodebuild test … -only-testing:PPlayTests/AppleLookFilmTests
@Suite(.serialized, .enabled(if: films != nil)) @MainActor final class AppleLookFilmTests {
    private let folder = ProcessInfo.processInfo.environment["PPLAY_PICTURES"].map { URL(filePath: $0, directoryHint: .isDirectory) }
    private let name = "AppleLookFilmTests-\(UUID().uuidString)"
    private let own = "PPlay test \(UUID().uuidString.prefix(6)).glsl"
    #if os(macOS)
    /// Almost entirely beside the screen, but not quite, or its clock would stop.
    private let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 960, height: 540), styleMask: .borderless, backing: .buffered, defer: false)
    #endif

    init() {
        // Tests are never heard.
        UserDefaults.standard.register(defaults: ["silent": true])
    }

    private func opened(_ look: PictureLook = PictureLook(), pick: PlayerPick = .apple) async throws -> PlayerModel {
        let store = try #require(UserDefaults(suiteName: name))
        let model = PlayerModel(item: PlayerItem(url: try #require(films).appending(path: "film.mkv"), title: "A"), pick: pick,
                                reader: { AppleFilmReader() }, wishes: TrackWishes(title: "tt1", store: store))
        model.start(outOfSight: false)
        try await wait(20, "a player") { model.picture != nil && model.usesApple }
        try show(try #require(model.picture))
        try await wait(30, "the first picture") { model.showing && model.phase == .ready }
        if look != PictureLook() { model.setPicture(look) }
        return model
    }

    private func show(_ view: PlatformView) throws {
        #if os(macOS)
        window.isReleasedWhenClosed = false
        window.contentView = view
        window.setFrameOrigin(try TestWindow.corner)
        window.orderFrontRegardless()
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        view.frame = CGRect(x: 0, y: 0, width: 960, height: 540)
        try #require(windows.first).addSubview(view)
        #endif
    }

    private func close(_ model: PlayerModel) {
        model.picture?.removeFromSuperview()
        model.close()
        #if os(macOS)
        window.orderOut(nil)
        #endif
        Shaders.delete(own)
        UserDefaults().removePersistentDomain(forName: name)
    }

    private func wait(_ seconds: Double, _ what: Comment, until done: () -> Bool) async throws {
        let start = ContinuousClock.now
        while !done() {
            try #require(ContinuousClock.now - start < .seconds(seconds), what)
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    /// The film as it is shown, as red, green and blue.
    private func look(_ model: PlayerModel, _ name: String) async throws -> (width: Int, height: Int, dots: [UInt8]) {
        let file = try #require(await withCheckedContinuation { answer in model.takePicture { answer.resume(returning: $0) } }, "No picture was saved")
        if let copy = folder?.appending(path: "apple \(name).png") {
            try? FileManager.default.removeItem(at: copy)
            try? FileManager.default.copyItem(at: file, to: copy)
        }
        let source = try #require(CGImageSourceCreateWithURL(file as CFURL, nil)), picture = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
        var dots = [UInt8](repeating: 0, count: picture.width * picture.height * 4)
        let context = try #require(CGContext(data: &dots, width: picture.width, height: picture.height, bitsPerComponent: 8, bytesPerRow: picture.width * 4,
                                             space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
        context.draw(picture, in: CGRect(x: 0, y: 0, width: picture.width, height: picture.height))
        return (picture.width, picture.height, dots)
    }

    private func light(_ picture: (width: Int, height: Int, dots: [UInt8]), _ part: Int) -> Double {
        let part = stride(from: part, to: picture.dots.count, by: 4)
        return part.reduce(0.0) { $0 + Double(picture.dots[$1]) } / Double(max(1, picture.width * picture.height))
    }

    @Test func aShaderOfTheViewersDrawsInApplesPlayer() async throws {
        let file = FileManager.default.temporaryDirectory.appending(path: own)
        try "//!HOOK OUTPUT\n//!BIND HOOKED\n//!DESC only red\nvec4 hook() { return vec4(HOOKED_tex(HOOKED_pos).r * 0.5 + 0.5, 0.0, 0.0, 1.0); }\n"
            .write(to: file, atomically: true, encoding: .utf8)
        _ = try Shaders.add(from: file)
        let model = try await opened(PictureLook(preset: .own, shaders: [own]))
        defer { close(model) }
        try await wait(20, "the shader") { model.pictureState == .working([own]) }
        #expect(model.usesApple, "nothing here needs mpv")
        let red = try await look(model, "red")
        // The film is small, so its red is that of old television, which has a little green in a picture of today.
        #expect(light(red, 0) > 100 && light(red, 1) < light(red, 0) / 5 && light(red, 2) < 3)
        #expect(red.width >= 960)

        model.showOriginal(true)
        try await Task.sleep(for: .milliseconds(500))
        let original = try await look(model, "original")
        #expect(light(original, 1) > 60)
        model.showOriginal(false)
        try await Task.sleep(for: .milliseconds(500))
        #expect(light(try await look(model, "red again"), 1) < 40)

        // Off again, while it plays and without another player.
        model.setPicture(PictureLook())
        try await Task.sleep(for: .seconds(2))
        #expect(model.usesApple && model.pictureName == nil)
        #expect(light(try await look(model, "off"), 1) > 60)
    }

    /// A shader with a branch that never runs, so it is slow to get ready and quick to draw. Never the same twice, because the
    /// system keeps what it compiled.
    private func slowShader(_ lines: Int) -> String {
        let steps = (0..<lines).map { _ in
            "        c = sin(c * \(Double.random(in: 1...2)) + c.brga) * cos(c.gbra + \(Double.random(in: 0...1))) + exp(-abs(c.abgr) * \(Double.random(in: 0...1)));\n"
        }
        return "//!HOOK OUTPUT\n//!BIND HOOKED\n//!DESC slow\nvec4 hook() {\n    vec4 c = HOOKED_tex(HOOKED_pos);\n    if (c.r > 5.0) {\n"
            + steps.joined() + "    }\n    return vec4(c.r, 0.0, 0.0, 1.0);\n}\n"
    }

    /// The film goes on while its shaders are compiled, and that isn't the same as being too slow for them.
    @Test func shadersThatTakeLongToGetReadyStillCome() async throws {
        let file = FileManager.default.temporaryDirectory.appending(path: own), device = try #require(MTLCreateSystemDefaultDevice())
        var lines = 250, took = 0.0
        while took < 4, lines < 100_000 {
            lines *= 2
            let trial = FileManager.default.temporaryDirectory.appending(path: "trial.glsl")
            try slowShader(lines).write(to: trial, atomically: true, encoding: .utf8)
            SMPVMetalGraph.shaderDirectory = FileManager.default.temporaryDirectory.path(percentEncoded: false)
            let start = CACurrentMediaTime()
            let graph = try #require(SMPVMetalGraph(device: device, directory: SMPVEnhancedHDR.directory()))
            try #require(graph.prepare(["trial.glsl"]), Comment(rawValue: graph.failure ?? ""))
            took = CACurrentMediaTime() - start
        }
        print("PPlay: \(lines) lines took \(took) seconds")
        try slowShader(lines).write(to: file, atomically: true, encoding: .utf8)
        _ = try Shaders.add(from: file)
        let model = try await opened()
        defer { close(model) }
        let start = CACurrentMediaTime()
        model.setPicture(PictureLook(preset: .own, shaders: [own]))
        try await wait(60, "an answer") {
            if case .stopped = model.pictureState { return true }
            return model.pictureState == .working([own])
        }
        print("PPlay: \(model.pictureState) after \(CACurrentMediaTime() - start) seconds")
        #expect(model.pictureState == .working([own]))
        #expect(CACurrentMediaTime() - start > 2.5, "it was too quick to show anything")
    }

    /// Every picture takes this many rounds of work that can't be left out.
    private func heavyShader(_ rounds: Int) -> String {
        "//!HOOK OUTPUT\n//!BIND HOOKED\n//!DESC heavy\nvec4 hook() {\n    vec4 c = HOOKED_tex(HOOKED_pos);\n    float a = c.r;\n"
            + "    for (int i = 0; i < \(rounds); i++) { a = sin(a * 1.7 + c.g) * cos(a + c.b + float(i)); }\n"
            + "    return vec4(c.r, a * 0.0001, 0.0, 1.0);\n}\n"
    }

    /// The film plays as it was made when its shaders are too much, and with all of them for a viewer who wants that anyway.
    @Test func whatIsTooMuchCanBeKeptOn() async throws {
        let before = PictureSettings.easesOff
        PictureSettings.easesOff = true
        defer { PictureSettings.easesOff = before }
        let model = try await opened()
        defer { close(model) }
        let file = FileManager.default.temporaryDirectory.appending(path: own)
        // The first has a lighter version, so it is less work first and nothing after that.
        let wanted = ["ArtCNN_C4F32.glsl", own]
        var rounds = 500
        while model.pictureState != .tooMuch, rounds < 1_000_000 {
            rounds *= 2
            model.setPicture(PictureLook())
            Shaders.delete(own)
            try heavyShader(rounds).write(to: file, atomically: true, encoding: .utf8)
            _ = try Shaders.add(from: file)
            model.setPicture(PictureLook(preset: .own, shaders: wanted))
            try await wait(60, "an answer") { model.pictureState == .working(wanted) || model.pictureState.easedOff }
            try await Task.sleep(for: .seconds(2))
            // Far too much, because what else uses the graphics chip comes and goes.
            guard let load = model.pictureLoad, load.milliseconds > load.limit * 2 else { continue }
            print("PPlay: \(rounds) rounds take \(load.milliseconds) of \(load.limit) ms")
            try await wait(60, "it to give up") { model.pictureState == .tooMuch }
        }
        #expect(model.pictureState == .tooMuch && model.notice != nil)

        model.easeOff(false)
        try await wait(30, "all of them") { model.pictureState == .working(wanted) }
        for _ in 0..<40 {
            try await Task.sleep(for: .milliseconds(500))
            try #require(model.pictureState == .working(wanted), "it stays")
        }
        #expect(model.pictureLoad != nil, "and is drawn")
        #expect(model.phase == .ready)

        model.easeOff(true)
        try await wait(60, "it to give up again") { model.pictureState == .tooMuch }
    }

    @Test func coloursAndPresetsWorkInApplesPlayer() async throws {
        UserDefaults.standard.set(FilmRoom.bright.rawValue, forKey: PictureSettings.Key.room)
        defer { UserDefaults.standard.removeObject(forKey: PictureSettings.Key.room) }
        let model = try await opened()
        defer { close(model) }
        model.seek(to: 10)
        model.pause()
        try await Task.sleep(for: .seconds(2))
        let plain = try await look(model, "plain")
        model.setPicture(PictureLook(colours: .init(brightness: 30)))
        // Drawing begins with this one, which takes a busy Mac longer.
        var bright = try await look(model, "bright")
        for _ in 0..<20 where light(bright, 1) <= light(plain, 1) + 30 {
            try await Task.sleep(for: .milliseconds(500))
            bright = try await look(model, "bright")
        }
        #expect(light(bright, 1) > light(plain, 1) + 30, "also while it is paused")
        model.setPicture(PictureLook())
        UserDefaults.standard.set(FilmRoom.dark.rawValue, forKey: PictureSettings.Key.room)
        model.pictureSettingsChanged()
        try await Task.sleep(for: .seconds(2))
        let deep = try await look(model, "deep")
        #expect(light(deep, 1) < light(plain, 1) - 5, "\(light(deep, 1)) after \(light(plain, 1))")
        UserDefaults.standard.set(FilmRoom.bright.rawValue, forKey: PictureSettings.Key.room)
        model.pictureSettingsChanged()
        model.setPicture(PictureLook(colours: .init(saturation: -100)))
        try await Task.sleep(for: .seconds(2))
        let grey = try await look(model, "grey")
        #expect(stride(from: 0, to: grey.dots.count, by: 4000).allSatisfy { abs(Int(grey.dots[$0]) - Int(grey.dots[$0 + 2])) < 6 })
        for preset in [PicturePreset.film, .anime, .cinema] {
            model.setPicture(PictureLook(preset: preset))
            try await Task.sleep(for: .seconds(4))
            #expect(model.usesApple)
            if case .stopped(let why) = model.pictureState { Issue.record("\(preset): \(why)") }
            let shown = try await look(model, preset.rawValue)
            #expect(abs(light(shown, 1) - light(plain, 1)) < 3 && abs(light(shown, 0) - light(plain, 0)) < 3, "\(preset) keeps the film's light")
        }
        model.play()
        let before = model.time
        try await Task.sleep(for: .seconds(3))
        #expect(model.time > before + 2)
    }

    @Test func itIsKnownWhatTheTracksAre() async throws {
        let model = try await opened()
        defer { close(model) }
        #expect(model.subtitles.count == 2)
        #expect(!model.audio.isEmpty && model.audio.allSatisfy { !$0.sound.words.isEmpty }, "each says what it is made of")
    }
}
