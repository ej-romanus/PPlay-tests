import Foundation
import Testing
@testable import PPlay

/// Lines as people speak them, the same each time.
private struct Talker {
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

    /// The same with an end.
    mutating func ranges(_ count: Int) -> [Range<Double>] {
        let starts = lines(count)
        return starts.indices.map { starts[$0]..<min(starts[$0] + 0.8 + next() * 2, $0 + 1 < count ? starts[$0 + 1] : .infinity) }
    }

    /// What there is to hear while these are said, over something like music.
    mutating func heard(_ lines: [Range<Double>], until end: Double) -> Heard {
        var levels = (0..<Int(end * 50)).map { Float(-50 + 5 * sin(Double($0) / 50) + next()) }
        var voices = levels.map { _ in Float(0.01 + 0.05 * next()) }
        for line in lines where line.lowerBound < end {
            let pace = 3.5 + next() * 2
            for place in Int(line.lowerBound * 50)..<min(levels.count, Int(line.upperBound * 50)) {
                levels[place] = Float(-32 + 9 * sin(2 * .pi * pace * Double(place) / 50) + 3 * next())
                voices[place] = Float(0.99 - 0.1 * next())
            }
        }
        return Heard(levels: levels, voices: voices)
    }
}

private extension Heard {
    func first(_ seconds: Double) -> Heard { Heard(levels: Array(levels.prefix(Int(seconds * 50))), voices: Array(voices.prefix(Int(seconds * 50)))) }
}

extension SubtitleFit {
    /// With the network from the app's files.
    fileprivate static func answer(for file: [Range<Double>], from clues: Clues) -> Answer? { answer(for: file, from: clues, speech: speech(in: clues)) }
}

private extension SubtitleTiming {
    /// The file that needs this timing to fit the film.
    func file(for film: [Range<Double>]) -> [Range<Double>] {
        film.map { moment(at: $0.lowerBound)..<moment(at: $0.upperBound) }.filter { $0.lowerBound > 0 }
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
        var speech = Talker(7)
        let film = speech.lines(400), file = film.map { $0 - delay }.filter { $0 > 0 }
        let found = try #require(SubtitleFit.delay(of: file, to: Array(film[100..<125])))
        #expect(abs(found - delay) < 0.01)
    }

    /// Another language breaks some lines elsewhere, and is a little sooner or later.
    @Test func anotherLanguageIsCloseEnough() throws {
        var speech = Talker(11)
        let film = speech.lines(400)
        var file: [Double] = []
        for line in film { file.append(speech.next() < 0.2 ? line + 1 + speech.next() : line - 5 + (speech.next() - 0.5) * 0.2) }
        let found = try #require(SubtitleFit.delay(of: file.sorted(), to: Array(film[200..<240])))
        #expect(abs(found - 5) < 0.15)
    }

