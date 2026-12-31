import AVFoundation
import CoreGraphics
import Foundation
import ImageIO
import Testing
@testable import PPlay

/// Heavy shaders work on pictures before they are due. Whatever the viewer does, the picture on the screen has to be the one that
/// belongs to that moment. Every picture of this film says which one it is.
@Suite(.serialized) @MainActor final class PicturesAheadTests {
    private let name = "PicturesAheadTests-\(UUID().uuidString)"
    #if os(macOS)
    /// Almost entirely beside the screen, but not quite, or its clock would stop.
    private let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 960, height: 540), styleMask: .borderless, backing: .buffered, defer: false)
    #endif

    init() {
        // Tests are never heard.
        UserDefaults.standard.register(defaults: ["silent": true])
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

    private func wait(_ seconds: Double, _ what: Comment, until done: () -> Bool) async throws {
        let start = ContinuousClock.now
        while !done() {
            try #require(ContinuousClock.now - start < .seconds(seconds), what)
            try await Task.sleep(for: .milliseconds(20))
        }
    }

    /// The number on the picture that shows.
    private func number(_ model: PlayerModel) async throws -> Int {
        let file = try #require(await withCheckedContinuation { answer in model.takePicture { answer.resume(returning: $0) } }, "No picture was saved")
        let source = try #require(CGImageSourceCreateWithURL(file as CFURL, nil)), picture = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
        var dots = [UInt8](repeating: 0, count: 640 * 360 * 4)
        let context = try #require(CGContext(data: &dots, width: 640, height: 360, bitsPerComponent: 8, bytesPerRow: 640 * 4,
                                             space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
        context.draw(picture, in: CGRect(x: 0, y: 0, width: 640, height: 360))
        return (0..<10).reduce(0) { $0 + (dots[(290 * 640 + $1 * 64 + 32) * 4] > 120 ? 1 << $1 : 0) }
    }

    /// Other suites run beside this one and can hold up the main thread for seconds. Then no picture is shown, and none can be looked at.
    private func calm() async throws {
        let start = ContinuousClock.now
        var inARow = 0
        while inARow < 10, ContinuousClock.now - start < .seconds(60) {
            let before = ContinuousClock.now
            try await Task.sleep(for: .milliseconds(20))
            inARow = ContinuousClock.now - before < .milliseconds(60) ? inARow + 1 : 0
        }
    }

    /// Also where the clock comes only once for each picture, as on an iPad.
    @Test(arguments: [false, true]) func thePictureBelongsToItsMoment(inParts: Bool) async throws {
        #if !os(macOS)
        // That one knows by itself.
        guard inParts else { return }
        #endif
        UserDefaults.standard.set(inParts, forKey: "ScreenInParts")
        defer { UserDefaults.standard.removeObject(forKey: "ScreenInParts") }
        let easesOff = PictureSettings.easesOff
        PictureSettings.easesOff = false
        // Also on a chip for which this is little to do.
        UserDefaults.standard.set(3, forKey: "PicturesAhead")
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/counts.mp4")
        let store = try #require(UserDefaults(suiteName: name)), wishes = TrackWishes(title: "tt1", store: store), set = ShaderSet.anime4K(size: 0)
        wishes.keep(picture: PictureLook(preset: .own, shaders: set))
        let model = PlayerModel(item: PlayerItem(url: film, title: "A"), pick: .apple, reader: { AppleFilmReader() }, wishes: wishes)
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            #if os(macOS)
            window.orderOut(nil)
            #endif
            PictureSettings.easesOff = easesOff
            UserDefaults.standard.removeObject(forKey: "PicturesAhead")
            UserDefaults().removePersistentDomain(forName: name)
        }
        model.start(outOfSight: false)
        try await wait(40, "a player") { model.picture != nil && model.usesApple }
        try show(try #require(model.picture))
        try await wait(40, "the shaders") { model.showing && model.phase == .ready && model.pictureState == .working(set) }
        let player = try #require((model.picture as? AppleSurface)?.video.player)
        var said: [String] = []

        /// Where the film is and what shows, once while it plays or three times while it stands still.
        func look(_ what: String) async throws {
            var before = 0.0, seen = 0, after = 0.0
            for _ in 0..<10 {
                try await calm()
                before = player.currentTime().seconds; seen = try await number(model); after = player.currentTime().seconds
                if after - before < 0.3 { break }
            }
            said.append("\(what): \(seen) between \(before * 24) and \(after * 24), \(model.pictureLoad?.waiting ?? -1) wait")
            // A picture is handed to the screen a little early, and one may be late on a slow Mac.
            #expect(Double(seen) > before * 24 - 3.5 && Double(seen) < after * 24 + 2.5, "\(what)")
        }
        func moved(to place: Double) async throws {
            model.seek(to: place)
            try await wait(10, "the film to go on from \(place)") { abs(player.currentTime().seconds - place) < 0.6 }
            try await Task.sleep(for: .milliseconds(700))
        }

        try await wait(20, "pictures ahead of their time") { (model.pictureLoad?.waiting ?? 0) > 0 }
        for _ in 0..<3 { try await look("plays") }
        try await moved(to: 12)
        try await look("after going on to 12")
        try await moved(to: 3)
        try await look("after going back to 3")
        model.seek(to: player.currentTime().seconds - 0.3)
        try await Task.sleep(for: .milliseconds(500))
        try await look("after a small step back")

        model.pause()
        try await Task.sleep(for: .milliseconds(500))
        func stands(_ what: String) async throws {
            let place = player.currentTime().seconds, seen = try await number(model)
            said.append("\(what): \(seen) at \(place * 24), \(model.pictureLoad?.waiting ?? -1) wait")
            #expect(abs(Double(seen) - (place * 24 + 0.01).rounded(.down)) <= 1, "\(what)")
        }
        try await stands("paused")
        // Nothing is drawn while nothing changes, which keeps the device cool. Whatever happens then still shows, as all of this does.
        try await wait(8, "the drawing to rest") { model.pictureLoad?.rests == true }
        for way in [1, 1, -1, -1, -1] {
            model.step(way)
            try await Task.sleep(for: .milliseconds(400))
            try await stands("a step of \(way)")
        }
        for place in [8.0, 8.5, 2.0] {
            model.seek(to: place)
            try await Task.sleep(for: .milliseconds(700))
            try await stands("paused at \(place)")
        }
        try await wait(8, "the drawing to rest again") { model.pictureLoad?.rests == true }
        model.play()
        try await wait(1, "the drawing to go on") { model.pictureLoad?.rests == false }
        try await Task.sleep(for: .milliseconds(700))
        try await look("plays again")
        print(said.map { "RESULT ahead \($0)" }.joined(separator: "\n"))
        #expect(model.pictureState == .working(set))
        // For three seconds of four only a corner moves, and the blocks that count.
        #expect((model.pictureLoad?.parts ?? 0) > 20, "\(String(describing: model.pictureLoad))")
    }
}
