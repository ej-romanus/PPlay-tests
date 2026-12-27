#if os(macOS)
import AppKit
import Testing
@testable import PPlay

/// Films that are opened, moved about in and closed again and again. Nothing of them may stay behind. Only on the Mac, because GitHub's
/// simulators have too much to do with a single film.
@Suite(.serialized) @MainActor struct SoakTests {
    /// What is left of a player after it was closed.
    private final class Left {
        weak var model: PlayerModel?
        weak var picture: PlatformView?
        var isGone: Bool { model == nil && picture == nil }
        var words: String { [model.map { _ in "its model" }, picture.map { "its \(type(of: $0))" }].compactMap { $0 }.joined(separator: " and ") }
    }

    @Test(.timeLimit(.minutes(10)), arguments: [PlayerPick.apple, .mpv], ["anime.mkv", "talk.mkv", "h264.ts"])
    func aClosedFilmLeavesNothingBehind(pick: PlayerPick, name: String) async throws {
        UserDefaults.standard.register(defaults: ["silent": true])
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/\(name)")
        var sizes: [Int] = [], left: [Left] = [], worst = Duration.zero
        for turn in 0..<10 {
            let (now, slowest) = try await watch(film, pick, turn)
            left.append(now)
            worst = max(worst, slowest)
            let since = ContinuousClock.now
            while !now.isGone, ContinuousClock.now - since < .seconds(8) { try await Task.sleep(for: .milliseconds(50)) }
            sizes.append(Self.memory())
        }
        let stayed = left.map(\.words).filter { !$0.isEmpty }
        print("RESULT soak \(pick.rawValue) \(name): \(sizes.map(String.init).joined(separator: " ")) MB, slowest move \(worst), left \(stayed)")
        #expect(stayed.isEmpty, "\(sizes) MB")
        // The first ones fill caches that stay.
        #expect(sizes[9] - sizes[4] < 60, "\(sizes) MB")
    }

    private func watch(_ film: URL, _ pick: PlayerPick, _ turn: Int) async throws -> (Left, Duration) {
        let model = PlayerModel(item: PlayerItem(url: film, title: "Soak"), pick: pick, reader: { AppleFilmReader() }), left = Left()
        left.model = model
        model.start(outOfSight: false)
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 640, height: 360), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.contentView = nil; window.close() }
        func show() throws {
            guard let view = model.picture, view.window == nil else { return }
            left.picture = view
            view.frame = CGRect(x: 0, y: 0, width: 640, height: 360)
            window.contentView = view
            try TestWindow.show(window)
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
        var worst = Duration.zero
        _ = try await until(.seconds(40), "a picture") { model.showing && model.duration > 0 }
        for part in [0.6, 0.1, 0.8, 0.3] {
            let place = model.duration * part
            model.seek(to: place)
            if let line = model.subtitles.randomElement() { model.selectSubtitles(line.id) }
            worst = max(worst, try await until(.seconds(30), "the film goes on from \(place)") { model.time > place + 0.2 && model.time < place + 8 && !model.buffering })
        }
        model.picture?.removeFromSuperview()
        model.close()
        return (left, worst)
    }

    private static func memory() -> Int {
        var info = task_vm_info_data_t(), count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        _ = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
        }
        return Int(info.phys_footprint >> 20)
    }
}
#endif