    @Test func leavesAnotherFilmsFileAlone() {
        for seed in 1...12 {
            var speech = Talker(UInt64(seed))
            let film = speech.lines(80), other = speech.lines(400)
            for count in stride(from: 8, through: 80, by: 12) { #expect(SubtitleFit.delay(of: other, to: Array(film.prefix(count))) == nil) }
        }
    }

    @Test func aFewLinesAreNotEnough() {
        var speech = Talker(3)
        let film = speech.lines(60)
        #expect(SubtitleFit.delay(of: film, to: Array(film.prefix(6))) == nil)
        #expect(SubtitleFit.delay(of: [], to: film) == nil)
    }

    private func starts(in data: Data) -> [Double] { SubtitleFit.lines(in: data).map(\.lowerBound) }

    @Test(arguments: SubtitleTiming.rates) func aFileForAnotherFrameRateIsStretched(_ rate: Double) throws {
        var speech = Talker(13)
        let film = speech.lines(400), right = SubtitleTiming(delay: 6, rate: rate)
        let found = try #require(SubtitleFit.timing(of: film.map(right.moment), to: Array(film[100..<150])))
        #expect(found.rate == rate)
        #expect(found.distance(to: right, at: film[125]) < 0.05)
    }

    @Test(arguments: [SubtitleTiming(), .init(delay: 3.4), .init(delay: -22), .init(delay: 2, rate: 25 / 23.976), .init(delay: 0, rate: 24.0 / 25)])
    func hearsWhereAFileBelongs(_ right: SubtitleTiming) throws {
        var speech = Talker(17)
        let film = speech.ranges(400), clues = SubtitleFit.Clues(heard: speech.heard(film, until: 400), now: 400)
        let answer = try #require(SubtitleFit.answer(for: right.file(for: film), from: clues))
        #expect(answer.isHeard)
        #expect(answer.timing.rate == right.rate)
        #expect(answer.timing.distance(to: right, at: 300) < 0.3)
    }

    /// Someone jumped to the middle of the film, so most of it is missing.
    @Test func hearsAPartOfTheFilm() throws {
        var speech = Talker(19)
        let film = speech.ranges(800), right = SubtitleTiming(delay: -4)
        var heard = speech.heard(film, until: 1300)
        for place in 0..<50_000 { (heard.levels[place], heard.voices[place]) = (.nan, .nan) }
        let answer = try #require(SubtitleFit.answer(for: right.file(for: film), from: SubtitleFit.Clues(heard: heard, now: 1290)))
        #expect(answer.timing.distance(to: right, at: 1200) < 0.3)
    }

    @Test func soundAloneMustNotPutAnotherFilmsFileAnywhere() {
        for seed in 20...27 {
            var speech = Talker(UInt64(seed))
            let film = speech.ranges(300), other = speech.ranges(300), heard = speech.heard(film, until: 600)
            #expect(SubtitleFit.answer(for: other, from: SubtitleFit.Clues(heard: heard, now: 600)) == nil)
            #expect(SubtitleFit.answer(for: film, from: SubtitleFit.Clues(heard: heard.first(20), now: 20)) == nil, "too little")
        }
    }

    /// The film goes on after a minute that the file knows nothing of.
    @Test func aBreakInTheFilmIsFollowed() throws {
        var speech = Talker(23)
        let film = speech.ranges(300), after = film.map { $0.lowerBound < 300 ? $0 : $0.lowerBound + 60..<$0.upperBound + 60 }
        let heard = speech.heard(after, until: 480)
        let before = try #require(SubtitleFit.answer(for: film, from: SubtitleFit.Clues(heard: heard.first(290), now: 290)))
        #expect(before.timing.distance(to: SubtitleTiming(), at: 290) < 0.2 && before.likely > SubtitleFit.sure)
        let later = try #require(SubtitleFit.answer(for: film, from: SubtitleFit.Clues(heard: heard, now: 480)))
        #expect(later.timing.distance(to: SubtitleTiming(delay: 60), at: 480) < 0.2 && later.likely > SubtitleFit.sure)
    }

    /// Each is up to 0.4 seconds too soon or too late on its own, which moving the whole file can't change.
    @Test func eachLineGoesWhereSomebodyBeginsToSpeak() throws {
        var speech = Talker(29)
        let right = speech.ranges(80), heard = speech.heard(right, until: 300), timing = SubtitleTiming(delay: 4, rate: 25 / 23.976)
        let file = right.map { line in
            let step = (speech.next() - 0.5) * 0.8
            return timing.moment(at: line.lowerBound + step)..<timing.moment(at: line.upperBound + step)
        }
        let talk = try #require(SubtitleFit.speech(in: SubtitleFit.Clues(heard: heard, now: 100)))
        let places = SubtitleFit.places(for: file, timing: timing, at: 100, speech: talk)
        // Without a pause before it, nobody can hear where a line begins.
        let steps = right.indices.dropFirst().filter { right[$0].lowerBound - right[$0 - 1].upperBound > 0.4 }.compactMap { place in
            places.pairs.first { $0.file == file[place].lowerBound }.map { abs($0.film - right[place].lowerBound) }
        }
        #expect(steps.count >= 30)
        #expect(steps.count { $0 < 0.1 } >= steps.count * 9 / 10, "\(steps)")
        #expect(zip(places.pairs, places.pairs.dropFirst()).allSatisfy { $0.film < $1.film && $0.file < $1.file }, "no line comes before the one ahead of it")
        #expect(places.data?.count == places.pairs.count * 16)
    }

    /// Where nobody is heard, or where signs lie over each other, the file as a whole counts.
    @Test func otherLinesStayWhereTheyAre() {
        let file = (0..<20).map { Double($0) * 4..<Double($0) * 4 + 2 }, timing = SubtitleTiming(delay: 1)
        let silent = SubtitlePlaces(file, timing: timing, in: 0..<100) { _ in nil }
        #expect(!silent.pairs.isEmpty && silent.pairs.allSatisfy { abs(timing.place(of: $0.file) - $0.film) < 0.001 })
        let signs = (0..<20).map { Double($0) * 4..<Double($0) * 4 + 9 }
        #expect(SubtitlePlaces(signs, timing: timing, in: 0..<100) { $0 + 0.3 }.pairs.isEmpty)
        #expect(SubtitlePlaces([], timing: timing, in: 0..<100) { $0 }.data == nil)
    }

    @Test func readsEveryKindOfFile() {
        #expect(starts(in: Data("1\r\n00:01:02,500 --> 00:01:04,000\r\nCaf\u{e9}\r\n".utf8)) == [62.5])
        #expect(starts(in: Data("WEBVTT\n\n01:02.250 --> 01:04.000 line:80%\nA\n\n1:00:00.000 --> 1:00:01.000\nB".utf8)) == [62.25, 3600])
        let styled = "[Events]\nFormat: Layer, Start, End, Text\nDialogue: 0,0:00:09.10,0:00:10.00,B\nDialogue: 0,0:00:02.05,0:00:03.00,A\nDialogue: 1,0:00:02.05,0:00:03.00,A"
        #expect(starts(in: Data(styled.utf8)) == [2.05, 2.05, 9.1])
        #expect(SubtitleFit.lines(in: Data(styled.utf8)).last == 9.1..<10)
        #expect(starts(in: Data([0xFF, 0xFE]) + "1\n00:00:01,000 --> 00:00:02,000\nA".data(using: .utf16LittleEndian)!) == [1])
        for order in [String.Encoding.utf16LittleEndian, .utf16BigEndian] { #expect(starts(in: "1\n00:00:01,000 --> 00:00:02,000\n中文".data(using: order)!) == [1]) }
        #expect(starts(in: Data("<html>404</html>".utf8)).isEmpty)
        #expect(starts(in: Data("99999999999999999999:00:00,000 --> 99999999999999999999:00:01,000\nA\n\n00:00:01,000 --> 00:00:02,000\nB".utf8)) == [1])
    }
}

@MainActor @Suite(.serialized) struct SubtitleFitterTests {
    /// Here it is turned on, but only for as long as the tests run.
    init() { UserDefaults.standard.register(defaults: [SubtitleSettings.fitsKey: true]) }

    private func playing(late: Double, ahead: Bool = true) throws -> (model: PlayerModel, player: StandIn, file: URL) {
        var speech = Talker(5)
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

    /// Its file is for another frame rate, and it has no subtitles of its own.
    private func heard(_ right: SubtitleTiming) throws -> (model: PlayerModel, player: StandIn, file: URL) {
        var speech = Talker(5)
        let film = speech.ranges(200)
        let file = FileManager.default.temporaryDirectory.appending(path: "\(UUID().uuidString).srt")
        try srt(right.file(for: film).map(\.lowerBound)).write(to: file)
        let player = StandIn()
        // They end after a second in the file.
        player.heard = speech.heard(film.map { $0.lowerBound..<min($0.upperBound, $0.lowerBound + 1) }, until: 400)
        let item = PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A", subtitles: [.init(url: file, title: "", language: "en")])
        let model = PlayerModel(item: item, mpv: { player })
        model.start()
        player.say(.ready)
        player.say(.time(400, duration: 6000, buffered: 420))
        return (model, player, file)
    }

    private func showFile(_ player: StandIn) {
        player.say(.tracks(audio: [], subtitles: [PlayerTrack(id: 1, name: "English", selected: true, label: TrackLabel(language: "en", title: "", isAdded: true))]))
    }

    @Test func theSoundIsEnoughAndCanBeTakenBack() async throws {
        let right = SubtitleTiming(delay: 3, rate: 25 / 23.976), (model, player, file) = try heard(right)
        defer { model.close(); try? FileManager.default.removeItem(at: file) }
        showFile(player)
        #expect(model.canFitSubtitles && model.subtitlesToFit == nil)
        model.fitSubtitles(asked: true)
        try await wait { model.fitter.state != .looking }
        #expect(model.choices.subtitleRate == right.rate)
        #expect(model.choices.subtitleTiming.distance(to: right, at: 300) < 0.4)
        #expect(player.rates == [right.rate])
        #expect(model.undoNotice != nil)
        try await wait { !player.places.isEmpty }
        #expect(player.places.last.map { !$0.pairs.isEmpty } == true, "each line has a place of its own then")
        model.undo()
        #expect(model.choices.subtitleTiming == SubtitleTiming() && model.notice == nil && model.undoNotice == nil)
        #expect(player.rates.last == 1 && player.stoppedListening > 0)
        #expect(model.fitter.state == .off, "they stay where the viewer wants them")
    }

    /// Nobody asked, so chance must not move anything.
    @Test func whatIsHeardHasToBeFoundTwice() async throws {
        var speech = Talker(5)
        let film = speech.ranges(200), right = SubtitleTiming(delay: 5), heard = speech.heard(film, until: 400)
        let file = FileManager.default.temporaryDirectory.appending(path: "\(UUID().uuidString).srt")
        try srt(right.file(for: film).map(\.lowerBound)).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        var plan = SubtitleFitter.Plan(), until = 300, looks = 0, found: [SubtitleFit.Answer] = []
        plan.pause = 0.005
        plan.rest = 0.005
        let fitter = SubtitleFitter()
        defer { fitter.stop() }
        fitter.look(at: file, plan: plan) { tell in
            looks += 1
            tell(SubtitleFit.Clues(heard: heard.first(Double(until)), now: Double(until)))
        } current: { found.last?.timing ?? SubtitleTiming() } done: { if let answer = $0 { found.append(answer) } }
        try await wait { looks > 8 }
        #expect(found.isEmpty && fitter.state == .looking)
        until = 340
        try await wait { !found.isEmpty }
        #expect(found.first.map { $0.timing.distance(to: right, at: 300) < 0.4 } == true)
        until = 380
        looks = 0
        try await wait { looks > 8 }
        #expect(found.count == 1 && fitter.state == .fits, "once it fits, nothing moves again")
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
        #expect(model.undoNotice != nil)
        show(1, player)
        #expect(model.choices.subtitleDelay == 0, "the film's own are where they belong")
    }

    @Test func theyOnlyMoveByThemselvesOnceThatIsTurnedOn() async throws {
        let name = "SubtitleFitterTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        // The registered ones count in every store.
        #expect(!SubtitleSettings.fitsUsually)
        store.set(true, forKey: SubtitleSettings.fitsKey)
        #expect(SubtitleSettings.fitThemselves(in: store))
        store.removePersistentDomain(forName: name)
        UserDefaults.standard.set(false, forKey: SubtitleSettings.fitsKey)
        defer { UserDefaults.standard.removeObject(forKey: SubtitleSettings.fitsKey) }
        let (model, player, file) = try playing(late: 2.4)
        defer { model.close(); try? FileManager.default.removeItem(at: file) }
        show(2, player)
        try await Task.sleep(for: .milliseconds(300))
        #expect(model.choices.subtitleDelay == 0 && model.fitter.state == .off)
        model.fitSubtitles(asked: true)
        try await wait { model.fitter.state != .looking }
        #expect(model.choices.subtitleDelay == 2.4, "asked for, it still works")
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
