import Foundation
import Testing
@testable import PPlay

/// MP4s that Apple's player opens by itself, until somebody wants what only the converter does. The film stays in Apple's player then.
@Suite(.serialized) @MainActor final class MP4ConverterTests {
    /// Keeps Apple's player, which reading the film makes.
    private final class Reader: FilmReader {
        private let real = AppleFilmReader()
        var player: PlayerBackend?
        var firstHangs: Bool { real.firstHangs }
        func read(_ item: PlayerItem, at start: TimeInterval, pick: PlayerPick, answer: @escaping (FilmAnswer) -> Void) {
            real.read(item, at: start, pick: pick) { [weak self] found in
                if case .apple(let player) = found { self?.player = player }
                answer(found)
            }
        }
        func stop() { real.stop() }
    }

    private let name = "MP4ConverterTests-\(UUID().uuidString)", reader = Reader()
    #if os(macOS)
    /// Almost entirely beside the screen, but not quite, or its clock would stop.
    private let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 640, height: 360), styleMask: .borderless, backing: .buffered, defer: false)
    #endif

    init() { UserDefaults.standard.register(defaults: ["silent": true]) }

    private func playing(_ file: String, subtitles: [PlayerItem.Subtitle] = []) async throws -> PlayerModel {
        let store = try #require(UserDefaults(suiteName: name)), folder = URL(filePath: #filePath).deletingLastPathComponent()
        let model = PlayerModel(item: PlayerItem(url: folder.appending(path: "Films/\(file)"), title: "A", subtitles: subtitles), pick: .apple,
                                reader: { [reader] in reader }, wishes: TrackWishes(title: "tt1", store: store))
        model.start(outOfSight: false)
        try await wait("a player", for: model) { model.picture != nil && model.usesApple }
        let view = try #require(model.picture)
        #if os(macOS)
        window.isReleasedWhenClosed = false
        window.contentView = view
        window.setFrameOrigin(try TestWindow.corner)
        window.orderFrontRegardless()
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        view.frame = CGRect(x: 0, y: 0, width: 640, height: 360)
        try #require(windows.first).addSubview(view)
        #endif
        try await wait("the first picture", for: model) { model.phase == .ready && model.showing }
        return model
    }

    private func close(_ model: PlayerModel) {
        model.picture?.removeFromSuperview()
        model.close()
        #if os(macOS)
        window.orderOut(nil)
        #endif
        UserDefaults().removePersistentDomain(forName: name)
    }

    private func wait(_ what: String, for model: PlayerModel, until done: () -> Bool) async throws {
        let start = ContinuousClock.now
        while !done() {
            try #require(ContinuousClock.now - start < .seconds(60), "\(what): \(model.phase) at \(model.time), \(model.usesApple ? "Apple" : "mpv"), \(model.notice ?? "")")
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    /// Only the converter knows lines before they are said.
    private var converts: Bool { reader.player?.knowsLinesAhead == true }

    private func goesOn(_ model: PlayerModel, from place: Double) async throws {
        try await wait("the converter", for: model) { converts && model.phase == .ready && model.showing && model.time > place + 0.5 }
        #expect(model.usesApple && model.time < place + 8)
    }

    @Test func movesTheSoundWithoutAnotherPlayer() async throws {
        let output = SoundOutput.current, before = SoundSettings.look(for: output)
        SoundSettings.keep(SoundLook(), for: output)
        defer { SoundSettings.keep(before, for: output) }
        let model = try await playing("talk.mp4")
        defer { close(model) }
        #expect(!converts)
        model.setSound(SoundLook(night: true))
        try await wait("a second of it", for: model) { model.time > 1 }
        #expect(!converts, "that is done on its way out")
        let place = model.time
        model.setSound(SoundLook(delay: 0.2))
        try await goesOn(model, from: place)
        #expect(model.audio.count == 1)
    }

    /// Apple's player begins again by itself, and somebody moves the film before it is there.
    @Test func goesWhereItWasSentWhileItOpensAgain() async throws {
        let output = SoundOutput.current, before = SoundSettings.look(for: output)
        SoundSettings.keep(SoundLook(), for: output)
        defer { SoundSettings.keep(before, for: output) }
        let model = try await playing("talk.mp4")
        defer { close(model) }
        try await wait("its length", for: model) { model.duration > 11 }
        model.setSound(SoundLook(delay: 0.2))
        let start = ContinuousClock.now
        while !converts, start.duration(to: .now) < .seconds(20) { try await Task.sleep(for: .milliseconds(5)) }
        try #require(converts)
        // Of twelve seconds. It may land a little before that, but far behind where it was.
        model.seek(to: 9)
        var least = model.time
        try await wait("the new place", for: model) {
            least = min(least, model.time)
            return model.phase != .opening && model.time > 10
        }
        #expect(least > 4, "It went back to where it was")
    }

    @Test func showsTwoOfItsOwnLanguages() async throws {
        let model = try await playing("lines.mp4", subtitles: [PlayerItem.Subtitle(url: URL(filePath: "/tmp/none.srt"), title: "A file", language: "fre")])
        defer { close(model) }
        let names = Comment(rawValue: model.subtitles.map { "\($0.id) \($0.name) \($0.label)" }.joined(separator: ", "))
        #expect(!converts && model.subtitles.count >= 3, names)
        let english = try #require(model.subtitles.first { $0.label.language == Spoken.code("eng") && !$0.label.isForced }?.id, names)
        let german = try #require(model.subtitles.first { $0.label.language == Spoken.code("ger") && !$0.label.isForced }?.id, names)
        model.selectSubtitles(english)
        let place = model.time
        model.selectSecondSubtitles(german)
        try await goesOn(model, from: place)
        #expect(model.subtitles.count == 3 && model.subtitles.first(where: \.selected)?.id == 1 && model.subtitles.first(where: \.isSecond)?.id == 2, names)
        #expect(model.choices.subtitles == 1 && model.choices.secondSubtitles == 2, "The film opens with these numbers the next time")
    }

    @Test func findsTheSameTrackInAnotherList() {
        let apples = [FilmTrack(language: "en"), FilmTrack(language: "en", forced: true), FilmTrack(language: "de"), FilmTrack(language: "de", forced: true)]
        let own = [FilmTrack(language: "eng"), FilmTrack(language: "ger")]
        #expect((1...6).map { AppleBackend.same($0, of: apples, among: own) } == [1, 1, 2, 2, 3, 4])
        #expect((1...3).map { AppleBackend.same($0, of: own, among: apples) } == [1, 3, 5])
        #expect(AppleBackend.same(2, of: [FilmTrack(language: "en"), FilmTrack(language: "en")], among: [FilmTrack(language: "eng"), FilmTrack(language: "eng")]) == 2)
    }

    /// Nothing in the file says that its pictures are in two halves.
    @Test func looksAtPicturesInTwoHalves() async throws {
        let model = try await playing("halves.mp4")
        defer { close(model) }
        #expect(converts && model.usesApple)
    }
}
