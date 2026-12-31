import Metal
import SwiftUI
import Testing
@testable import PPlay

/// Films that are opened, moved about in and closed again and again. Nothing of them may stay behind.
@Suite(.serialized) @MainActor struct SoakTests {
    /// What is left of a player after it was closed.
    private final class Left {
        weak var model: PlayerModel?
        weak var picture: PlatformView?
        var isGone: Bool { model == nil && picture == nil }
        var words: String { [model.map { _ in "its model" }, picture.map { "its \(type(of: $0))" }].compactMap { $0 }.joined(separator: " and ") }
    }

    struct Kind: CustomTestStringConvertible {
        var pick: PlayerPick, film: String
        var testDescription: String { "\(film) in \(pick.rawValue)" }
    }

    /// GitHub's virtual Macs stop the app as soon as mpv enlarges a film with a table, and their simulators need minutes for one that
    /// has to be stored again.
    nonisolated static var kinds: [Kind] {
        #if os(macOS)
        let apple = ["anime.mkv", "talk.mkv", "h264.ts"], isVirtual = MTLCreateSystemDefaultDevice()?.name.contains("Paravirtual") != false
        return apple.map { Kind(pick: .apple, film: $0) } + (isVirtual ? [] : apple.map { Kind(pick: .mpv, film: $0) })
        #else
        return [Kind(pick: .apple, film: "talk.mkv"), Kind(pick: .mpv, film: "talk.mkv")]
        #endif
    }

    @Test(.timeLimit(.minutes(10)), arguments: kinds)
    func aClosedFilmLeavesNothingBehind(kind: Kind) async throws {
        let pick = kind.pick, name = kind.film
        UserDefaults.standard.register(defaults: ["silent": true])
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/\(name)")
        var sizes: [Int] = [], left: [Left] = [], worst = Duration.zero
        for turn in 0..<8 {
            let (now, slowest) = try await watch(film, pick, turn)
            left.append(now)
            worst = max(worst, slowest)
            let since = ContinuousClock.now
            while !now.isGone, ContinuousClock.now - since < .seconds(8) { try await Task.sleep(for: .milliseconds(50)) }
            sizes.append(Self.memory())
        }
        let stayed = left.map(\.words).filter { !$0.isEmpty }
        Self.say("RESULT soak \(pick.rawValue) \(name): \(sizes.map(String.init).joined(separator: " ")) MB, slowest move \(worst), left \(stayed)")
        #expect(stayed.isEmpty, "\(sizes) MB")
        // The first ones fill caches that stay, and one can still be on its way out while it is measured.
        let later = sizes[5...].min() ?? 0
        #expect(later - sizes[3] < 60, "\(sizes) MB")
    }

