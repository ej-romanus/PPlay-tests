import Foundation
import Testing
#if os(macOS)
import AppKit
#else
import UIKit
#endif
@testable import PPlay

private let given = ProcessInfo.processInfo.environment
private let film = given["PPLAY_ANIME"].map { URL(filePath: $0) }
private let seconds = given["PPLAY_SECONDS"].flatMap(Double.init) ?? 10
private let versions = given["PPLAY_VERSIONS"]?.split(separator: ",").map(String.init) ?? ["together"]

/// Plays a drawn film of 1920 by 1080 with Anime4K at its largest, as large as an 11-inch iPad shows it, and counts what is
/// skipped. Says something only on a real device or a Mac that has nothing else to do. Only runs when asked, with a film:
///     TEST_RUNNER_PPLAY_ANIME=<film> xcodebuild test … -only-testing:PPlayTests/AnimeSpeedTests
/// TEST_RUNNER_PPLAY_SECONDS says for how long it plays, 10 without that. TEST_RUNNER_PPLAY_VERSIONS plays it more than once, such as
/// "together,alone,ahead 0,whole": with the neural engine, with the graphics chip alone, with so many pictures made ready ahead, and
/// with all of each picture drawn although only a part of it moves.
@Suite(.serialized, .enabled(if: film != nil)) @MainActor struct AnimeSpeedTests {
    init() {
        // Tests are never heard.
        UserDefaults.standard.register(defaults: ["silent": true])
    }

    @Test(arguments: versions) func playsAnime4KAtItsLargest(version: String) async throws {
        let together = version != "alone"
        if version.hasPrefix("ahead ") { UserDefaults.standard.set(Int(version.dropFirst(6)), forKey: "PicturesAhead") }
        if version == "whole" { UserDefaults.standard.set(false, forKey: "PicturesInPart") }
        defer { for key in ["PicturesAhead", "PicturesInPart"] { UserDefaults.standard.removeObject(forKey: key) } }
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
        let set = ShaderSet.anime4K(size: 3)
        model.setPicture(PictureLook(preset: .own, shaders: set))
        // The neural engine takes a while to get a network ready that it doesn't know.
        try await wait(90, "the shaders") { model.pictureState == .working(set) && (!together || SMPVFrameStage.engineSpeed == 0 || model.pictureLoad?.usesNeuralEngine == true) }
        try await Task.sleep(for: .seconds(1))

        model.seek(to: 5)
        try await Task.sleep(for: .seconds(2))
        // Skipped pictures are counted from the start again whenever the drawing had to start again.
        let start = model.time, before = try #require(model.pictureLoad), first = before.skipped
        var last = first, skipped = 0, restarts = 0, most = 0.0, gone = false, course: [String] = [], share = 0.0
        for _ in 0..<Int(seconds * 2) {
            try await Task.sleep(for: .milliseconds(500))
            guard let load = model.pictureLoad else { gone = true; continue }
            if gone || load.skipped < last { restarts += 1; last = 0; gone = false }
            skipped += load.skipped - last
            if load.engineShare != share { share = load.engineShare; course.append("share \(share.formatted(.number.precision(.fractionLength(2)))):") }
            course.append("\(Int(load.milliseconds))" + (load.skipped > last ? "(\(load.skipped - last))" : "") + "+\(load.waiting)")
            last = load.skipped
            most = max(most, load.milliseconds)
        }
        let after = try #require(model.pictureLoad, "The drawing stopped")
        print("PPlay: \(version), neural engine \(after.usesNeuralEngine) with \(after.engineShare) of a picture, \(after.milliseconds) ms at the end and \(most) at most, "
              + "of \(after.limit), skipped \(skipped) and \(after.late - before.late) late in \(model.time - start) seconds and \(first) before, \(restarts) restarts, \(after.stills) stayed, \(after.parts) in part, "
              + "\(after.average) ms of the graphics chip on average, \(model.pictureState)")
        // Every half second: what the last picture took, how many were skipped since, how many wait, and what the neural
        // engine does of each.
        print("PPlay: \(course.joined(separator: " "))")
        #expect(model.time > start + seconds * 0.93)
        #expect(model.pictureState == .working(set))
        #expect(restarts == 0)
        if together, SMPVFrameStage.engineSpeed > 0 {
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
