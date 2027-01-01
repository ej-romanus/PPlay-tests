import Foundation
import Testing
@testable import PPlay

/// Stands in for a player, so nothing is opened or heard.
class StandIn: PlayerBackend {
    weak var delegate: PlayerBackendDelegate?
    let view = PlatformView()
    var opened: [(place: TimeInterval, choices: PlayerChoices)] = []
    var link: URL?
    var seeks: [TimeInterval] = []
    var closed = false
    var waits = false
    var knowsTracks = false
    var volumes: [Double] = [], speeds: [Double] = [], steps: [Int] = []
    var fades: [Double] = []
    var reachesTelevision = false
    var reopensForTelevision = true
    var airPlays: [Bool] = [], simpler: [Bool] = []
    func setAirPlays(_ on: Bool) { airPlays.append(on) }
    var changes = 0
    func changedTelevision() { changes += 1 }
    func tryTelevision(simpler: Bool) { self.simpler.append(simpler) }
    var chosenSubtitles: [Int] = []
    var addedSubtitles: [String] = []

    func open(_ item: PlayerItem, at start: TimeInterval, with choices: PlayerChoices) {
        opened.append((start, choices))
        link = item.url
    }
    func close() { closed = true }
    var asksAgain = false
    var renewed: [URL] = []
    func renew(_ item: PlayerItem) { renewed.append(item.url) }
    func play() { say(.paused(false)) }
    func pause() { say(.paused(true)) }
    func seek(to place: TimeInterval, exact: Bool) { seeks.append(place) }
    func step(_ way: Int) { steps.append(way) }
    func setSpeed(_ speed: Double) { speeds.append(speed) }
    func setVolume(_ volume: Double) { volumes.append(volume) }
    func fade(to part: Double) { fades.append(part) }
    func setFills(_ fills: Bool) {}
    func selectAudio(_ id: Int) {}
    func selectSubtitles(_ id: Int) { chosenSubtitles.append(id) }
    func addSubtitles(_ subtitles: [PlayerItem.Subtitle]) { addedSubtitles += subtitles.map(\.title) }
    var pictures: [PictureLook] = [], sounds: [SoundLook] = [], seconds: [Int] = []
    var film: Film?
    var playsSound = true
    var pictureLoad: PictureLoad?
    func setPicture(_ look: PictureLook) { pictures.append(look) }
    var settingsChanges = 0
    func pictureSettingsChanged() { settingsChanges += 1 }
    func setSound(_ look: SoundLook) { sounds.append(look) }
    func canPlay(_ look: SoundLook) -> Bool { playsSound }
    var looks: [SubtitleLook] = []
    func setSubtitleLook(_ look: SubtitleLook) { looks.append(look) }
    var covers: [Int] = []
    var hidden: [Bool] = []
    func hideSubtitles(_ hidden: Bool) { self.hidden.append(hidden) }
    func setCovered(_ part: Int) { covers.append(part) }
    func selectSecondSubtitles(_ id: Int) { seconds.append(id) }
    var delays: [Double] = [], rates: [Double] = []
    func setSubtitleTiming(_ timing: SubtitleTiming) {
        delays.append(timing.delay)
        rates.append(timing.rate)
    }
    /// When the lines of the film's own subtitles begin.
    var ownLines: [Double] = []
    var knowsLinesAhead = true
    func canLearnLines(of id: Int) -> Bool { !ownLines.isEmpty }
    func learnLines(of id: Int, _ tell: @escaping ([Double]) -> Void) { tell(ownLines) }
    /// What there is to hear in the film so far.
    var heard = Heard(), stoppedListening = 0
    var canHear: Bool { heard.seconds > 0 }
    func learnSound(_ tell: @escaping (Heard) -> Void) { tell(heard) }
    var places: [SubtitlePlaces] = []
    func setSubtitlePlaces(_ places: SubtitlePlaces) { self.places.append(places) }
    func stopLearningSound() { stoppedListening += 1 }
    func setSmallWindow(open: Bool) {}
    func requestInfo() {}

    func say(_ event: PlayerEvent) { delegate?.backend(self, event) }
}

/// Like a player that isn't ready yet.
final class QuietStandIn: StandIn {
    override func play() {}
    override func pause() {}
}

/// Stands in for reading the start of a film. The test says what it finds.
final class StandInReader: FilmReader {
    private var answer: ((FilmAnswer) -> Void)?
    var firstHangs = false
    var hasAnswered = true
    var trusts = false
    var reads = 0
    var picks: [PlayerPick] = []
    var stopped = false
    var onSilence: (() -> Void)?
    var renewed: [URL] = []
    func renew(_ item: PlayerItem) { renewed.append(item.url) }

    func read(_ item: PlayerItem, at start: TimeInterval, pick: PlayerPick, answer: @escaping (FilmAnswer) -> Void) {
        reads += 1
        picks.append(pick)
        self.answer = answer
    }

    func stop() {
        stopped = true
        answer = nil
    }

    func say(_ found: FilmAnswer) {
        let answer = self.answer
        self.answer = nil
        answer?(found)
    }
}

@Suite @MainActor struct PlayerModelTests {
    private let item = PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A", start: 60)

    /// The sheet with the tracks can open while the viewer still moves the lines, and either is enough to hide them.
    @Test func subtitlesHideWhileSomethingCoversThem() {
        let (model, player) = playing()
        model.coverSubtitles(true)
        model.moveSubtitles(true)
        model.coverSubtitles(false)
        model.moveSubtitles(false)
        #expect(player.hidden == [true, true, true, false])
    }

    /// A shader that is picked in a sheet can hand the film to the other player, whose lines would show through the sheet.
    @Test func subtitlesStayHiddenWhenAnotherPlayerTakesOver() {
        let (model, player) = playing()
        model.coverSubtitles(true)
        model.retry()
        player.delegate?.backend(player, .ready)
        #expect(player.hidden == [true, true])
    }

    /// The viewer still moves the lines, and the new player's own would stand beside the one that moves.
    @Test func subtitlesStayHiddenWhileTheyAreMovedInAnotherPlayer() {
        var made: [StandIn] = []
        let model = PlayerModel(item: item, mpv: { made.append(StandIn()); return made.last! })
        model.start()
        defer { model.close() }
        made[0].say(.ready)
        model.moveSubtitles(true)
        model.mediaRestarted()
        made[1].say(.ready)
        #expect(made[1].hidden == [true])
        model.moveSubtitles(false)
        #expect(made[1].hidden == [true, false])
    }

    private func playing() -> (PlayerModel, StandIn) {
        let player = StandIn()
        let model = PlayerModel(item: item, mpv: { player })
        model.start()
        player.say(.ready)
        player.say(.time(60, duration: 100, buffered: 80))
        return (model, player)
    }

    @Test func repeatsAndTellsNobodyThatItEnded() async throws {
        let (model, player) = playing()
        defer { model.close() }
        var ends = 0
        model.onReport = { if $0 == .ended { ends += 1 } }
        model.setRepeats(true)
        // Anywhere else it would be a lost connection.
        player.say(.time(99, duration: 100, buffered: 100))
        player.say(.ended)
        // It starts over only once the player has said that it stopped.
        for _ in 1...200 where player.seeks.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
        #expect(ends == 0 && player.seeks.last == 0 && model.phase == .ready)
        model.setRepeats(false)
        model.seek(to: 99)
        player.say(.ended)
        #expect(ends == 1)
    }

    @Test func theSleepTimerComesBeforeRepeating() {
        let (model, player) = playing()
        defer { model.close() }
        var ends = 0
        model.onReport = { if $0 == .ended { ends += 1 } }
        model.setRepeats(true)
        model.mayRepeat = { false }
        player.say(.time(99, duration: 100, buffered: 100))
        player.say(.ended)
        #expect(ends == 1 && model.phase == .ended)
    }

    @Test func fourTurnsAreNone() {
        let (model, _) = playing()
        defer { model.close() }
        model.turnPicture()
        #expect(model.turns == 1)
        for _ in 1...3 { model.turnPicture() }
        #expect(model.turns == 0)
    }

