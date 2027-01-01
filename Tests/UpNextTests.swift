import Foundation
import Testing
@testable import PPlay

@Suite struct UpNextTests {
    private let length: TimeInterval = 1500
    private let credits = SkipPart(kind: .credits, start: 1420, end: 1498, isSure: true)
    private let evening: TimeInterval = 3 * 3600

    private func moved(_ next: UpNext, _ time: TimeInterval, _ parts: [SkipPart] = [], speed: Double = 1, alone: Int = 0, untouched: TimeInterval = 0,
                       isWatching: Bool = true, _ wishes: UpNext.Wishes = .init()) -> Bool {
        next.moved(to: time, of: length, parts: parts, speed: speed, alone: alone, untouched: untouched, isWatching: isWatching, wishes: wishes)
    }

    /// Plays an episode of 45 minutes from `start` on.
    /// - Returns: where it left for the next one, if it did before the end.
    private func leaves(_ next: UpNext, from start: TimeInterval, _ parts: [SkipPart], _ wishes: UpNext.Wishes = .init(), at look: TimeInterval = 0,
                        _ see: (UpNext.Card?) -> Void = { _ in }) -> TimeInterval? {
        for time in stride(from: start, to: 2700, by: 0.5) {
            if next.moved(to: time, of: 2700, parts: parts, speed: 1, alone: 0, isWatching: true, wishes: wishes) { return time }
            if time == look { see(next.card) }
        }
        return nil
    }

    @Test func aSingleListThatMayBeWrongCutsNothingOff() {
        let early = SkipPart(kind: .credits, start: 2130, end: 2700, isSure: true)
        var agreed = early
        agreed.isAgreed = true
        /// The card at `time`, of an episode that has to play to its end.
        func card(at time: TimeInterval) -> UpNext.Card? {
            var card: UpNext.Card?
            let left = leaves(UpNext(), from: 2120, [early], at: time) { card = $0 }
            #expect(left == nil)
            return card
        }
        let first = card(at: 2135), later = card(at: 2200), last = card(at: 2690)
        #expect(first == .next(seconds: nil, isInCredits: false) && first?.isSmall == true)
        #expect(later == nil)
        #expect(last == .next(seconds: 10, isInCredits: false))
        #expect(leaves(UpNext(), from: 2120, [early], .init(credits: .atOnce)) == nil)
        #expect(leaves(UpNext(), from: 2120, [agreed]).map { $0 < 2142 } == true)
        #expect(leaves(UpNext(), from: 2570, [SkipPart(kind: .credits, start: 2580, end: 2700, isSure: true)]).map { $0 < 2592 } == true)
    }