    /// Someone who can't leave anything alone. After all of it the film plays on, with what was chosen last.
    @Test(.timeLimit(.minutes(10)), arguments: kinds)
    func aRestlessViewerBreaksNothing(kind: Kind) async throws {
        UserDefaults.standard.register(defaults: ["silent": true])
        let films = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films"), film = films.appending(path: kind.film)
        let sound = SoundSettings.look(for: .current)
        defer { SoundSettings.keep(sound, for: .current) }
        let extra = FileManager.default.temporaryDirectory.appending(path: "Restless.srt")
        let lines = (0..<30).map { "\($0 + 1)\n00:00:\(String(format: "%02d", $0)),100 --> 00:00:\(String(format: "%02d", $0)),900\nLine \($0)\n" }
        try lines.joined(separator: "\n").write(to: extra, atomically: true, encoding: .utf8)
        for turn in 0..<4 {
            var dice = Dice(state: UInt64(turn) * 7919 + 17), did: [String] = []
            let (left, _) = try await visit(film, kind.pick, turn) { model, until in
                _ = try await until(.seconds(40), "a picture") { model.showing && model.duration > 0 }
                for step in 0..<120 {
                    did.append(act(on: model, extra, &dice))
                    // Now and then all at once, and now and then with a moment between.
                    if dice.next() % 3 == 0 { try await Task.sleep(for: .milliseconds(Int(dice.next() % 260))) }
                    if case .failed(let why) = model.phase { Issue.record("\(why), turn \(turn) step \(step) after \(did.suffix(12))"); return .zero }
                }
                model.setSpeed(1)
                model.tryPicture(nil)
                let line = model.subtitles.last?.id ?? 0, voice = model.audio.last?.id
                model.selectSubtitles(line)
                if let voice { model.selectAudio(voice) }
                let place = model.duration * 0.3
                model.seek(to: place)
                model.resume()
                let last = did.suffix(12).joined(separator: ", ")
                let slowest = try await until(.seconds(30), "the film goes on from \(place) after \(last)") {
                    model.time > place + 0.2 && model.time < place + 8 && !model.buffering && !model.paused
                }
                _ = try await until(.seconds(5), "subtitles \(line) and sound \(voice ?? 0) after \(last)") {
                    (model.subtitles.first(where: \.selected)?.id ?? 0) == line && model.audio.first(where: \.selected)?.id == voice
                }
                return slowest
            }
            let since = ContinuousClock.now
            while !left.isGone, ContinuousClock.now - since < .seconds(8) { try await Task.sleep(for: .milliseconds(50)) }
            #expect(left.isGone, "\(left.words) stayed, turn \(turn)")
        }
        Self.say("RESULT restless \(kind.pick.rawValue) \(kind.film): done")
    }

    /// The same numbers every time, so that what breaks once breaks again.
    private struct Dice: RandomNumberGenerator {
        var state: UInt64
        mutating func next() -> UInt64 {
            state &+= 0x9E37_79B9_7F4A_7C15
            var z = state
            z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
            z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
            return z ^ (z >> 31)
        }
    }

    /// Does one thing at random, and says what.
    private func act(on model: PlayerModel, _ extra: URL, _ dice: inout Dice) -> String {
        func number(_ range: ClosedRange<Double>) -> Double { Double.random(in: range, using: &dice) }
        switch Int.random(in: 0..<20, using: &dice) {
        case 0...3:
            let place = model.duration * number(0...0.95), exact = Bool.random(using: &dice)
            model.seek(to: place, exact: exact)
            return "seek \(place) \(exact)"
        case 4, 5:
            let way = Bool.random(using: &dice) ? 10.0 : -10
            model.skip(way)
            return "skip \(way)"
        case 6, 7:
            model.togglePlay()
            return model.paused ? "pause" : "play"
        case 8:
            let way = Bool.random(using: &dice) ? 1 : -1
            model.step(way)
            return "step \(way)"
        case 9, 10:
            let id: Int = ([0] + model.subtitles.map(\.id)).randomElement(using: &dice) ?? 0
            model.selectSubtitles(id)
            return "subtitles \(id)"
        case 11:
            let id: Int = ([0] + model.subtitles.map(\.id)).randomElement(using: &dice) ?? 0
            model.selectSecondSubtitles(id)
            return "second \(id)"
        case 12, 13:
            guard let id = model.audio.randomElement(using: &dice)?.id else { return "no sound" }
            model.selectAudio(id)
            return "sound \(id)"
        case 14:
            let speeds: [Double] = [0.5, 1, 1.25, 2, 3], speed: Double = speeds.randomElement(using: &dice) ?? 1
            model.setSpeed(speed)
            return "speed \(speed)"
        case 15:
            var look = SoundLook()
            look.night = Bool.random(using: &dice)
            look.clearsVoices = Bool.random(using: &dice)
            look.delay = Bool.random(using: &dice) ? 0.1 : 0
            model.setSound(look)
            return "night \(look.night) voices \(look.clearsVoices) delay \(look.delay)"
        case 16:
            #if targetEnvironment(simulator)
            // Drawn by mpv, subtitles stop the simulator's own graphics driver.
            if !model.usesApple { return "nothing" }
            #endif
            var look = PictureLook()
            look.colours.contrast = Int.random(in: -20...20, using: &dice)
            model.tryPicture(look)
            return "contrast \(look.colours.contrast)"
        case 17:
            let delay = number(-2...2)
            model.setSubtitleDelay(delay)
            return "delay \(delay)"
        case 18:
            guard model.phase == .ready, model.subtitles.filter({ $0.label.isAdded }).count < 3 else { return "nothing" }
            guard (try? model.addSubtitles(from: extra)) != nil else { return "no file" }
            return "file"
        default:
            let fills = Bool.random(using: &dice), covered = Int.random(in: 0...40, using: &dice)
            model.setFills(fills)
            model.setCovered(covered)
            return "fills \(fills) covered \(covered)"
        }
    }

