import Foundation
import Testing
@testable import PPlay

/// Lines as people speak them, the same each time.
private struct Speech {
    var state: UInt64
    init(_ seed: UInt64) { state = seed }

    mutating func next() -> Double {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return Double(state >> 33) / Double(UInt64(1) << 31)
    }

    mutating func lines(_ count: Int) -> [Double] {
        var time = 0.0
        return (0..<count).map { _ in
            time += 0.9 + next() * next() * 9
            return time
        }
    }
}

private func srt(_ starts: [Double]) -> Data {
    func clock(_ seconds: Double) -> String {
        let all = Int((seconds * 1000).rounded())
        return String(format: "%02d:%02d:%02d,%03d", all / 3_600_000, all / 60_000 % 60, all / 1000 % 60, all % 1000)
    }
    return Data(starts.enumerated().map { "\($0 + 1)\n\(clock($1)) --> \(clock($1 + 1))\nLine\n" }.joined(separator: "\n").utf8)
}

@Suite struct SubtitleFitTests {
    @Test(arguments: [-42.3, -3.7, 0, 0.8, 31.5]) func findsHowFarAFileIsOff(_ delay: Double) throws {
        var speech = Speech(7)
        let film = speech.lines(400), file = film.map { $0 - delay }.filter { $0 > 0 }
        let found = try #require(SubtitleFit.delay(of: file, to: Array(film[100..<125])))
        #expect(abs(found - delay) < 0.01)
    }

    /// Another language breaks some lines elsewhere, and is a little sooner or later.
    @Test func anotherLanguageIsCloseEnough() throws {
        var speech = Speech(11)
        let film = speech.lines(400)
        var file: [Double] = []
        for line in film { file.append(speech.next() < 0.2 ? line + 1 + speech.next() : line - 5 + (speech.next() - 0.5) * 0.2) }
        let found = try #require(SubtitleFit.delay(of: file.sorted(), to: Array(film[200..<240])))
        #expect(abs(found - 5) < 0.15)
    }

    @Test func leavesAnotherFilmsFileAlone() {
        for seed in 1...12 {
            var speech = Speech(UInt64(seed))
            let film = speech.lines(80), other = speech.lines(400)
            for count in stride(from: 8, through: 80, by: 12) { #expect(SubtitleFit.delay(of: other, to: Array(film.prefix(count))) == nil) }
        }
    }

    @Test func aFewLinesAreNotEnough() {
        var speech = Speech(3)
        let film = speech.lines(60)
        #expect(SubtitleFit.delay(of: film, to: Array(film.prefix(6))) == nil)
        #expect(SubtitleFit.delay(of: [], to: film) == nil)
    }

    @Test func readsEveryKindOfFile() {
        #expect(SubtitleFit.starts(in: Data("1\r\n00:01:02,500 --> 00:01:04,000\r\nCaf\u{e9}\r\n".utf8)) == [62.5])
        #expect(SubtitleFit.starts(in: Data("WEBVTT\n\n01:02.250 --> 01:04.000 line:80%\nA\n\n1:00:00.000 --> 1:00:01.000\nB".utf8)) == [62.25, 3600])
        let styled = "[Events]\nFormat: Layer, Start, End, Text\nDialogue: 0,0:00:09.10,0:00:10.00,B\nDialogue: 0,0:00:02.05,0:00:03.00,A\nDialogue: 1,0:00:02.05,0:00:03.00,A"
        #expect(SubtitleFit.starts(in: Data(styled.utf8)) == [2.05, 9.1])
        #expect(SubtitleFit.starts(in: Data([0xFF, 0xFE]) + "1\n00:00:01,000 --> 00:00:02,000\nA".data(using: .utf16LittleEndian)!) == [1])
        #expect(SubtitleFit.starts(in: Data("<html>404</html>".utf8)).isEmpty)
    }
}

@MainActor @Suite struct SubtitleFitterTests {
    private func playing(late: Double, ahead: Bool = true) throws -> (model: PlayerModel, player: StandIn, file: URL) {
        var speech = Speech(5)
        let film = speech.lines(200)
        let file = FileManager.default.temporaryDirectory.appending(path: "\(UUID().uuidString).srt")
        try srt(film.map { $0 + 10 - late }).write(to: file)
        let player = StandIn()
        player.ownLines = Array(film[50..<90]).map { $0 + 10 }
        player.knowsLinesAhead = ahead
        let item = PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A", subtitles: [.init(url: file, title: "", language: "en")])
        let model = PlayerModel(item: item, mpv: { player })
        model.start()
        player.say(.ready)
        return (model, player, file)
    }

    private func show(_ id: Int, _ player: StandIn) {
        player.say(.tracks(audio: [], subtitles: [
            PlayerTrack(id: 1, name: "French", selected: id == 1, label: TrackLabel(language: "fr")),
            PlayerTrack(id: 2, name: "English", selected: id == 2, label: TrackLabel(language: "en", title: "", isAdded: true)),
        ]))
    }

    private func wait(until done: () -> Bool) async throws {
        for _ in 0..<300 where !done() { try await Task.sleep(for: .milliseconds(10)) }
    }

    @Test func aFileMovesByItselfAndOnlyWhileItIsShown() async throws {
        let (model, player, file) = try playing(late: 2.4)
        defer { model.close(); try? FileManager.default.removeItem(at: file) }
        show(2, player)
        try await wait { model.choices.subtitleDelay != 0 }
        #expect(model.choices.subtitleDelay == 2.4)
        #expect(player.delays == [2.4])
        #expect(model.notice?.contains("later") == true)
        show(1, player)
        #expect(model.choices.subtitleDelay == 0, "the film's own are where they belong")
    }

    @Test func whatTheViewerSetStays() async throws {
        let (model, player, file) = try playing(late: 2.4)
        defer { model.close(); try? FileManager.default.removeItem(at: file) }
        model.setSubtitleDelay(1)
        show(2, player)
        try await Task.sleep(for: .milliseconds(300))
        #expect(model.choices.subtitleDelay == 1)
        #expect(model.fitter.state == .off)
        model.fitSubtitles(asked: true)
        try await wait { model.fitter.state != .looking }
        #expect(model.choices.subtitleDelay == 2.4, "asked for, it counts")
    }

    /// mpv has to follow the film's own in the place of the second language, so only when someone asks.
    @Test func itWaitsToBeAskedWhereItCostsSomething() async throws {
        let (model, player, file) = try playing(late: -1.5, ahead: false)
        defer { model.close(); try? FileManager.default.removeItem(at: file) }
        show(2, player)
        #expect(model.fitter.state == .off)
        #expect(model.subtitlesToFit?.own.id == 1)
        model.fitSubtitles(asked: true)
        try await wait { model.fitter.state != .looking }
        #expect(model.choices.subtitleDelay == -1.5)
    }
}