    @Test func itCountsOnlyInFrontOfTheViewer() {
        let next = UpNext()
        for time in stride(from: 1420.0, to: 1440, by: 0.5) { #expect(!moved(next, time, [credits], isWatching: false)) }
        for time in stride(from: 1440.0, to: 1449, by: 0.5) { #expect(!moved(next, time, [credits])) }
        #expect(moved(next, 1450, [credits]))
        // Something was opened as the last second ran out.
        let other = UpNext()
        for time in stride(from: 1420.0, through: 1429.5, by: 0.5) { _ = moved(other, time, [credits]) }
        #expect(!moved(other, 1430.5, [credits], isWatching: false) && moved(other, 1431, [credits]))
    }

    @Test func whoListensGetsMoreTime() {
        let next = UpNext()
        for time in stride(from: 1420.0, to: 1449, by: 0.5) { #expect(!moved(next, time, [credits], .init(countdown: 30))) }
        #expect(next.card == .next(seconds: 2, isInCredits: true))
    }

    @Test func aShortSeriesIsNotAskedAboutAfterThree() {
        let next = UpNext()
        _ = moved(next, 1421, [credits], alone: 2, untouched: 7195)
        #expect(next.card == .next(seconds: 10, isInCredits: true))
        // The two hours pass while it counts.
        _ = moved(next, 1424, [credits], alone: 2, untouched: 7205)
        #expect(next.card == .next(seconds: 10, isInCredits: true))
        #expect(next.ended(alone: 2, untouched: 7300, isSeen: true, wishes: .init()))
        #expect(!UpNext().ended(alone: 4, untouched: 7300, isSeen: true, wishes: .init()))
        #expect(!UpNext().ended(alone: 1, untouched: 60, isSeen: true, wishes: .init(limit: 2)))
    }

    @Test func whatElseThereIsComesWithTheCredits() {
        let next = UpNext()
        next.closes(at: 1419, of: length, parts: [credits])
        #expect(next.card == nil)
        next.closes(at: 1421, of: length, parts: [credits])
        #expect(next.card == .over(standsAlone: true))
        next.closes(at: 1440, of: length, parts: [credits])
        #expect(next.card == .over(standsAlone: false))
        // A scene comes after them.
        next.closes(at: 1421, of: length, parts: [SkipPart(kind: .credits, start: 1300, end: 1430, isSure: true)])
        #expect(next.card == nil)
    }

    @Test @MainActor func theButtonOnlyFills() {
        let parts = (1...10).reversed().map { NextButton.part($0, of: 10) }
        #expect(parts == parts.sorted() && abs(parts[0] - 0.1) < 0.001 && parts[9] == 1 && NextButton.part(nil, of: 0) == 1)
    }

    @Test @MainActor func whileItLeavesNothingSaysThatAllIsOver() {
        func over(isLeaving: Bool = false, _ card: UpNext.Card? = nil, hasNext: Bool = false, isKnown: Bool = true, hasEnded: Bool = true) -> Companion.Over {
            Companion.over(hasEnded: hasEnded, isLeaving: isLeaving, card: card, hasNext: hasNext, isKnown: isKnown)
        }
        #expect(over() == .after && over(isLeaving: true) == .nothing)
        #expect(over(.next(seconds: nil, isInCredits: false), hasNext: true) == .next)
        #expect(over(isKnown: false) == .nothing && over(hasEnded: false) == .nothing)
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
        #expect(offer([SkipPart(kind: .credits, start: 1300, end: 1400, isSure: true, isAgreed: true), SkipPart(kind: .preview, start: 1400, end: 1498, isSure: true)])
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
        #expect(!moved(next, 1421, [credits], alone: 1, untouched: evening))
        #expect(next.card == .next(seconds: 10, isInCredits: true))
        #expect(!moved(next, 1422, [credits], alone: 2, untouched: evening))
        #expect(next.card == .asking(episodes: 3))
        #expect(!next.ended(alone: 2, untouched: evening, isSeen: true, wishes: .init()))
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

    @Test func aLinkThatWasOpenedLongAgoIsNotUsed() throws {
        let now = ContinuousClock.now
        let playback = try JSONDecoder().decode(Resolved.self, from: Data(#"{"source": "a", "kind": "link", "headers": [], "start": 0, "subtitles": [], "seeksSubtitles": false, "saved": "", "moreSubtitles": []}"#.utf8))
        let source = Source(id: "a", kind: .link)
        let choice = SourceChoice(source: source, facts: SourceFacts(source, on: Screen(), pick: .automatic), addon: "")
        let link = Showing.Coming(video: "a", source: (choice, playback), made: now)
        #expect(!link.isOld(at: now + .seconds(300)) && link.isOld(at: now + .seconds(660)))
        #expect(!Showing.Coming(video: "a", made: now).isOld(at: now + .seconds(6600)), "A download stays good")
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

/// What the viewer set up in one film counts for the one after it, which was opened a while before.
@Suite(.serialized) @MainActor struct OneAfterAnotherTests {
    private let item = PlayerItem(url: URL(string: "https://example.com/b.mkv")!, title: "B")

    /// Puts back what was there before.
    private func keeping(_ keys: [String], _ test: () throws -> Void) rethrows {
        let store = UserDefaults.standard, before = keys.map { store.object(forKey: $0) }
        defer { for (key, value) in zip(keys, before) { store.set(value, forKey: key) } }
        keys.forEach(store.removeObject)
        try test()
    }

    private static let subtitles = [SubtitleSettings.key, SubtitleSettings.animeKey, SubtitleSettings.animeDiffersKey]

    @Test func subtitlesMovedMeanwhileStayThere() throws {
        keeping(Self.subtitles) {
            let mpv = StandIn(), apple = StandIn(), other = StandIn(), reader = StandInReader()
            let next = PlayerModel(item: item, mpv: { mpv }, reader: { reader }), forMPV = PlayerModel(item: item, mpv: { other })
            next.prepare()
            forMPV.prepare()
            reader.say(.apple(apple))
            // The film before it still plays.
            var look = SubtitleLook()
            look.sideways.put(x: 0.2, y: 0.3, isUpright: false)
            SubtitleSettings.keep(look)
            next.start()
            forMPV.start()
            defer { next.close(); forMPV.close() }
            #expect(next.choices.subtitleLook == look && apple.opened.last?.choices.subtitleLook == look)
            #expect(forMPV.choices.subtitleLook == look && other.looks.last == look, "mpv had opened it with the old place")
        }
    }

    @Test func soundAndPictureChangedMeanwhileCount() throws {
        keeping([SoundSettings.key(for: .current), SoundSettings.voicesKey]) {
            let mpv = StandIn(), model = PlayerModel(item: item, mpv: { mpv })
            model.prepare()
            let changes = mpv.settingsChanges
            var sound = SoundLook()
            sound.night = true
            SoundSettings.keep(sound, for: .current)
            SoundSettings.keepsVoices = false
            model.start()
            defer { model.close() }
            #expect(model.choices.sound == sound && mpv.sounds.last == sound && !model.choices.keepsVoices)
            #expect(mpv.settingsChanges > changes, "Settings may say something else about the picture by now")
        }
    }

    /// SwiftUI makes players that nobody ever starts, and the next episode's shares the wishes of this one.
    @Test func everyPlayerHearsThatItIsAnime() throws {
        keeping(Self.subtitles) {
            SubtitleSettings.setAnimeDiffers(true)
            var look = SubtitleLook()
            look.sideways.put(x: 0.8, y: 0.9, isUpright: false)
            SubtitleSettings.keep(look, isAnime: true)
            let wishes = TrackWishes(title: "tt1"), player = StandIn(), nextPlayer = StandIn()
            let model = PlayerModel(item: item, mpv: { player }, wishes: wishes), next = PlayerModel(item: item, mpv: { nextPlayer }, wishes: wishes)
            model.start()
            next.prepare()
            defer { model.close(); next.close() }
            _ = PlayerModel(item: item, mpv: { StandIn() }, wishes: wishes)
            #expect(model.choices.subtitleLook != look)
            wishes.learn(isAnime: true, isDrawn: true)
            #expect(model.choices.subtitleLook == look && player.looks.last == look)
            #expect(next.choices.subtitleLook == look)
        }
    }

    @Test func speedAndFillingGoAlong() {
        let player = StandIn(), first = PlayerModel(item: item, mpv: { player }), next = PlayerModel(item: item, mpv: { StandIn() }), fingers = Fingers(model: first)
        first.start()
        next.start()
        defer { first.close(); next.close() }
        first.setSpeed(1.25)
        first.setFills(true)
        let manner = Manner(of: first, fingers)
        manner.apply(to: next)
        #expect(next.choices.speed == 1.25 && next.choices.fills)
        Manner().apply(to: next)
        #expect(next.choices.speed == 1 && !next.choices.fills)
        // Another source of the same film starts over at its end, too.
        first.setRepeats(true)
        Manner(of: first, fingers).apply(to: next)
        #expect(next.repeats)
        fingers.loop = .between(10, 20)
        #expect(Manner(of: first, fingers).loop == .between(10, 20))
        #if os(iOS)
        // Silent with the M key, it stays silent. The Mac keeps its volume by itself.
        first.setVolume(0)
        Manner(of: first, fingers).apply(to: next)
        #expect(next.choices.volume == 0)
        #endif
        // A finger that holds is faster for that long only, unless it slides up.
        player.say(.ready)
        fingers.holds()
        #expect(first.choices.speed == Fingers.fast && fingers.chosenSpeed == 1.25)
        var kept = 0
        fingers.keeps = { kept += 1 }
        fingers.holds(up: 50)
        #expect(fingers.chosenSpeed == Fingers.fast && kept == 1)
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
