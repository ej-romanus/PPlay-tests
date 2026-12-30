#if os(iOS)
import Foundation
import Testing
import UIKit
@testable import PPlay

private let films = ProcessInfo.processInfo.environment["PPLAY_FILMS"].map { URL(filePath: $0, directoryHint: .isDirectory) }

/// Changes the picture, sound and subtitles of a small film in the real mpv, and looks at what comes out. Only runs when asked:
///     TEST_RUNNER_PPLAY_FILMS=<folder> TEST_RUNNER_PPLAY_PICTURES=<folder> xcodebuild test … -only-testing:PPlayTests/LookFilmTests
/// The first folder is the one of RealFilmTests. The second gets the pictures and what mpv said, and can be left out.
@Suite(.serialized, .enabled(if: films != nil)) @MainActor final class LookFilmTests {
    private let folder = ProcessInfo.processInfo.environment["PPLAY_PICTURES"].map { URL(filePath: $0, directoryHint: .isDirectory) }
    private let player = MPVBackend()
    private let model: PlayerModel
    private let sound = SoundSettings.look(for: .current), subtitles = SubtitleSettings.look()
    private var said: [String] = []
    /// The film can step back a few frames when its output changes, and those are up to 16 apart. Brightness 30 is 31 from the
    /// original, and another shape 50.
    private let frames = 22.0

    init() throws {
        let folder = try #require(films), player = player
        let files = ["dut", "eng"].map { PlayerItem.Subtitle(url: folder.appending(path: $0 + ".srt"), title: $0, language: $0) }
        let store = try #require(UserDefaults(suiteName: "LookFilmTests-\(UUID().uuidString)"))
        model = PlayerModel(item: PlayerItem(url: folder.appending(path: "film.mkv"), title: "A", subtitles: files), mpv: { player },
                            wishes: TrackWishes(title: "tt1", store: store))
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        let window = try #require(windows.first)
        // Larger than the film, so that there is something to enlarge. What goes over the screen's edge is drawn too.
        player.view.frame = CGRect(x: 0, y: 0, width: 960, height: 540)
        window.addSubview(player.view)
    }

    /// Opens it and holds it at ten seconds, with the settings that nobody changed.
    private func open() async throws {
        SoundSettings.keep(SoundLook(), for: .current)
        SubtitleSettings.keep(SubtitleLook())
        model.start(outOfSight: false)
        try await wait(30, "the first picture") { model.showing && model.phase == .ready }
        model.selectSubtitles(1)
        model.pause()
        model.seek(to: 10)
        try await Task.sleep(for: .seconds(2))
    }

    private func close(_ name: String) {
        SoundSettings.keep(sound, for: .current)
        SubtitleSettings.keep(subtitles)
        model.close()
        player.view.removeFromSuperview()
        let log = URL(filePath: MPVConfigManager.shared().mpvRootDirectory).appending(path: "mpv_runtime.log")
        said += ["", "mpv's log"] + ((try? String(contentsOf: log, encoding: .utf8)) ?? "none").split(separator: "\n").map(String.init)
        print(said.joined(separator: "\n"))
        if let folder { try? Data(said.joined(separator: "\n").utf8).write(to: folder.appending(path: name + ".txt")) }
    }

    private func wait(_ seconds: Double, _ what: Comment, until done: () -> Bool) async throws {
        let start = ContinuousClock.now
        while !done() {
            try #require(ContinuousClock.now - start < .seconds(seconds), what)
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    private func read(_ name: String) async -> String {
        await withCheckedContinuation { answer in
            guard let engine = player.engine else { return answer.resume(returning: "no engine") }
            engine.getPropertyString(name) { answer.resume(returning: $0 ?? "nothing") }
        }
    }

    /// What the view shows a moment after a change, as red, green and blue.
    private func look(_ name: String, after seconds: Double = 1.5) async throws -> [UInt8] {
        try await Task.sleep(for: .seconds(seconds))
        let view = player.view, format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let image = UIGraphicsImageRenderer(size: view.bounds.size, format: format).image { _ in view.drawHierarchy(in: view.bounds, afterScreenUpdates: false) }
        if let folder { try image.pngData()?.write(to: folder.appending(path: name + ".png")) }
        let picture = try #require(image.cgImage), (width, height) = (picture.width, picture.height)
        var dots = [UInt8](repeating: 0, count: width * height * 4)
        let context = try #require(CGContext(data: &dots, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                             space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
        context.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
        let light = Double(dots.reduce(0) { $0 + Int($1) }) / Double(dots.count)
        said.append("\(name): light \(light), shaders \(await read("glsl-shaders")), output \(await read("current-vo"))")
        #expect(light > 5, "Nothing is shown")
        return dots
    }

    /// How far two pictures are apart on average, of 255.
    private func apart(_ one: [UInt8], _ other: [UInt8]) -> Double {
        let sum = zip(one, other).reduce(0) { $0 + abs(Int($1.0) - Int($1.1)) }
        return Double(sum) / Double(max(1, one.count))
    }

    private func note(_ text: String) { said.append(text) }

    @Test func pictureOptionsChangeTheFilmAndGoBack() async throws {
        defer { close("picture") }
        try await open()
        // Undone while paused, which has to show at once and not only when the film plays on.
        model.setPicture(PictureLook(shape: .classic))
        try await Task.sleep(for: .seconds(4))
        model.setPicture(PictureLook())
        let made = try await look("made", after: 4), again = try await look("made again")
        #expect(apart(made, again) < 0.1)
        #expect(await read("current-vo") == "avfoundation")

        model.setPicture(PictureLook(preset: .film))
        let film = try await look("preset film", after: 4)
        note("the preset: \(model.pictureState)")
        #expect(await read("glsl-shaders") != "")
        model.showOriginal(true)
        let original = try await look("preset film, compared")
        note("the preset changes \(apart(film, original)), the two outputs are \(apart(made, original)) apart")
        #expect(await read("glsl-shaders") == "")
        #expect(apart(film, original) > 0.3)
        #expect(apart(made, original) < frames)
        model.showOriginal(false)
        #expect(apart(film, try await look("preset film, after comparing")) < 0.1)
        model.setPicture(PictureLook())
        #expect(apart(made, try await look("preset off", after: 4)) < frames)
        #expect(await read("glsl-shaders") == "")

        model.setPicture(PictureLook(colours: .init(brightness: 30)))
        let bright = try await look("brightness 30", after: 4)
        note("brightness \(await read("brightness")) changes \(apart(original, bright))")
        #expect(Double(await read("brightness")) == 30)
        #expect(apart(original, bright) > frames)
        model.showOriginal(true)
        #expect(apart(original, try await look("brightness 30, compared")) < frames)
        model.showOriginal(false)
        #expect(apart(bright, try await look("brightness 30, after comparing")) < 0.1)
        model.setPicture(PictureLook())
        #expect(apart(made, try await look("brightness off", after: 4)) < frames)
        #expect(Double(await read("brightness")) == 0)

        model.setPicture(PictureLook(shape: .classic))
        let classic = try await look("shape 4 to 3", after: 4)
        note("the shape \(await read("video-params/aspect")) changes \(apart(original, classic))")
        #expect(abs((Double(await read("video-params/aspect")) ?? 0) - 4.0 / 3) < 0.01)
        #expect(apart(original, classic) > frames)
        model.setPicture(PictureLook())
        #expect(apart(made, try await look("shape off", after: 4)) < frames)
    }

    @Test func soundOptionsDoNotStopTheFilm() async throws {
        defer { close("sound") }
        try await open()
        model.resume()
        for (name, look) in [("night", SoundLook(night: true)), ("a delay", SoundLook(delay: 0.2)), ("nothing", SoundLook())] {
            let place = model.time
            model.setSound(look)
            try await Task.sleep(for: .seconds(4))
            note("\(name): \(model.time - place) s in four, delay \(await read("audio-delay")), output \(await read("current-ao")), dropped \(await read("frame-drop-count"))")
            #expect(model.time - place > 2.5 && model.time - place < 6)
            #expect(abs((Double(await read("audio-delay")) ?? -1) - look.delay) < 0.001)
        }
    }

    @Test func subtitlesMoveAndKeepTheirSize() async throws {
        defer { close("subtitles") }
        try await open()
        let usual = try await look("subtitles"), place = await read("sub-pos")
        var look = SubtitleLook()
        look[false].up = 50
        look[false].scale = 1.5
        model.setSubtitleLook(look)
        let raised = try await self.look("subtitles, higher and larger")
        note("usual \(place), then \(await read("sub-pos")), size \(await read("sub-scale"))")
        #expect((Double(await read("sub-pos")) ?? 100) < (Double(place) ?? 0) - 20)
        #expect(apart(usual, raised) > 0.2)
        // As the panel does while it is open.
        model.moveSubtitles(true)
        let hidden = try await self.look("subtitles, hidden for the panel")
        #expect(apart(raised, hidden) > 0.1)
        model.moveSubtitles(false)
        #expect(apart(raised, try await self.look("subtitles, after the panel")) < 0.1)
        #expect(Double(await read("sub-scale")) == 1.5)

        look[false].up = -100
        model.setSubtitleLook(look)
        _ = try await self.look("subtitles, lowest")
        #expect((Double(await read("sub-pos")) ?? 0) >= (Double(place) ?? 100))

        model.setSubtitleLook(SubtitleLook())
        #expect(apart(usual, try await self.look("subtitles, usual again")) < 0.1)
        model.selectSecondSubtitles(3)
        try await wait(5, "the second language") { model.subtitles.contains { $0.isSecond && $0.id == 3 } }
        let both = try await self.look("two languages")
        note("first at \(await read("sub-pos")), second at \(await read("secondary-sub-pos")), size \(await read("secondary-sub-scale")), number \(await read("secondary-sid"))")
        #expect((Double(await read("sub-pos")) ?? 100) < (Double(await read("secondary-sub-pos")) ?? 0))
        #expect(apart(usual, both) > 0.1)
        model.selectSecondSubtitles(0)
        #expect(apart(usual, try await self.look("one language again")) < 0.1)
    }
}
#endif
