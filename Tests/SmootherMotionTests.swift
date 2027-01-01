#if os(macOS)
import AVFoundation
import ObjectiveC
import os
import Testing
@testable import PPlay

/// "Smoother motion" by itself. A picture in between takes the neural engine about as long as it is from one call of the clock to the next, and the film's own
/// pictures may not be left out for that.
@Suite(.serialized) @MainActor struct SmootherMotionTests {
    private typealias Done = @convention(block) (CVPixelBuffer?) -> Void
    private typealias Between = @convention(c) (AnyObject, Selector, CVPixelBuffer, CMTime, CVPixelBuffer, CMTime, @escaping Done) -> Void
    private typealias BetweenBlock = @convention(block) (AnyObject, CVPixelBuffer, CMTime, CVPixelBuffer, CMTime, @escaping Done) -> Void

    @Test(.enabled(if: SMPVFrameStage.can(Shaders.betweenPictures, width: 1280, height: 720, bits: 8)), .timeLimit(.minutes(3)))
    func theFilmKeepsAllOfItsPictures() async throws {
        // Tests are never heard.
        UserDefaults.standard.register(defaults: ["silent": true])
        let name = "SmootherMotionTests-\(UUID().uuidString)", place = URL.temporaryDirectory.appending(path: "\(name).mp4")
        defer { try? FileManager.default.removeItem(at: place) }
        try await EngineHeldTests.film(at: place)

        // How many were asked for.
        let asked = OSAllocatedUnfairLock(initialState: 0), selector = NSSelectorFromString("between:time:and:time:done:")
        let method = try #require(class_getInstanceMethod(SMPVFrameStage.self, selector)), before = method_getImplementation(method)
        let real = unsafeBitCast(before, to: Between.self)
        let counts: BetweenBlock = { stage, first, from, second, to, done in
            asked.withLock { $0 += 1 }
            real(stage, selector, first, from, second, to, done)
        }
        method_setImplementation(method, imp_implementationWithBlock(counts))
        defer { method_setImplementation(method, before) }

        let defaults = UserDefaults.standard, motion = defaults.object(forKey: PictureSettings.Key.motion)
        defaults.set(true, forKey: PictureSettings.Key.motion)
        let store = try #require(UserDefaults(suiteName: name)), wishes = TrackWishes(title: "tt1", store: store)
        wishes.keep(picture: PictureLook(preset: .plain))
        defer {
            defaults.set(motion, forKey: PictureSettings.Key.motion)
            UserDefaults().removePersistentDomain(forName: name)
        }

        // Other suites run beside this one and need the neural engine as well. So the best of four goes counts, each with a player of its own, because
        // pictures in between that had to give way once don't come back in the same one.
        var goes: [(left: Int, made: Int, load: PictureLoad)] = []
        // The panel doesn't call it too much either.
        func isRight(_ go: (left: Int, made: Int, load: PictureLoad)) -> Bool { go.left <= 1 && go.made > 60 && go.load.milliseconds < go.load.limit * 0.95 }
        while goes.count < 4, !goes.contains(where: isRight) { goes.append(try await plays(place, wishes, asked)) }
        #expect(goes.contains(where: isRight), "pictures of the film left out and pictures in between made, each in three seconds: \(goes.map { "\($0.left), \($0.made), \($0.load.words)" })")
    }

