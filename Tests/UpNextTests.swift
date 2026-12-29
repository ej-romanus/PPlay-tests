import Foundation
import Testing
@testable import PPlay

@Suite struct UpNextTests {
    private let length: TimeInterval = 1500
    private let credits = SkipPart(kind: .credits, start: 1420, end: 1498, isSure: true)

    private func moved(_ next: UpNext, _ time: TimeInterval, _ parts: [SkipPart] = [], speed: Double = 1, alone: Int = 0, isWatching: Bool = true,
                       _ wishes: UpNext.Wishes = .init()) -> Bool {
        next.moved(to: time, of: length, parts: parts, speed: speed, alone: alone, isWatching: isWatching, wishes: wishes)
    }

    @Test func itsMoment() {
        func offer(_ parts: [SkipPart], _ choice: SkipChoice = .button, length: TimeInterval = 1500) -> UpNext.Closing { UpNext.closing(length, parts, choice) }
        #expect(offer([]) == .init(offer: 1470))
        #expect(offer([], length: 40) == .init(offer: 30))
        #expect(offer([credits]) == .init(offer: 1420, isCredits: true))
        #expect(offer([credits], .never) == .init(offer: 1492))
        var guess = credits
        guess.isSure = false
        #expect(offer([guess]) == .init(offer: 1470))
        // A scene comes after them.
        #expect(offer([SkipPart(kind: .credits, start: 1300, end: 1400, isSure: true)]) == .init(offer: 1492))
        // A preview does not count as one.
        #expect(offer([SkipPart(kind: .credits, start: 1300, end: 1400, isSure: true), SkipPart(kind: .preview, start: 1400, end: 1498, isSure: true)])
                == .init(offer: 1300, isCredits: true))
        #expect(offer([SkipPart(kind: .credits, start: 100, end: 1500, isSure: true)]) == .init(offer: 1470))
    }

    @Test func countsDownInTheCredits() {
        let next = UpNext()
        #expect(!moved(next, 1419, [credits]) && next.card == nil)
        #expect(!moved(next, 1420, [credits]))
        var starts = false, time = 1420.0
        while !starts, time < 1440 {
            time += 0.5
            starts = moved(next, time, [credits])
            if time == 1422 { #expect(next.card == .next(seconds: 8, isInCredits: true)) }
        }
        #expect(starts)
        #expect(time < 1431)
    }

    @Test func aPauseStopsTheCount() {
        let next = UpNext()
        _ = moved(next, 1420, [credits])
        _ = moved(next, 1422, [credits])
        for _ in 0..<50 { #expect(!moved(next, 1422, [credits], isWatching: false)) }
        #expect(next.card == .next(seconds: 8, isInCredits: true))
        // Going back to before the credits starts over.
        _ = moved(next, 1300, [credits])
        #expect(next.card == nil)
        _ = moved(next, 1421, [credits])
        #expect(next.card == .next(seconds: 10, isInCredits: true))
    }

    @Test func withoutCreditsItPlaysToTheEnd() {
        let next = UpNext()
        for time in stride(from: 1470.0, to: 1500, by: 0.5) { #expect(!moved(next, time)) }
        #expect(next.card == .next(seconds: 1, isInCredits: false))
        _ = moved(next, 1480, speed: 2)
        #expect(next.card == .next(seconds: 10, isInCredits: false))
        #expect(next.ended(alone: 0, isSeen: true, wishes: .init()))
    }

    @Test func atOnce() {
        let next = UpNext(), wishes = UpNext.Wishes(credits: .atOnce)
        #expect(!moved(next, 1420.2, [credits], isWatching: false, wishes))
        #expect(moved(next, 1420.4, [credits], wishes))
        #expect(!moved(next, 1450, [credits], wishes))      // they went there to see something
    }

    @Test func watchingTheCredits() {
        let next = UpNext()
        _ = moved(next, 1421, [credits])
        next.dismiss()
        for time in stride(from: 1421.5, to: 1498, by: 0.5) { #expect(!moved(next, time, [credits])) }
        #expect(next.card == nil)
        #expect(next.ended(alone: 0, isSeen: true, wishes: .init()))
    }

    @Test func asksAfterThreeWithoutATouch() {
        let next = UpNext()
        #expect(!moved(next, 1421, [credits], alone: 1))
        #expect(next.card == .next(seconds: 10, isInCredits: true))
        #expect(!moved(next, 1422, [credits], alone: 2))
        #expect(next.card == .asking(episodes: 3))
        #expect(!next.ended(alone: 2, isSeen: true, wishes: .init()))
        // Somebody is there after all.
        _ = moved(next, 1423, [credits], alone: 0)
        #expect(next.card == .next(seconds: 10, isInCredits: true))
        #expect(!moved(UpNext(), 1421, [credits], alone: 99, .init(limit: 0)))
        #expect(UpNext().ended(alone: 99, isSeen: true, wishes: .init(limit: 0)))
    }

    @Test func onlyByHand() {
        let next = UpNext(), wishes = UpNext.Wishes(playsNext: false)
        for time in stride(from: 1420.0, to: 1500, by: 0.5) { #expect(!moved(next, time, [credits], alone: 5, wishes)) }
        #expect(next.card == .next(seconds: nil, isInCredits: true))
        #expect(!next.ended(alone: 5, isSeen: true, wishes: wishes))
        #expect(next.card == .next(seconds: nil, isInCredits: false))
    }

    @Test func neverOutOfSight() {
        let next = UpNext()
        #expect(!next.ended(alone: 0, isSeen: false, wishes: .init()))
        #expect(next.card == .next(seconds: nil, isInCredits: false))
    }

    @Test func anUnknownLengthOnlyEnds() {
        let next = UpNext()
        #expect(!next.moved(to: 5000, of: 0, parts: [], speed: 1, alone: 0, isWatching: true, wishes: .init()))
        #expect(next.card == nil)
    }

    @Test @MainActor func words() {
        #expect(UpNextCard.words(8) == "Next in 8 seconds" && UpNextCard.words(1) == "Next in 1 second" && UpNextCard.words(nil) == "Next episode")
        #expect(UpNextCard.words(nil, "Next film") == "Next film" && UpNextCard.words(8, "Next film") == "Next in 8 seconds")
        #expect(UpNextCard.asking(3) == "Three episodes have played without a touch.")
    }
}

@Suite @MainActor struct PreparedModelTests {
    private let item = PlayerItem(url: URL(string: "https://example.com/b.mkv")!, title: "B")

    @Test func opensOnceAndWaits() {
        let player = StandIn(), reader = StandInReader()
        let model = PlayerModel(item: item, mpv: { player }, reader: { reader })
        model.prepare()
        #expect(player.opened.count == 1 && player.waits)
        reader.say(.mpv)
        #expect(player.waits)
        model.start()
        defer { model.close() }
        #expect(!player.waits)
        #expect(player.opened.count == 1 && reader.reads == 1)
    }

    @Test func applesPlayerTakesOverWhenItStarts() {
        let mpv = StandIn(), apple = StandIn(), reader = StandInReader()
        let model = PlayerModel(item: item, mpv: { mpv }, reader: { reader })
        model.prepare()
        reader.say(.apple(apple))
        #expect(apple.opened.isEmpty && !mpv.closed)
        model.start()
        defer { model.close() }
        #expect(apple.opened.count == 1 && mpv.closed)
    }

    @Test func startsBeforeItsPlayerIsKnown() {
        let mpv = StandIn(), apple = StandIn(), reader = StandInReader()
        let model = PlayerModel(item: item, mpv: { mpv }, reader: { reader })
        model.prepare()
        model.start()
        defer { model.close() }
        #expect(mpv.waits)
        reader.say(.apple(apple))
        #expect(apple.opened.count == 1)
    }

    @Test func oneThatIsNeverStartedLetsGo() {
        let mpv = StandIn(), apple = StandIn(), reader = StandInReader()
        let model = PlayerModel(item: item, mpv: { mpv }, reader: { reader })
        model.prepare()
        reader.say(.apple(apple))
        model.close()
        #expect(mpv.closed && apple.closed)
    }
}

@Suite @MainActor struct AfterFilmTests {
    private func poster(_ id: String) -> Poster { Poster(id: id, type: "movie", name: id, poster: nil, shape: .poster, release: nil) }

    @Test func itAsksShortlyBeforeTheEnd() {
        #expect(!AfterFilm.isSoon(6000, of: 7200) && AfterFilm.isSoon(6700, of: 7200))
        #expect(!AfterFilm.isSoon(600, of: 1200) && AfterFilm.isSoon(1000, of: 1200))
        #expect(!AfterFilm.isSoon(10, of: 0))
    }

    @Test func aTitleIsAskedForOnceAndNeverSuggestsItself() async {
        let after = AfterFilm()
        var asked = 0
        for _ in 1...2 { await after.look(for: "a") { asked += 1; return [poster("a"), poster("b")] } }
        #expect(asked == 1 && after.titles.map(\.id) == ["b"])
        await after.look(for: "b") { [poster("c")] }
        #expect(after.titles.map(\.id) == ["c"])
    }
}