    @Test func opensWhereItStopped() {
        let (model, player) = playing()
        defer { model.close() }
        #expect(player.opened.map(\.place) == [60])
        #expect(model.phase == .ready)
        #expect(model.duration == 100)
        #expect(!model.showing)
        player.say(.picture)
        #expect(model.showing)
    }

    // MARK: Links that run out

    /// Counts how often a new link was asked for.
    private final class Links { var asked = 0 }

    private func renewing(_ fresh: PlayerItem?) -> (PlayerModel, StandIn, Links) {
        let (model, player) = playing()
        let links = Links()
        model.onRenew = {
            links.asked += 1
            return fresh
        }
        return (model, player, links)
    }

    private func wait(until done: () -> Bool) async throws {
        for _ in 0..<300 where !done() { try await Task.sleep(for: .milliseconds(10)) }
    }

    @Test func aLinkThatRanOutIsReplacedAtTheSamePlace() async throws {
        let new = PlayerItem(url: URL(string: "https://example.com/new.mkv")!, title: "Other words", headers: ["Referer": "x"], start: 5)
        let (model, player, links) = renewing(new)
        defer { model.close() }
        var failures = 0
        model.onReport = { if $0 == .failed { failures += 1 } }
        player.say(.picture)
        player.say(.time(80, duration: 100, buffered: 80))
        player.say(.decodesSlowly)
        #expect(model.notice != nil)
        player.say(.notice("Something else"))
        player.say(.failed("Gone"))
        #expect(model.phase == .opening)
        try await wait { player.opened.count == 2 }
        // It says that once for a film.
        player.say(.decodesSlowly)
        #expect(model.notice == "Something else")
        #expect(player.link == new.url && player.opened.last?.place == 80)
        #expect(model.item.title == "A" && model.item.headers == new.headers)
        #expect(failures == 0 && links.asked == 1)
        // The new one doesn't work either, so it isn't the link.
        player.say(.ready)
        player.say(.picture)
        player.say(.failed("Gone"))
        try await wait { model.phase == .failed("Gone") }
        #expect(model.phase == .failed("Gone"))
        #expect(failures == 1 && links.asked == 1)
    }

    @Test func aLinkThatNeverPlayedIsLeftToTheNextSource() {
        let (model, player, links) = renewing(nil)
        defer { model.close() }
        player.say(.failed("Gone"))
        #expect(model.phase == .failed("Gone") && links.asked == 0)
    }

    @Test func withoutANewLinkTheOldOneIsTriedAgain() async throws {
        let (model, player, links) = renewing(nil)
        defer { model.close() }
        player.say(.picture)
        player.say(.failed("Gone"))
        try await wait { model.phase == .failed("Gone") }
        #expect(model.phase == .failed("Gone") && links.asked == 1)
        model.retry()
        try await wait { player.opened.count == 2 }
        #expect(player.opened.count == 2 && player.link == item.url)
    }

    @Test func outOfSightItWaitsForTheViewer() async throws {
        let (model, player, links) = renewing(PlayerItem(url: URL(string: "https://example.com/new.mkv")!, title: "A"))
        defer { model.close() }
        player.say(.picture)
        model.pause()
        model.left()
        player.say(.failed("Gone"))
        #expect(model.phase == .failed("Gone") && links.asked == 0)
        model.returned()
        try await wait { player.opened.count == 2 }
        #expect(links.asked == 1 && player.opened.last?.choices.playing == false)
    }

    @Test func aKeyTurnsOnSubtitlesThatTheViewerCanRead() {
        let (model, player) = playing()
        defer { model.close() }
        func films(_ languages: [String]) -> [PlayerTrack] {
            languages.enumerated().map { PlayerTrack(id: $0.offset + 1, name: $0.element, selected: false, label: TrackLabel(language: $0.element)) }
        }
        let theirs = PlaybackSettings.subtitles(in: .standard)
        player.say(.tracks(audio: [], subtitles: films(["ar", "bg", theirs])))
        #expect(model.readableSubtitles?.id == 3)
        player.say(.tracks(audio: [], subtitles: films(["ar", "bg"])))
        #expect(model.readableSubtitles == nil)
    }

    @Test func subtitlesStayMovedInTheNextEpisode() async throws {
        let name = "PlayerModelTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        func opens(_ label: TrackLabel) -> (PlayerModel, StandIn) {
            let player = StandIn()
            let model = PlayerModel(item: item, mpv: { player }, wishes: TrackWishes(title: "tt1", store: store))
            model.start()
            player.say(.ready)
            player.say(.tracks(audio: [], subtitles: [PlayerTrack(id: 1, name: "English", selected: true, label: label)]))
            return (model, player)
        }
        let label = TrackLabel(language: "en", title: "One", isAdded: true, addon: "Subs")
        let (first, _) = opens(label)
        first.setSubtitleDelay(1)
        first.setSubtitleDelay(1.5)
        first.close()
        #expect(KeptTracks.of("tt1", in: store).delay?.seconds == 1.5)