    private func watch(_ film: URL, _ pick: PlayerPick, _ turn: Int) async throws -> (Left, Duration) {
        try await visit(film, pick, turn) { model, until in
            var worst = Duration.zero
            _ = try await until(.seconds(40), "a picture") { model.showing && model.duration > 0 }
            for part in [0.6, 0.1, 0.8, 0.3] {
                let place = model.duration * part
                model.seek(to: place)
                if let line = model.subtitles.randomElement() { model.selectSubtitles(line.id) }
                worst = max(worst, try await until(.seconds(30), "the film goes on from \(place)") { model.time > place + 0.2 && model.time < place + 8 && !model.buffering })
            }
            return worst
        }
    }

    private typealias Waiting = @MainActor (Duration, String, () -> Bool) async throws -> Duration

    /// Opens a film in a window, and closes it when that is done.
    private func visit(_ film: URL, _ pick: PlayerPick, _ turn: Int, _ viewer: @MainActor (PlayerModel, Waiting) async throws -> Duration) async throws -> (Left, Duration) {
        let model = PlayerModel(item: PlayerItem(url: film, title: "Soak"), pick: pick, reader: { AppleFilmReader() }), left = Left()
        left.model = model
        model.start(outOfSight: false)
        #if os(macOS)
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 640, height: 360), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.contentView = nil; window.close() }
        #endif
        func show() throws {
            guard let view = model.picture, view.window == nil else { return }
            left.picture = view
            view.frame = CGRect(x: 0, y: 0, width: 640, height: 360)
            #if os(macOS)
            window.contentView = view
            try TestWindow.show(window)
            #else
            let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
            try #require(windows.first).addSubview(view)
            #endif
        }
        var isWatched = FileManager.default.fileExists(atPath: "/tmp/pplay-watched")
        func until(_ limit: Duration, _ what: String, _ isTrue: () -> Bool) async throws -> Duration {
            let began = ContinuousClock.now
            while !isTrue(), ContinuousClock.now - began < limit {
                try show()
                // scripts/cloud-run.sh then writes down what every thread waits for.
                if isWatched, ContinuousClock.now - began > .seconds(18) {
                    isWatched = false
                    try? Data("\(ProcessInfo.processInfo.processIdentifier)".utf8).write(to: URL(filePath: "/tmp/pplay-stuck"))
                }
                try await Task.sleep(for: .milliseconds(20))
            }
            let came = isTrue()
            PlayerLog.finish()
            let log = ((try? String(contentsOf: PlayerLog.file, encoding: .utf8)) ?? "").split(separator: "\n").suffix(5).joined(separator: " / ")
            #expect(came, "\(what), \(pick.rawValue) \(film.lastPathComponent) turn \(turn), after \(ContinuousClock.now - began): \(model.phase) at \(model.time) of \(model.duration), Apple \(model.usesApple), buffering \(model.buffering). \(log)")
            return ContinuousClock.now - began
        }
        let worst = try await viewer(model, until)
        model.picture?.removeFromSuperview()
        model.close()
        return (left, worst)
    }

    /// scripts/cloud-run.sh writes it down. What a test prints is lost there.
    private static func say(_ words: String) {
        guard let file = fopen("/tmp/pplay-said", "a") else { return }
        fputs(words + "\n", file)
        fclose(file)
    }

    private static func memory() -> Int {
        var info = task_vm_info_data_t(), count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        _ = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
        }
        return Int(info.phys_footprint >> 20)
    }
}