    /// Where there is no time for them they give way, which nobody is told, so the panel asks: at four times the speed until the film plays as usual again, and with
    /// more pictures a second than any screen could show between them for good.
    @Test(.enabled(if: SMPVFrameStage.can(Shaders.betweenPictures, width: 1280, height: 720, bits: 8)), .timeLimit(.minutes(3)))
    func itIsKnownWhenTheyGiveWay() async throws {
        UserDefaults.standard.register(defaults: ["silent": true])
        let name = "SmootherMotionTests-\(UUID().uuidString)", folder = URL.temporaryDirectory
        let usual = folder.appending(path: "\(name).mp4"), fast = folder.appending(path: "\(name)-100.mp4")
        defer { for place in [usual, fast] { try? FileManager.default.removeItem(at: place) } }
        try await EngineHeldTests.film(at: usual)
        try await EngineHeldTests.film(at: fast, perSecond: 100)
        let defaults = UserDefaults.standard, motion = defaults.object(forKey: PictureSettings.Key.motion)
        defaults.set(true, forKey: PictureSettings.Key.motion)
        let store = try #require(UserDefaults(suiteName: name)), wishes = TrackWishes(title: "tt1", store: store)
        defer {
            defaults.set(motion, forKey: PictureSettings.Key.motion)
            UserDefaults().removePersistentDomain(forName: name)
        }
        func comes(_ seconds: Double, _ done: () -> Bool) async throws -> Bool {
            let start = ContinuousClock.now
            while !done(), ContinuousClock.now - start < .seconds(seconds) { try await Task.sleep(for: .milliseconds(20)) }
            return done()
        }

        // Other suites need the neural engine too, and for that alone they can give way for good. So the best of four goes counts here as well.
        wishes.keep(picture: PictureLook(preset: .plain))
        var goes: [[Bool]] = []
        while goes.count < 4, goes.last != [true, true, true] {
            try await with(usual, wishes) { model in
                try await EngineHeldTests.wait(40, "pictures") { model.pictureLoad != nil }
                try await Task.sleep(for: .seconds(1))
                let before = !model.leavesOutBetweens
                // That is 96 a second. Even a screen with 120 has no room between them.
                model.setSpeed(4)
                let during = try await comes(10) { model.leavesOutBetweens }
                model.setSpeed(1)
                goes.append([before, during, try await comes(10) { !model.leavesOutBetweens }])
            }
        }
        #expect(goes.last == [true, true, true], "made before, left out at four times the speed, made again: \(goes)")

        wishes.keep(picture: PictureLook(preset: .film))
        try await with(fast, wishes) { model in
            try await EngineHeldTests.wait(40, "they give way with a hundred a second") { model.leavesOutBetweens }
            try await EngineHeldTests.wait(10, "what is done: \(model.pictureState)") { if case .working = model.pictureState { true } else { false } }
            #expect(model.leavesOutBetweens)
            #expect(model.pictureState.words?.contains("between every two") == true)
            #expect(try #require(model.pictureNow.words).contains("between every two") == false)
            // What gave way isn't the plan's, so there is nothing to keep on anyway.
            #expect(!model.pictureState.easedOff)
        }
    }

    private func with(_ place: URL, _ wishes: TrackWishes, _ then: (PlayerModel) async throws -> Void) async throws {
        let model = PlayerModel(item: PlayerItem(url: place, title: "A"), pick: .apple, reader: { AppleFilmReader() }, wishes: wishes)
        // Almost entirely beside the screen, but not quite, or its clock would stop.
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 960, height: 540), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            window.orderOut(nil)
        }
        model.start(outOfSight: false)
        try await EngineHeldTests.wait(40, "a player") { model.picture != nil && model.usesApple }
        window.contentView = model.picture
        window.setFrameOrigin(try TestWindow.corner)
        window.orderFrontRegardless()
        try await then(model)
    }

    /// What three seconds after a pause cost. The film goes on with pictures in between from the first moment there, and nothing may be left out for that either.
    private func plays(_ place: URL, _ wishes: TrackWishes, _ asked: OSAllocatedUnfairLock<Int>) async throws -> (left: Int, made: Int, load: PictureLoad) {
        asked.withLock { $0 = 0 }
        var cost: (left: Int, made: Int, load: PictureLoad)?
        try await with(place, wishes) { model in
            try await EngineHeldTests.wait(40, "pictures in between: \(model.pictureState)") { asked.withLock { $0 } > 0 && model.pictureLoad != nil }
            try await Task.sleep(for: .seconds(1))
            model.pause()
            try await Task.sleep(for: .seconds(0.5))
            let skipped = try #require(model.pictureLoad).skipped, made = asked.withLock { $0 }
            model.play()
            try await Task.sleep(for: .seconds(3))
            let load = try #require(model.pictureLoad)
            cost = (load.skipped - skipped, asked.withLock { $0 } - made, load)
        }
        return try #require(cost)
    }
}
#endif