        let (other, _) = opens(TrackLabel(language: "en"))
        #expect(other.choices.subtitleDelay == 0, "the film's own don't need it")
        other.close()
        let (second, player) = opens(TrackLabel(language: "en", title: "Two", isAdded: true, addon: "Subs"))
        #expect(second.choices.subtitleDelay == 1.5 && player.delays == [1.5])
        player.say(.tracks(audio: [], subtitles: [PlayerTrack(id: 2, name: "French", selected: true, label: TrackLabel(language: "fr"))]))
        #expect(second.choices.subtitleDelay == 0)
        second.setSubtitleDelay(0)
        second.close()
        #expect(KeptTracks.of("tt1", in: store).delay == nil)
    }

    @Test func neverSeeksPastTheEnds() {
        let (model, player) = playing()
        defer { model.close() }
        model.seek(to: 500)
        model.seek(to: -5)
        #expect(player.seeks == [100, 0])
    }

    /// The timeline is there while a stream connects again, and so are the buttons of headphones.
    @Test func aSkipWhileTheFilmOpensAgainCounts() {
        let (model, player) = playing()
        defer { model.close() }
        player.say(.time(50, duration: 100, buffered: 55))
        player.say(.ended)      // far from its end, so the connection broke
        #expect(model.phase == .opening && player.opened.count == 2)
        model.seek(to: 80)
        model.skip(5)
        player.say(.time(50, duration: 100, buffered: 50))
        #expect(model.time == 85 && player.seeks.isEmpty)
        player.say(.ready)
        #expect(player.seeks == [85] && model.time == 85)
    }

    @Test func aSkipBeforeAFilmIsKnownIsNotOne() {
        let player = StandIn()
        let model = PlayerModel(item: item, mpv: { player })
        model.start()
        defer { model.close() }
        model.skip(10)
        player.say(.ready)
        #expect(player.seeks.isEmpty)
    }

    /// Nothing was asked to open yet, so it opens there at once.
    @Test func aSkipBeforeTheNewConnectionOpensThere() async throws {
        let player = StandIn()
        let model = PlayerModel(item: item, mpv: { player })
        var fresh: CheckedContinuation<PlayerItem?, Never>?
        model.onRenew = { await withCheckedContinuation { fresh = $0 } }
        model.start()
        defer { model.close() }
        player.say(.ready)
        player.say(.picture)
        player.say(.time(50, duration: 100, buffered: 55))
        player.say(.failed("Gone"))
        for _ in 1...200 where fresh == nil { try await Task.sleep(for: .milliseconds(10)) }
        model.seek(to: 20)
        fresh?.resume(returning: item)
        for _ in 1...200 where player.opened.count < 2 { try await Task.sleep(for: .milliseconds(10)) }
        player.say(.ready)
        #expect(player.opened.last?.place == 20 && player.seeks.isEmpty)
    }

    @Test func playsAgainFromTheStart() {
        let (model, player) = playing()
        defer { model.close() }
        player.say(.time(99, duration: 100, buffered: 100))
        player.say(.paused(true))
        player.say(.ended)
        #expect(model.phase == .ended)
        #expect(model.time == 100)
        model.togglePlay()
        #expect(player.seeks == [0])
        #expect(model.phase == .ready)
    }

    @Test func aFilmThatEndedDoesNotStartByItselfAfterADragBack() {
        let (model, player) = playing()
        defer { model.close() }
        player.say(.time(99, duration: 100, buffered: 100))
        player.say(.ended)      // mpv says this first
        player.say(.paused(true))
        model.seek(to: 50)
        #expect(model.phase == .ready)
        #expect(model.paused)
        #expect(!model.choices.playing)
    }

    @Test func aChannelThatEndedGetsANewConnection() {
        let player = StandIn()
        let model = PlayerModel(item: PlayerItem(url: item.url, title: "A", start: 0), mpv: { player })
        model.start()
        defer { model.close() }
        player.say(.ready)
        player.say(.time(30, duration: 0, buffered: 30))
        player.say(.ended)
        #expect(model.phase == .ended)
        model.togglePlay()
        #expect(player.seeks.isEmpty)
        #expect(player.opened.count == 2)
        #expect(player.opened.last?.place == 0)
        #expect(player.opened.last?.choices.playing == true)
    }

    @Test func thePlayKeyTriesAgainAfterAFailure() {
        let (model, player) = playing()
        defer { model.close() }
        player.say(.failed("Gone"))
        model.hold()        // such as when headphones are taken out
        model.togglePlay()
        #expect(model.phase == .opening)
        #expect(!model.paused)
        #expect(player.opened.last?.choices.playing == true)
    }

    @Test func nothingIsTriedAgainOutOfSight() {
        let (model, player) = playing()
        defer { model.close() }
        player.say(.failed("Gone"))
        model.left()
        model.togglePlay()
        #expect(player.opened.count == 1)
    }

    @Test func triesAgainWhereItFailed() {
        let (model, player) = playing()
        defer { model.close() }
        player.say(.time(70, duration: 100, buffered: 80))
        #if os(iOS)
        #expect(UIApplication.shared.isIdleTimerDisabled)
        #endif
        player.say(.failed("Gone"))
        #expect(model.phase == .failed("Gone"))
        #if os(iOS)
        #expect(!UIApplication.shared.isIdleTimerDisabled)      // there is nothing left to keep the screen on for
        #endif
        #expect(!model.serverIsUnknown)
        model.retry()
        #expect(model.phase == .opening)
        #expect(player.opened.last?.place == 70)
    }

    @Test func aLostConnectionIsNotTheEnd() {
        let (model, player) = playing()
        defer { model.close() }
        var saved: [TimeInterval] = []
        model.onProgress = { place, _ in saved.append(place) }
        player.say(.time(70, duration: 100, buffered: 70))
        player.say(.paused(true))       // both players do that at the end
        player.say(.ended)
        #expect(model.phase == .opening)
        #expect(!model.paused)
        #expect(player.opened.last?.place == 70)
        #expect(player.opened.last?.choices.playing == true)
        // Once more at the same place, and it is up to the viewer.
        player.say(.ready)
        player.say(.time(71, duration: 100, buffered: 71))
        player.say(.ended)
        #expect(model.phase == .failed(PlaybackFailure.cutOff))
        #expect(player.opened.count == 2)
        #expect(saved.allSatisfy { $0 < 100 })
        model.retry()
        #expect(player.opened.last?.place == 71)
    }

    @Test func pausingWhileOpeningCounts() {
        let player = QuietStandIn()
        let model = PlayerModel(item: item, mpv: { player })
        model.start()
        defer { model.close() }
        model.togglePlay()
        #expect(model.paused)
        #expect(!model.choices.playing)
        model.togglePlay()
        #expect(!model.paused)
        #expect(model.choices.playing)
    }

    @Test func nothingStartsOutOfSight() {
        let (model, mpv, reader) = reading(pick: .apple)
        defer { model.close() }
        model.left()
        reader.say(.mpv)
        #expect(mpv.opened.last?.choices.playing == false)
        mpv.say(.ready)
        model.returned()
        #expect(model.choices.playing)
        #expect(!model.paused)
    }

    @Test func playsOnReturnWhenTheAppLeftFirst() {
        let player = StandIn()
        let model = PlayerModel(item: item, mpv: { player })
        defer { model.close() }
        model.start(outOfSight: true)
        player.say(.ready)
        #expect(model.paused)
        model.returned()
        #expect(model.choices.playing)
        #expect(!model.paused)
    }

    @Test func whatWasPausedStaysPausedOnReturn() {
        let (model, mpv, reader) = reading(pick: .apple)
        defer { model.close() }
        model.pause()
        model.left()
        reader.say(.mpv)
        model.returned()
        #expect(mpv.opened.last?.choices.playing == false)
        #expect(model.paused)
    }

    @Test func asksBeforeAnUnknownServer() {
        let (model, player) = playing()
        defer { model.close() }
        player.say(.failed("Who?", unknownServer: true))
        #expect(model.serverIsUnknown)
        model.playFromUnknownServer()
        #expect(!model.serverIsUnknown)
        #expect(player.opened.last?.choices.trustsServer == true)
    }

    @Test func readsFromAnUnknownServerOnlyOnceTheViewerAgrees() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        #expect(!reader.trusts)
        reader.say(.unknown)
        mpv.say(.failed("Who?", unknownServer: true))
        #expect(model.serverIsUnknown)
        model.playFromUnknownServer()
        #expect(reader.reads == 2)
        #expect(reader.trusts)
    }

    /// Apple's player would have to ask that server itself, and it never trusts it.
    @Test func aPlaylistFromAnUnknownServerIsForMPV() {
        let (model, mpv, reader) = reading("https://example.com/list.m3u8")
        defer { model.close() }
        #expect(reader.reads == 1)
        reader.say(.unknown)
        mpv.say(.failed("Who?", unknownServer: true))
        model.playFromUnknownServer()
        #expect(reader.reads == 1)
        #expect(mpv.opened.last?.choices.trustsServer == true)
    }

    @Test func addedSubtitlesComeLastAndAreShown() throws {
        let (model, player) = playing()
        defer { model.close() }
        let file = FileManager.default.temporaryDirectory.appending(path: "Mine \(UUID().uuidString).srt")
        try Data("1\n00:00:01,000 --> 00:00:02,000\nHello\n".utf8).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        player.say(.tracks(audio: [], subtitles: [PlayerTrack(id: 1, name: "English", selected: true), PlayerTrack(id: 2, name: "A file", selected: false)]))
        try model.addSubtitles(from: file)
        #expect(player.addedSubtitles == [file.deletingPathExtension().lastPathComponent])
        #expect(player.chosenSubtitles == [3])
        player.say(.failed("Oops", unknownServer: false))
        model.retry()
        #expect(player.opened.last?.choices.subtitles == 3)
        #expect(player.opened.last?.choices.addedSubtitles.count == 1)
    }

    /// On the Mac a file can be dropped onto the window at any moment.
    @Test func subtitlesAddedWhileTheFilmOpensAreShownOnceItsOwnAreKnown() throws {
        let file = URL(string: "https://example.com/mine.srt")!, player = StandIn()
        let model = PlayerModel(item: item, mpv: { player })
        model.start()
        defer { model.close() }
        func tell(own: Int) {
            let mine = PlayerTrack(id: own + 1, name: "Mine", selected: false, label: TrackLabel(language: "", title: "mine", isAdded: true))
            player.say(.tracks(audio: [], subtitles: (0..<own).map { PlayerTrack(id: $0 + 1, name: "Own", selected: $0 == 0) } + [mine]))
        }
        #expect(model.addSubtitles(at: file.absoluteString))
        #expect(player.addedSubtitles == ["mine"] && player.chosenSubtitles.isEmpty)
        tell(own: 3)
        player.say(.ready)
        #expect(player.chosenSubtitles == [4] && model.choices.subtitles == 4)
        // Only once.
        model.selectSubtitles(1)
        tell(own: 3)
        #expect(player.chosenSubtitles == [4, 1])

        // Without any of its own, and with subtitles turned off before they are known.
        for isOff in [false, true] {
            let player = StandIn(), model = PlayerModel(item: item, mpv: { player })
            model.start()
            defer { model.close() }
            #expect(model.addSubtitles(at: file.absoluteString))
            if isOff { model.selectSubtitles(0) }
            player.say(.tracks(audio: [], subtitles: [PlayerTrack(id: 1, name: "Mine", selected: false, label: TrackLabel(language: "", title: "mine", isAdded: true))]))
            #expect(player.chosenSubtitles == [isOff ? 0 : 1])
        }
    }

    @Test func theOtherPlayerGetsTheSamePlaceAndChoices() {
        let first = StandIn(), second = StandIn()
        var players = [second, first]
        let model = PlayerModel(item: item, mpv: { players.removeLast() })
        model.start()
        defer { model.close() }
        first.say(.ready)
        first.say(.time(75, duration: 100, buffered: 80))
        model.setSpeed(1.5)
        model.selectAudio(2)
        model.selectSubtitles(0)
        model.pause()
        first.say(.handsOver)
        #expect(first.closed)
        #expect(model.picture === second.view)
        #expect(second.opened.last?.place == 75)
        #expect(second.opened.last?.choices == PlayerChoices(playing: false, speed: 1.5, audio: 2, subtitles: 0, secondSubtitles: 0))
        first.say(.time(10, duration: 20, buffered: 20))      // too late to count
        #expect(model.time == 75)
    }

    @Test func savesWhenPausedAndClosed() {
        let (model, player) = playing()
        var saved: [TimeInterval] = []
        model.onProgress = { place, _ in saved.append(place) }
        player.say(.paused(true))
        model.close()
        #expect(saved == [60, 60])
        #expect(player.closed)
    }

    @Test func reportsWhatHappens() {
        let player = StandIn()
        let model = PlayerModel(item: item, mpv: { player })
        var reports: [PlayerReport] = []
        model.onReport = { reports.append($0) }
        model.start()
        player.say(.time(0, duration: 100, buffered: 0))       // not from where the film starts
        player.say(.ready)
        player.say(.time(60, duration: 100, buffered: 80))
        model.seek(to: 96)
        player.say(.time(61, duration: 100, buffered: 80))     // from before the skip
        player.say(.time(99, duration: 100, buffered: 100))
        player.say(.paused(true))
        player.say(.ended)
        model.close()
        #expect(reports == [.paused(false), .moved(to: 60, of: 100), .moved(to: 96, of: 100), .moved(to: 96, of: 100), .moved(to: 96, of: 100),
                            .paused(true), .ended])
    }

    /// A film in Apple's player, at 80 of 1000 seconds.
    private func inApplesPlayer(wishes: TrackWishes = TrackWishes()) -> (model: PlayerModel, apple: StandIn, made: () -> [StandIn]) {
        final class Made { var all: [StandIn] = [] }
        let made = Made(), reader = StandInReader(), apple = StandIn()
        let model = PlayerModel(item: item, mpv: { made.all.append(StandIn()); return made.all.last! }, reader: { reader }, wishes: wishes)
        model.start()
        reader.say(.apple(apple))
        apple.say(.ready)
        apple.say(.picture)
        apple.say(.time(80, duration: 1000, buffered: 90))
        return (model, apple, { made.all })
    }

    /// Someone drags to a place where the server hangs, and takes another source or closes the film.
    @Test func aJumpIsKnownBeforeItLands() {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        var places: [TimeInterval] = []
        model.onReport = { if case .moved(let place, _) = $0 { places.append(place) } }
        model.drag(to: 900)
        #expect(places == [900] && apple.seeks == [900])
        // Also while the film opens again.
        model.retry()
        #expect(model.phase == .opening)
        model.skip(-100)
        #expect(places == [900, 800])
    }

    /// Who hears of a jump can skip what is there at once, and that counts.
    @Test func aJumpIntoAPartThatIsSkippedEndsBehindIt() {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        model.onReport = { [weak model] in if case .moved(let place, _) = $0, place == 500 { model?.seek(to: 560) } }
        model.seek(to: 500)
        #expect(model.time == 560 && apple.seeks == [500, 560])
    }

    /// The film may land up to five seconds before the place, and while it is paused nothing else says so.
    @Test func aPausedFilmSaysWhereItLanded() {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        model.pause()
        model.skip(100)
        apple.say(.picture)
        apple.say(.time(176, duration: 1000, buffered: 200))
        #expect(model.time == 176)
        // While it plays, quick skips go on from where the last one was sent.
        model.play()
        model.skip(-10)
        apple.say(.picture)
        apple.say(.time(161, duration: 1000, buffered: 200))
        #expect(model.time == 166)
    }

    /// To open it again would close the small window or leave the television.
    @Test func aConnectionThatIsBackLeavesTheFilmWhereItPlays() async throws {
        var windows: [PlayerEvent] = [.television(true)]
        if !SmallWindow.isOurs { windows.append(.smallWindow(.open)) }
        for event in windows {
            let (model, apple, _) = inApplesPlayer()
            defer { model.close() }
            apple.say(event)
            model.isOffline = true
            apple.say(.waiting(true))
            try await Task.sleep(for: .milliseconds(400))
            #expect(model.buffering)
            model.isOffline = false
            try await Task.sleep(for: .milliseconds(1300))
            #expect(apple.opened.count == 1)
        }
    }

    @Test func aConnectionThatIsBackDoesNotDisturbAPlayerThatAsksAgain() async throws {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        apple.asksAgain = true
        model.isOffline = true
        apple.say(.waiting(true))
        try await Task.sleep(for: .milliseconds(400))
        model.isOffline = false
        try await Task.sleep(for: .milliseconds(1300))
        #expect(apple.opened.count == 1)
    }

    /// The link broke while the app was away. In mpv there would be no grain, and no television, until the end of the film.
    @Test func aLinkThatIsLostOutOfSightWaitsForTheViewer() async throws {
        let (model, apple, made) = inApplesPlayer()
        defer { model.close() }
        let mpvs = made().count
        model.left()
        apple.say(.lostTouch)
        try await Task.sleep(for: .milliseconds(50))
        #expect(model.usesApple && apple.opened.count == 1 && model.phase == .opening)
        model.returned()
        try await wait { apple.opened.count == 2 }
        #expect(apple.opened.last?.place == 80 && apple.opened.last?.choices.playing == true && made().count == mpvs)
        // Closed meanwhile, it stays closed.
        apple.say(.ready)
        model.left()
        apple.say(.lostTouch)
        model.close()
        model.returned()
        try await Task.sleep(for: .milliseconds(50))
        #expect(apple.opened.count == 2 && apple.closed)
    }

    /// Somebody still watches there.
    @Test func aLinkThatIsLostOnATelevisionIsAskedAgainAtOnce() async throws {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        model.setAirPlay("TV")
        let before = apple.opened.count
        apple.say(.ready)
        apple.say(.picture)
        apple.say(.television(true))
        model.left()
        // The player lets go of the television before it says why.
        apple.say(.television(false))
        apple.say(.lostTouch)
        try await wait { apple.opened.count == before + 1 }
        #expect(apple.opened.count == before + 1 && model.usesApple && apple.opened.last?.choices.playing == true)
    }

    /// The line was down for longer than two tries.
    @Test func triesOutOfSightDoNotCostTheFilmItsPlayer() async throws {
        let (model, apple, made) = inApplesPlayer()
        defer { model.close() }
        model.setAirPlay("TV")
        apple.say(.ready)
        apple.say(.picture)
        let before = apple.opened.count, mpvs = made().count
        model.left()
        for time in 1...2 {
            apple.say(.lostTouch)
            try await wait { apple.opened.count == before + time }
        }
        apple.say(.lostTouch)
        try await Task.sleep(for: .milliseconds(50))
        #expect(model.usesApple && apple.opened.count == before + 2)
        model.returned()
        try await wait { apple.opened.count == before + 3 }
        #expect(model.usesApple && apple.opened.count == before + 3 && apple.opened.last?.choices.playing == true && made().count == mpvs)
    }

    /// The app may be ended before anybody returns, and the account hears of the place when a film pauses.
    @Test func aFilmThatWaitsForTheViewerTellsWhereItStopped() async throws {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        var told: [PlayerReport] = [], kept: [TimeInterval] = []
        model.onReport = { told.append($0) }
        model.onProgress = { place, _ in kept.append(place) }
        model.left()
        apple.say(.lostTouch)
        #expect(told == [.paused(true)] && kept == [80] && model.paused)
        model.returned()
        try await wait { apple.opened.count == 2 }
        #expect(told.last == .paused(false) && !model.paused && apple.opened.last?.choices.playing == true)
    }

    /// It opened when the app was left, and its link failed while nobody looked.
    @Test func aFilmThatFailedOutOfSightPlaysOnReturn() async throws {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        let new = PlayerItem(url: URL(string: "https://example.com/new.mkv")!, title: "A")
        model.onRenew = { new }
        apple.say(.ended)       // far too early, so it opens again
        #expect(apple.opened.count == 2)
        model.left()
        #expect(!model.choices.playing)
        apple.say(.failed("x"))
        model.returned()
        try await wait { apple.opened.count == 3 }
        #expect(apple.opened.count == 3 && apple.opened.last?.choices.playing == true)
    }

    /// It was opening when the app was left, and iOS started its media afresh meanwhile.
    @Test func aFilmThatWaitsForTheViewerStillPlaysAfterTheSystemRestartsItsMedia() {
        var made: [StandIn] = []
        let model = PlayerModel(item: item, mpv: { made.append(StandIn()); return made.last! })
        model.start()
        defer { model.close() }
        model.left()
        #expect(!model.choices.playing)
        model.mediaRestarted()
        #expect(!model.choices.playing)
        model.returned()
        #expect(model.choices.playing)
    }

    /// The second time would throw away the link that the first one brings.
    @Test func tryingAgainTwiceStillGetsTheNewLink() async throws {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        let new = PlayerItem(url: URL(string: "https://example.com/new.mkv")!, title: "A")
        var asked = 0
        model.onRenew = {
            asked += 1
            try? await Task.sleep(for: .milliseconds(50))
            return new
        }
        model.retry()
        model.retry()
        try await wait { apple.opened.count == 2 }
        #expect(asked == 1 && apple.link == new.url)
        model.close()
        try await Task.sleep(for: .milliseconds(100))
        #expect(apple.opened.count == 2)
    }

    private func subtitles(_ languages: [String], selected: Int, second: Int = 0) -> [PlayerTrack] {
        languages.enumerated().map { PlayerTrack(id: $0 + 1, name: $1, selected: $0 + 1 == selected, label: TrackLabel(language: $1), isSecond: $0 + 1 == second) }
    }

    /// The converter took over in the middle, and lists an MP4's subtitles in another way.
    @Test func pickedSubtitlesKeepTheirNewNumberWhenTheFilmOpensAgain() {
        let (model, apple, _) = inApplesPlayer()
        defer { model.close() }
        apple.say(.tracks(audio: [], subtitles: subtitles(["en", "en", "fr", "de"], selected: 0)))
        model.selectSubtitles(3)
        model.selectSecondSubtitles(4)
        apple.say(.tracks(audio: [], subtitles: subtitles(["en", "fr", "de"], selected: 2, second: 3)))
        model.retry()
        #expect(apple.opened.last?.choices.subtitles == 2 && apple.opened.last?.choices.secondSubtitles == 3)
    }

    /// The sound is off, so the film shows subtitles that weren't chosen. They come back after it had to be opened again.
    @Test func lentSubtitlesComeBackWhenTheFilmOpensAgain() {
        let (model, apple, _) = inApplesPlayer(wishes: TrackWishes(title: "tt1", store: UserDefaults(suiteName: "Lent-\(UUID().uuidString)")!))
        defer { model.close() }
        let language = model.wishes.now.subtitles
        apple.say(.tracks(audio: [], subtitles: subtitles([language], selected: 0)))
        #expect(model.lendSubtitles() && apple.chosenSubtitles == [1])
        model.retry()
        apple.say(.ready)
        apple.say(.tracks(audio: [], subtitles: subtitles([language], selected: 0)))
        #expect(apple.chosenSubtitles == [1, 1])
        model.takeSubtitlesBack()
        #expect(apple.chosenSubtitles == [1, 1, 0])
        // Taken back while it opened, they stay away.
        model.lendSubtitles()
        model.retry()
        model.takeSubtitlesBack()
        apple.say(.ready)
        apple.say(.tracks(audio: [], subtitles: subtitles([language], selected: 0)))
        #expect(apple.chosenSubtitles == [1, 1, 0, 1])
    }

    /// The list of all titles is read and written for it, and the next episode is prepared again.
    @Test func aSliderIsWrittenDownOnceItRests() async throws {
        let name = "Slider-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        let wishes = TrackWishes(title: "tt1", store: store)
        let (model, apple, _) = inApplesPlayer(wishes: wishes)
        defer { model.close() }
        var writes = 0
        wishes.onKeep = { writes += 1 }
        func look(_ brightness: Int) -> PictureLook { PictureLook(colours: .init(brightness: brightness)) }
        for step in 1...20 { model.setPicture(look(step)) }
        #expect(apple.pictures.count == 20 && apple.pictures.last == look(20))
        // It counts at once for whoever asks, and is only not in the list yet.
        #expect(writes == 0 && wishes.now.kept.picture == look(20) && KeptTracks.of("tt1", in: store).picture == nil)
        try await wait { writes == 1 }
        #expect(writes == 1 && KeptTracks.of("tt1", in: store).picture == look(20))
        // What is chosen meanwhile doesn't take it along or lose it.
        model.setPicture(look(30))
        wishes.keep(sound: TrackLabel(language: "fr"))
        #expect(KeptTracks.of("tt1", in: store).picture == look(30))
        // Forgotten is forgotten.
        model.setPicture(look(40))
        wishes.forget { $0 = KeptTracks() }
        try await Task.sleep(for: .milliseconds(600))
        #expect(KeptTracks.of("tt1", in: store) == KeptTracks())
        // Closing doesn't wait for it.
        model.setPicture(look(50))
        model.close()
        #expect(KeptTracks.of("tt1", in: store).picture == look(50))
    }

    /// Another source of the same film gets the files that the viewer brought along.
    @Test func filesOfTheViewerAreHandedOn() {
        let (model, _, _) = inApplesPlayer()
        defer { model.close() }
        var added: [URL] = []
        model.onAdd = { added.append($0.url) }
        #expect(model.addSubtitles(at: "https://example.com/a.srt"))
        model.offer([PlayerItem.Subtitle(url: URL(string: "https://example.com/b.srt")!, title: "", language: "en", addon: "x")])
        #expect(added.map(\.lastPathComponent) == ["a.srt"])
    }

    // MARK: Choosing the player

    private func reading(_ link: String = "https://example.com/a.mkv", pick: PlayerPick = .automatic, patience: Duration = .seconds(10))
        -> (model: PlayerModel, mpv: StandIn, reader: StandInReader) {
        let mpv = StandIn(), reader = StandInReader()
        let model = PlayerModel(item: PlayerItem(url: URL(string: link)!, title: "A", start: 60), pick: pick, mpv: { mpv }, reader: { reader },
                                patience: patience)
        model.start()
        return (model, mpv, reader)
    }

    @Test func aSilentLinkIsAskedOnceMoreAndThenSaysSo() async throws {
        let (model, mpv, reader) = reading(patience: .milliseconds(50))
        defer { model.close() }
        reader.say(.silent)
        #expect(mpv.opened.count == 2)
        #expect(model.phase == .opening)
        while model.phase == .opening { try await Task.sleep(for: .milliseconds(10)) }
        #expect(model.phase == .failed(PlaybackFailure.silent))
        #expect(mpv.opened.count == 2)
        mpv.say(.ready)         // it came after all
        #expect(model.phase == .ready)
    }

    @Test func aLinkWithoutAWordGivesWayToAnotherSource() async throws {
        let (model, mpv, reader) = reading(patience: .milliseconds(50))
        defer { model.close() }
        var failures = 0
        model.onReport = { if $0 == .failed { failures += 1 } }
        model.givesWay = { true }
        reader.hasAnswered = false
        while model.phase == .opening { try await Task.sleep(for: .milliseconds(10)) }
        #expect(model.phase == .failed(PlaybackFailure.silent) && failures == 1 && mpv.opened.count == 1)

        // One that has said something keeps its time, and so does the last one there is.
        for (hasAnswered, givesWay) in [(true, true), (false, false)] {
            let (model, _, reader) = reading(patience: .milliseconds(50))
            defer { model.close() }
            model.givesWay = { givesWay }
            reader.hasAnswered = hasAnswered
            try await Task.sleep(for: .milliseconds(150))
            #expect(model.phase == .opening)
        }
    }

    @Test func aFilmWaitsForTheConnectionAndGoesOnByItself() async throws {
        let (model, player) = playing()
        defer { model.close() }
        model.isOffline = true
        #expect(model.waitsForInternet)
        player.say(.waiting(true))
        player.say(.failed(PlaybackFailure.notOpened))
        #expect(model.phase == .failed(PlaybackFailure.offline) && player.opened.count == 1)
        model.isOffline = false
        for _ in 0..<300 where player.opened.count == 1 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(player.opened.count == 2 && player.opened[1].place == 60 && model.phase == .opening && player.opened[1].choices.playing)

        // One that was paused stays so, and one on this device doesn't mind.
        player.say(.ready)
        model.pause()
        model.isOffline = true
        player.say(.failed(PlaybackFailure.notOpened))
        model.isOffline = false
        for _ in 0..<300 where player.opened.count == 2 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(player.opened.count == 3 && !player.opened[2].choices.playing)
        let own = PlayerModel(item: PlayerItem(url: URL(filePath: "/a.mkv"), title: "A"), mpv: { StandIn() })
        own.isOffline = true
        #expect(!own.waitsForInternet)
    }

    // MARK: Without internet

    /// Counts how often it was asked, and answers what it is told to.
    private final class Internet {
        var isThere = false, asked = 0
        func answers() -> Bool { asked += 1; return isThere }
    }

    private func until(_ isSo: () -> Bool) async throws {
        for _ in 1...300 where !isSo() { try await Task.sleep(for: .milliseconds(10)) }
    }

    @Test func withoutInternetAFilmWaitsAndOpensByItself() async throws {
        let (model, mpv, reader) = reading(patience: .milliseconds(80)), internet = Internet()
        defer { model.close() }
        var reports: [PlayerReport] = []
        model.reaches = { internet.answers() }
        model.onReport = { reports.append($0) }
        reader.onSilence?()
        try await until { model.waitsForInternet }
        #expect(model.phase == .failed(PlaybackFailure.noInternet))
        #expect(reports.last == .failed)
        let opened = mpv.opened.count
        mpv.say(.failed(PlaybackFailure.notOpened))         // which is no news
        #expect(model.phase == .failed(PlaybackFailure.noInternet) && model.waitsForInternet)
        try await until { internet.asked > 3 }
        #expect(mpv.opened.count == opened)
        internet.isThere = true
        try await until { model.phase == .opening }
        #expect(!model.waitsForInternet && model.phase == .opening)
        #expect(mpv.opened.count == opened + 1 && mpv.opened.last?.place == 60)
        #expect(reader.reads == 2)
    }

    @Test func aSourceIsOnlyToBlameWhenTheInternetIsThere() async throws {
        let (model, _, reader) = reading(patience: .milliseconds(50)), internet = Internet()
        defer { model.close() }
        internet.isThere = true
        model.reaches = { internet.answers() }
        reader.onSilence?()
        reader.say(.silent)
        try await until { model.phase != .opening }
        #expect(model.phase == .failed(PlaybackFailure.silent))
        #expect(!model.waitsForInternet && internet.asked >= 1)
    }

    @Test func aFilmThatPlayedWaitsForTheInternetWhereItWas() async throws {
        let player = StandIn(), internet = Internet()
        let model = PlayerModel(item: item, mpv: { player }, patience: .milliseconds(80))
        model.reaches = { internet.answers() }
        model.start()
        defer { model.close() }
        player.say(.ready)
        player.say(.picture)
        player.say(.time(50, duration: 100, buffered: 55))
        player.say(.failed("Gone"))
        try await until { model.waitsForInternet }
        #expect(model.phase == .failed(PlaybackFailure.noInternet))
        internet.isThere = true
        try await until { player.opened.count == 2 }
        #expect(player.opened.last?.place == 50)
    }

    @Test func nothingOpensOutOfSightOnceTheInternetIsBack() async throws {
        let player = StandIn(), internet = Internet()
        let model = PlayerModel(item: item, mpv: { player }, patience: .milliseconds(80))
        model.reaches = { internet.answers() }
        model.start()
        defer { model.close() }
        player.say(.failed("Gone"))
        try await until { model.waitsForInternet }
        let opened = player.opened.count
        model.left()
        internet.isThere = true
        try await Task.sleep(for: .milliseconds(200))
        #expect(player.opened.count == opened)
        model.returned()
        try await until { player.opened.count > opened }
        #expect(player.opened.count == opened + 1)
    }

    @Test func onlyFilmsFromTheInternetNeedIt() {
        func needs(_ link: String) -> Bool { Reach.isNeeded(for: URL(string: link)!) }
        #expect(needs("https://cdn.example.com/a.mkv") && needs("https://a-b.example/a"))
        #expect(!needs("http://127.0.0.1:1234/a") && !needs("http://192.168.1.20/a.mkv") && !needs("http://nas.local/a") && !needs("http://nas:8096/a"))
        #expect(!needs("http://[fd00::1]/a.mkv") && !needs("file:///a.mkv"))
    }

    @Test func mpvGetsANewConnectionWhenOnlyItsOwnHangs() async throws {
        let (model, mpv, reader) = reading(patience: .milliseconds(50))
        defer { model.close() }
        reader.say(.mpv)
        #expect(mpv.opened.count == 1)
        while mpv.opened.count == 1 { try await Task.sleep(for: .milliseconds(10)) }
        // The link is known to answer, so only mpv says when it is over.
        try await Task.sleep(for: .milliseconds(300))
        #expect(model.phase == .opening)
        #expect(mpv.opened.count == 2)
    }

    @Test func mpvIsLeftAloneOnceItKnowsTheFilm() async throws {
        let (model, mpv, reader) = reading(patience: .milliseconds(50))
        defer { model.close() }
        reader.firstHangs = true
        mpv.knowsTracks = true
        reader.say(.mpv)
        try await Task.sleep(for: .milliseconds(300))
        #expect(mpv.opened.count == 1)
    }

    @Test func mpvAsksAgainAtOnceWhenOnlyTheSecondConnectionAnswers() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        reader.firstHangs = true
        reader.say(.mpv)
        #expect(mpv.opened.count == 2)
        #expect(model.phase == .opening)
    }

    @Test func aLinkThatFailsOnceIsOpenedAgain() {
        let (model, mpv, _) = reading("mms://example.com/list")
        defer { model.close() }
        mpv.say(.failed(PlaybackFailure.notOpened))
        #expect(mpv.opened.count == 2)
        #expect(model.phase == .opening)
        mpv.say(.failed(PlaybackFailure.notOpened))
        #expect(model.phase == .failed(PlaybackFailure.notOpened))
    }

    @Test func applesPlayerGetsTheFilmWhenChosen() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        #expect(mpv.waits)
        #expect(mpv.opened.map(\.place) == [60])
        mpv.say(.time(0, duration: 100, buffered: 0))       // mpv doesn't know yet where it starts
        let apple = StandIn()
        reader.say(.apple(apple))
        #expect(mpv.closed)
        #expect(mpv.waits)
        #expect(apple.opened.map(\.place) == [60])
        #expect(model.picture === apple.view)
        // Trying again stays with it.
        apple.say(.failed("Gone"))
        model.retry()
        #expect(reader.reads == 1)
        #expect(apple.opened.count == 2)
    }

    @Test func mpvGetsWhatItIsChosenFor() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        #expect(mpv.waits)
        reader.say(.mpv)
        #expect(!mpv.closed)
        #expect(!mpv.waits)
        #expect(mpv.opened.map(\.place) == [60])
        model.retry()
        #expect(reader.reads == 1)
        #expect(!mpv.waits)
    }

    @Test func mpvOpensAgainWhenItWasRefusedWhileReading() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        mpv.say(.failed("Busy"))
        #expect(model.phase == .opening)
        reader.say(.mpv)
        #expect(!mpv.waits)
        #expect(mpv.opened.count == 2)
        mpv.say(.failed("Gone"))
        #expect(model.phase == .failed("Gone"))
    }

    @Test func mpvStaysOutOfTheWayOfApplesPlayer() {
        let (model, mpv, reader) = reading(pick: .apple)
        defer { model.close() }
        #expect(mpv.opened.isEmpty)
        reader.say(.mpv)
        #expect(mpv.opened.count == 1)
    }

    @Test func mpvOpensWhatCouldNotBeRead() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        reader.say(.unknown)
        #expect(!mpv.waits)
        #expect(mpv.opened.count == 1)
        mpv.say(.failed("Gone"))
        model.retry()
        #expect(reader.reads == 2)
    }

    // MARK: AirPlay

    @Test func applesPlayerTakesOverForATelevision() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        reader.say(.mpv)
        mpv.say(.ready)
        mpv.say(.time(75, duration: 100, buffered: 80))
        model.setAirPlay("Living Room")
        #expect(reader.picks == [.automatic, .apple])
        let apple = StandIn()
        reader.say(.apple(apple))
        #expect(apple.opened.last?.place == 75)
        #expect(apple.opened.last?.choices.airPlays == true)
        #expect(model.notice == nil)
        apple.say(.television(true))
        #expect(model.onTelevision)
        // Back on this device the film stays where it is.
        apple.say(.television(false))
        model.setAirPlay(nil)
        #expect(!model.onTelevision)
        #expect(apple.opened.count == 1)
    }

    @Test func saysWhenOnlyTheSoundCanGo() {
        let (model, _, reader) = reading()
        defer { model.close() }
        model.setAirPlay("Living Room")
        reader.say(.mpv)
        #expect(model.notice?.contains("Living Room") == true)
    }

    @Test(arguments: [true, false])
    func opensAgainOnlyWhenTheTelevisionCannotReachIt(reaches: Bool) {
        let (model, _, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        apple.reachesTelevision = reaches
        reader.say(.apple(apple))
        apple.say(.ready)
        model.setAirPlay("Living Room")
        #expect(apple.opened.count == (reaches ? 1 : 2))
        #expect(reader.reads == 1)
    }

    @Test func aFilmThatATelevisionCannotReachStays() {
        let (model, _, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        apple.reopensForTelevision = false
        reader.say(.apple(apple))
        apple.say(.ready)
        model.setAirPlay("Living Room")
        #expect(apple.opened.count == 1)
        #expect(model.notice != nil)
    }

    /// Or a film that is made for the television in the middle would still be made for this device.
    @Test func thePlayerHearsThatATelevisionWasChosen() {
        let (model, _, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        apple.reachesTelevision = true
        reader.say(.apple(apple))
        apple.say(.ready)
        model.setAirPlay("Living Room")
        model.setAirPlay("Bedroom")
        model.setAirPlay(nil)
        #expect(apple.airPlays == [true, false])
        #expect(apple.opened.count == 1)
    }

    /// The second one may take what the first couldn't.
    @Test(arguments: [true, false])
    func goesStraightFromOneTelevisionToAnother(reaches: Bool) {
        let (model, _, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        reader.say(.apple(apple))
        apple.say(.ready)
        model.setAirPlay("Living Room")
        apple.say(.ready)
        let opened = apple.opened.count
        apple.reachesTelevision = reaches
        model.setAirPlay("Living Room")
        #expect(apple.changes == 0 && apple.opened.count == opened)
        model.setAirPlay("Bedroom")
        #expect(apple.changes == 1)
        #expect(apple.opened.count == (reaches ? opened : opened + 1))
        #expect(apple.opened.last?.choices.airPlays == true)
    }

    @Test func offersAnotherVersionWhileTheTelevisionHasTheFilm() {
        let (model, _, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        reader.say(.apple(apple))
        apple.say(.ready)
        apple.say(.television(true))
        apple.say(.televisionWays(TelevisionWays(simpler: true)))
        #expect(model.televisionWays.simpler)
        model.tryTelevision(simpler: true)
        #expect(apple.simpler == [true])
        apple.say(.television(false))
        #expect(model.televisionWays == TelevisionWays())
    }

    /// The next episode begins on the television by itself, so its button on the lock screen works too.
    @Test func theNextEpisodeCanBeginOnTheTelevision() {
        let (model, _, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        reader.say(.apple(apple))
        apple.say(.ready)
        apple.say(.television(true))
        model.left()
        #expect(SystemPlayback.canGoOn(model))
        apple.say(.television(false))
        #expect(!SystemPlayback.canGoOn(model))
    }

    @Test(arguments: [TelevisionProblem.unreachable, .refused])
    func aFilmThatATelevisionCannotPlayStaysWithApplesPlayer(problem: TelevisionProblem) {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        reader.say(.apple(apple))
        apple.say(.ready)
        model.setAirPlay("Living Room")
        let read = reader.reads, opened = mpv.opened.count
        apple.say(.leavesTelevision(problem))
        #expect(model.usesApple && reader.reads == read && mpv.opened.count == opened)
        #expect(model.notice?.contains("Living Room") == true)
    }

    /// Nobody could read it while the iPad was locked.
    @Test func saysWhyTheFilmIsBackOnceSomebodyLooks() {
        let (model, _, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        reader.say(.apple(apple))
        apple.say(.ready)
        model.setAirPlay("Living Room")
        model.left()
        apple.say(.leavesTelevision(.refused))
        #expect(model.notice == nil)
        model.returned()
        #expect(model.notice != nil)
    }

    @Test func anEndedFilmPlaysAgainOnTheTelevision() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        reader.say(.mpv)
        mpv.say(.ready)
        mpv.say(.time(99, duration: 100, buffered: 100))
        mpv.say(.ended)
        model.setAirPlay("Living Room")
        #expect(reader.reads == 1)
        model.play()
        #expect(reader.picks == [.automatic, .apple])
        let apple = StandIn()
        reader.say(.apple(apple))
        #expect(apple.opened.last?.place == 0)
        #expect(apple.opened.last?.choices.playing == true)
    }

    @Test func theSmallWindowStaysOpenWhenAirPlayIsChosen() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        reader.say(.mpv)
        mpv.say(.ready)
        mpv.say(.smallWindow(.open))
        model.left()
        model.setAirPlay("Living Room")
        #expect(!mpv.closed)
        #expect(reader.reads == 1)
        #expect(model.choices.playing)
        model.returned()
        #expect(reader.picks == [.automatic, .apple])
    }

    @Test func aFilmOnItsWayToATelevisionStartsWithThePhoneLocked() {
        let (model, _, reader) = reading()
        defer { model.close() }
        model.setAirPlay("Living Room")
        model.left()
        #expect(model.choices.playing)
        let apple = StandIn()
        reader.say(.apple(apple))
        #expect(apple.opened.last?.choices.playing == true)
    }

    @Test func aFilmThatCannotGoToTheTelevisionWaitsForTheViewer() {
        let (model, mpv, reader) = reading()
        defer { model.close() }
        model.setAirPlay("Living Room")
        model.left()
        reader.say(.mpv)
        #expect(mpv.opened.last?.choices.playing == false)
        mpv.say(.ready)
        #expect(model.paused)
        model.returned()
        #expect(!model.paused)
    }

    @Test func opensAgainWhenTheSystemRestartsItsMedia() {
        let (model, _, reader) = reading()
        defer { model.close() }
        let apple = StandIn()
        reader.say(.apple(apple))
        apple.say(.ready)
        apple.say(.time(75, duration: 100, buffered: 80))
        apple.say(.handsOver)
        model.mediaRestarted()
        #expect(reader.reads == 2)
        let next = StandIn()
        reader.say(.apple(next))
        #expect(next.opened.last?.place == 75)
    }

    @Test func aPickOfMPVStays() {
        let (model, mpv, reader) = reading(pick: .mpv)
        defer { model.close() }
        model.setAirPlay("Living Room")
        #expect(reader.reads == 0)
        #expect(mpv.opened.count == 1)
        #expect(model.notice != nil)
    }

    @Test func choicesMadeWhileReadingCount() {
        let (model, _, reader) = reading()
        defer { model.close() }
        model.setSpeed(2)
        let apple = StandIn()
        reader.say(.apple(apple))
        #expect(apple.opened.last?.choices.speed == 2)
    }

    @Test func applesPlayerIsNotAskedTwice() {
        var made: [StandIn] = []
        let reader = StandInReader(), apple = StandIn()
        let model = PlayerModel(item: item, mpv: { made.append(StandIn()); return made.last! }, reader: { reader })
        model.start()
        defer { model.close() }
        reader.say(.apple(apple))
        apple.say(.ready)
        apple.say(.time(80, duration: 100, buffered: 90))
        apple.say(.handsOver)
        #expect(apple.closed)
        #expect(made.last?.opened.map(\.place) == [80])
        model.retry()
        model.setPick(.apple)
        #expect(reader.reads == 1)
        #expect(made.last?.opened.count == 2)
    }

    /// Seen on an iPad: twice in an evening a link hung after 48 minutes, and mpv had the rest of the episode, without grain.
    @Test func aLinkThatHangsDoesNotTakeTheFilmFromApplesPlayer() async throws {
        var made: [StandIn] = []
        let reader = StandInReader(), apple = StandIn()
        let model = PlayerModel(item: item, mpv: { made.append(StandIn()); return made.last! }, reader: { reader })
        model.start()
        defer { model.close() }
        reader.say(.apple(apple))
        let mpvs = made.count
        apple.say(.ready)
        apple.say(.picture)
        apple.say(.time(80, duration: 100, buffered: 90))
        for time in 2...3 {
            apple.say(.lostTouch)
            #expect(model.phase == .opening)
            try await wait { apple.opened.count == time }
            #expect(apple.opened.count == time && apple.opened.last?.place == 80 && made.count == mpvs)
        }
        // It got through, so the next time counts afresh.
        apple.say(.ready)
        apple.say(.picture)
        for time in 4...5 {
            apple.say(.lostTouch)
            try await wait { apple.opened.count == time }
        }
        #expect(!apple.closed && model.usesApple && reader.reads == 1)
        // That was often enough.
        apple.say(.lostTouch)
        #expect(apple.closed && !model.usesApple && made.count == mpvs + 1)
        #expect(made.last?.opened.map(\.place) == [80])
    }

    @Test func aNewLinkGoesToApplesPlayerWithoutReadingItAgain() async throws {
        let (model, _, reader) = reading(), apple = StandIn()
        defer { model.close() }
        let new = PlayerItem(url: URL(string: "https://example.com/new.mkv")!, title: "A")
        model.onRenew = { new }
        reader.say(.apple(apple))
        apple.say(.ready)
        apple.say(.picture)
        apple.say(.time(80, duration: 100, buffered: 90))
        apple.say(.lostTouch)
        try await wait { apple.opened.count == 2 }
        #expect(apple.link == new.url && apple.opened.last?.place == 80 && reader.reads == 1 && !apple.closed)
    }

    /// Seen on an iPad: a server said nothing for 40 seconds, and opening the film again twice took 18 seconds more.
    @Test func aQuietServerIsLeftForANewLinkWithoutOpeningTheFilmAgain() async throws {
        let (model, _, reader) = reading(), apple = StandIn()
        defer { model.close() }
        let new = PlayerItem(url: URL(string: "https://example.com/new.mkv")!, title: "A")
        var asked = 0
        model.onRenew = { asked += 1; return asked == 1 ? nil : new }
        reader.say(.apple(apple))
        apple.say(.ready)
        apple.say(.picture)
        apple.say(.time(80, duration: 100, buffered: 90))
        // The add-on can't be reached either.
        apple.say(.wantsLink)
        try await wait { asked == 1 }
        try await Task.sleep(for: .milliseconds(50))
        #expect(apple.renewed.isEmpty)
        apple.say(.wantsLink)
        try await wait { !apple.renewed.isEmpty }
        #expect(apple.renewed == [new.url] && apple.opened.count == 1 && model.phase == .ready)
        // The link is new, so another one wouldn't help.
        apple.say(.wantsLink)
        try await Task.sleep(for: .milliseconds(50))
        #expect(asked == 2)
        // If it has to be opened again after all, then there.
        apple.say(.lostTouch)
        try await wait { apple.opened.count == 2 }
        #expect(apple.link == new.url)
    }

    /// Seen on an iPad: nothing came for 15 seconds, and then mpv got the same silent link.
    @Test func aLinkThatIsSilentFromTheStartIsLeftForANewOne() async throws {
        let (model, mpv, reader) = reading(), apple = StandIn()
        defer { model.close() }
        let new = PlayerItem(url: URL(string: "https://example.com/new.mkv")!, title: "A")
        model.onRenew = { new }
        reader.onSilence?()
        try await wait { !reader.renewed.isEmpty }
        #expect(reader.renewed == [new.url] && reader.reads == 1 && mpv.renewed.isEmpty)
        reader.say(.apple(apple))
        #expect(apple.link == new.url && model.usesApple)
    }

    @Test(.timeLimit(.minutes(1))) func aFilmStaysOpenWhileItsPlayerAsksAgainByItself() async throws {
        let (model, _, reader) = reading(), apple = StandIn()
        defer { model.close() }
        reader.say(.apple(apple))
        apple.say(.ready)
        apple.say(.picture)
        apple.say(.time(80, duration: 100, buffered: 80))
        apple.asksAgain = true
        apple.say(.waiting(true))
        try await Task.sleep(for: .seconds(Stall.patience + 3))
        #expect(apple.opened.count == 1 && model.phase == .ready)
        #expect(model.notice != nil, "The viewer hears what it waits for")
        // It has given up.
        apple.asksAgain = false
        let end = ContinuousClock.now + .seconds(10)
        while apple.opened.count < 2, ContinuousClock.now < end { try await Task.sleep(for: .milliseconds(100)) }
        #expect(apple.opened.count == 2)
    }

    @Test func closingWhileReadingStopsIt() {
        let (model, mpv, reader) = reading()
        model.close()
        #expect(reader.stopped)
        #expect(mpv.closed)
        reader.say(.mpv)
        #expect(mpv.waits)
    }

    @Test(arguments: ["mms://example.com/a", "srt://example.com/a"])
    func mpvGetsStreamsUnread(link: String) {
        let (model, mpv, reader) = reading(link)
        defer { model.close() }
        #expect(reader.reads == 0)
        #expect(mpv.opened.count == 1)
    }

    @Test(arguments: ["https://example.com/a.m3u8", "https://example.com/a.MPD", "rtsp://example.com/a", "rtmp://example.com/a"])
    func streamsAreReadFirst(link: String) {
        let (model, _, reader) = reading(link)
        defer { model.close() }
        #expect(reader.reads == 1)
    }

    @Test func aNewPickOpensTheFilmInPlace() {
        var made: [StandIn] = []
        let reader = StandInReader(), apple = StandIn()
        let model = PlayerModel(item: item, pick: .mpv, mpv: { made.append(StandIn()); return made.last! }, reader: { reader })
        model.start()
        defer { model.close() }
        #expect(reader.reads == 0)
        made[0].say(.ready)
        made[0].say(.time(75, duration: 100, buffered: 80))
        model.setPick(.apple)
        reader.say(.apple(apple))
        #expect(apple.opened.map(\.place) == [75])
        model.setPick(.automatic)
        #expect(reader.reads == 2)
        let again = StandIn()
        reader.say(.apple(again))
        model.setPick(.apple)       // which it already has
        #expect(reader.reads == 2)
        #expect(!again.closed)
        model.setPick(.mpv)
        #expect(again.closed)
        #expect(apple.closed)
        #expect(made.last?.opened.map(\.place) == [75])
    }
}
