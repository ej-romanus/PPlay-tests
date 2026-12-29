import AVFoundation
import Foundation
import Testing
@testable import PPlay

/// An anime as it is often released, in ten bits of H.264, opened in the middle with Anime4K on. Apple's player can't decode that,
/// so its pictures are stored again while it plays, and Anime4K is drawn over them.
@Suite(.serialized) @MainActor final class AnimeInAppleTests {
    private let name = "AnimeInAppleTests-\(UUID().uuidString)"
    private let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/anime.mkv")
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
        let screen = try #require(NSScreen.main).frame
        window.setFrameOrigin(NSPoint(x: screen.maxX - 4, y: screen.minY + 40))
        window.orderFrontRegardless()
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        view.frame = CGRect(x: 0, y: 0, width: 960, height: 540)
        try #require(windows.first).addSubview(view)
        #endif
    }

    @Test(arguments: [PlayerPick.apple, .automatic]) func playsInApplesPlayerWithAnime4K(pick: PlayerPick) async throws {
        // As who wants all of the shaders, so that a slow Mac draws them too.
        let easesOff = PictureSettings.easesOff
        PictureSettings.easesOff = false
        defer { PictureSettings.easesOff = easesOff }
        let store = try #require(UserDefaults(suiteName: name)), start = ContinuousClock.now
        let wishes = TrackWishes(title: "tt1", store: store), look = PictureLook(preset: .own, shaders: ShaderSet.anime4K(size: 2))
        wishes.keep(picture: look)
        let model = PlayerModel(item: PlayerItem(url: film, title: "A", start: 14), pick: pick, reader: { AppleFilmReader() }, wishes: wishes)
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            UserDefaults().removePersistentDomain(forName: name)
        }
        var said: [String] = [], placed: PlatformView?, last = "", isWatched = FileManager.default.fileExists(atPath: "/tmp/pplay-watched")
        // What happened when, for whoever has to find out why this fails.
        func watch(_ seconds: Double, until done: () -> Bool) async throws -> Bool {
            let began = ContinuousClock.now
            while !done() {
                if ContinuousClock.now - began > .seconds(seconds) { return false }
                if let view = model.picture, view !== placed { placed = view; try show(view) }
                let now = "\(model.usesApple ? "Apple" : "mpv") \(model.phase) shows \(model.showing) \(model.pictureState) \(model.notice ?? "")"
                if now != last { said.append("\(ContinuousClock.now - start) at \(model.time): \(now)") }
                last = now
                // scripts/cloud-run.sh then writes down what every thread waits for.
                if isWatched, model.usesApple, !model.showing, ContinuousClock.now - start > .seconds(14) {
                    isWatched = false
                    try? Data("\(ProcessInfo.processInfo.processIdentifier)".utf8).write(to: URL(filePath: "/tmp/pplay-stuck"))
                }
                try await Task.sleep(for: .milliseconds(50))
            }
            return true
        }
        model.start(outOfSight: false)
        let shows = try await watch(45) { model.showing && model.phase == .ready }
        let draws = try await watch(30) { if case .working = model.pictureState { true } else { false } }
        // Getting the shaders ready can take as long as the film.
        model.seek(to: 12)
        if model.paused { model.play() }
        let goesOn = try await watch(25) { model.time > 16 && model.time < 30 && !model.paused }
        if let load = model.pictureLoad { said.append("Shaders take \(load.milliseconds) of \(load.limit) ms, \(load.skipped) skipped") }
        model.refreshInfo()
        try await Task.sleep(for: .milliseconds(200))
        said += (model.info?.rows ?? []).map { "\($0.name): \($0.value)" }
        PlayerLog.finish()
        said += ((try? String(contentsOf: PlayerLog.file, encoding: .utf8)) ?? "").split(separator: "\n").suffix(6).map(String.init)
        print(said.map { "RESULT anime \(pick) \($0)" }.joined(separator: "\n"))
        #expect(shows && draws && goesOn && model.usesApple, "\(said.joined(separator: "\n"))")
    }

    /// Drawn films stand still for several pictures at a time, and so does more than half of this one.
    @Test(arguments: [HDRLift.off, .strong]) func whatStandsStillIsWorkedOutOnce(lift: HDRLift) async throws {
        let easesOff = PictureSettings.easesOff
        PictureSettings.easesOff = false
        defer { PictureSettings.easesOff = easesOff }
        let store = try #require(UserDefaults(suiteName: name)), wishes = TrackWishes(title: "tt1", store: store)
        var look = PictureLook(preset: .own, shaders: ShaderSet.anime4K(size: 0))
        look.lift = lift
        wishes.keep(picture: look)
        let model = PlayerModel(item: PlayerItem(url: film.deletingLastPathComponent().appending(path: "talk.mp4"), title: "A"), pick: .apple,
                                reader: { AppleFilmReader() }, wishes: wishes)
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            UserDefaults().removePersistentDomain(forName: name)
        }
        var placed: PlatformView?, most = 0
        model.start(outOfSight: false)
        let began = ContinuousClock.now
        while most < 20, ContinuousClock.now - began < .seconds(60) {
            if let view = model.picture, view !== placed { placed = view; try show(view) }
            most = max(most, model.pictureLoad?.stills ?? 0)
            // The film may be over before the shaders are ready.
            if model.showing, model.time > 8 || model.paused { model.seek(to: 0); if model.paused { model.play() } }
            try await Task.sleep(for: .milliseconds(100))
        }
        let state = "\(most) stood still, \(model.pictureState), \(model.phase) at \(model.time)"
        print("RESULT still pictures: \(state)")
        #expect(most >= 20, "\(state)")
        if case .stopped = model.pictureState { Issue.record("The shaders gave up: \(state)") }
    }
}
