import Foundation
import Testing
#if os(macOS)
import AppKit
#else
import UIKit
#endif
@testable import PPlay

private let film: URL? = ProcessInfo.processInfo.environment["PPLAY_ANIME"].map { URL(filePath: $0) } ?? URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../bench/anime.mp4")

/// Plays a drawn film of 1920 by 1080 with Anime4K at its largest, as large as an 11-inch iPad shows it, and counts what is
/// skipped. Says something only on a real device or a Mac that has nothing else to do. Only runs when asked, with a film of a
/// minute or more:
///     TEST_RUNNER_PPLAY_ANIME=<film> xcodebuild test … -only-testing:PPlayTests/AnimeSpeedTests
@Suite(.serialized, .enabled(if: film != nil)) @MainActor struct AnimeSpeedTests {
    init() {
        // Tests are never heard.
        UserDefaults.standard.register(defaults: ["silent": true])
    }

    /// With the neural engine, and with the graphics chip alone to compare.
    @Test(arguments: [true, false], [-1, 0, 3]) func playsAnime4KAtItsLargest(together: Bool, size: Int) async throws {
        print("TRACE begins: together \(together), size \(size)")
        let models = SMPVFrameStage.builtInDirectory, eases = UserDefaults.standard.object(forKey: PictureSettings.Key.easesOff)
        if !together { SMPVFrameStage.builtInDirectory = FileManager.default.temporaryDirectory.path(percentEncoded: false) }
        // Too much work has to show here, and not lead to less of it.
        UserDefaults.standard.set(false, forKey: PictureSettings.Key.easesOff)
        let name = "AnimeSpeedTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        let model = PlayerModel(item: PlayerItem(url: try #require(film), title: "A"), pick: .apple, reader: { AppleFilmReader() },
                                wishes: TrackWishes(title: "tt1", store: store))
        #if os(macOS)
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 1210, height: 681), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        #endif
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            #if os(macOS)
            window.orderOut(nil)
            #endif
            SMPVFrameStage.builtInDirectory = models
            UserDefaults.standard.set(eases, forKey: PictureSettings.Key.easesOff)
            UserDefaults().removePersistentDomain(forName: name)
        }
        model.start(outOfSight: false)
        try await wait(20, "a player") { model.picture != nil && model.usesApple }
        let picture = try #require(model.picture)
        #if os(macOS)
        window.contentView = picture
        try TestWindow.show(window)
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }, front = try #require(windows.first)
        picture.frame = front.bounds
        front.addSubview(picture)
        #endif
        try await wait(30, "the first picture") { model.showing && model.phase == .ready }
        let set = size < 0 ? ["Anime4K_Clamp_Highlights.glsl"] : ShaderSet.anime4K(size: size)
        model.setPicture(PictureLook(preset: .own, shaders: set))
        // The neural engine takes a while to get a network ready that it doesn't know.
        try await wait(90, "the shaders") { model.pictureState == .working(set) && (!together || size < 2 || SMPVFrameStage.engineSpeed == 0 || model.pictureLoad?.usesNeuralEngine == true) }
        try await Task.sleep(for: .seconds(3))

        model.seek(to: 5)
        try await Task.sleep(for: .seconds(2))
        let before = try #require(model.pictureLoad), start = model.time
        var most = 0.0
        for _ in 0..<60 {
            try await Task.sleep(for: .milliseconds(500))
            most = max(most, model.pictureLoad?.milliseconds ?? 0)
        }
        let after = try #require(model.pictureLoad), skipped = after.skipped - before.skipped
        print("PPlay: \(together ? "together" : "graphics chip alone"), neural engine \(after.usesNeuralEngine), \(after.milliseconds) ms at the end and \(most) at most, "
              + "of \(after.limit), skipped \(skipped) in \(model.time - start) seconds, \(model.pictureState)")
        #expect(model.time > start + 28)
        #expect(model.pictureState == .working(set))
        if together, size == 3, SMPVFrameStage.engineSpeed > 0 {
            #expect(after.usesNeuralEngine)
            #expect(skipped <= 1)
        }
    }

    private func wait(_ seconds: Double, _ what: Comment, until done: () -> Bool) async throws {
        let end = ContinuousClock.now + .seconds(seconds)
        while !done() {
            try #require(ContinuousClock.now < end, what)
            try await Task.sleep(for: .milliseconds(50))
        }
    }
}
