import SwiftUI
import Testing
@testable import PPlay

@Suite struct SwipeTests {
    @Test func waitsUntilItIsClear() {
        #expect(Swipe.begins(x: 5, y: 5, onLeft: true, changesLevels: true) == nil)
        #expect(Swipe.begins(x: 20, y: 6, onLeft: true, changesLevels: true) == .across)
        #expect(Swipe.begins(x: 5, y: -20, onLeft: true, changesLevels: true) == .brightness)
        #expect(Swipe.begins(x: 5, y: -20, onLeft: false, changesLevels: true) == .volume)
        #expect(Swipe.begins(x: 5, y: -20, onLeft: false, changesLevels: false) == nil)
        // Nearly slanted could be either.
        #expect(Swipe.begins(x: 18, y: 20, onLeft: false, changesLevels: true) == nil)
    }

    @Test func leavesTheEdgesToTheSystem() {
        let area = CGRect(x: 0, y: 0, width: 800, height: 400)
        #expect(Swipe.isFree(CGPoint(x: 400, y: 200), in: area))
        #expect(!Swipe.isFree(CGPoint(x: 8, y: 200), in: area))
        #expect(!Swipe.isFree(CGPoint(x: 400, y: 395), in: area))
    }

    @Test func staysInTheFilm() {
        #expect(Swipe.place(from: 100, x: 400, width: 800, duration: 3600) == 160)
        #expect(Swipe.place(from: 10, x: -400, width: 800, duration: 3600) == 0)
        #expect(Swipe.place(from: 3590, x: 400, width: 800, duration: 3600) == 3600)
        #expect(Swipe.level(from: 0.5, y: -55) == 0.75)
        #expect(Swipe.level(from: 0.5, y: 500) == 0)
    }

    @Test func skipsOnlyAtTheSides() {
        #expect([0.1, 0.5, 0.9].map(Swipe.side) == [-1, nil, 1])
    }

    /// As in most players on the Mac: up is louder, and across moves the film.
    @Test func aWheelIsKeys() {
        var wheel = ScrollKeys()
        #expect(wheel.keys(x: 0, y: 1, isFine: false) == [.louder])
        #expect(wheel.keys(x: 0, y: -0.1, isFine: false) == [.quieter])
        #expect(wheel.keys(x: 2, y: 0, isFine: false) == [.forward, .forward])
        #expect(wheel.keys(x: 0, y: -30, isFine: false) == [.quieter, .quieter, .quieter])
        #expect(wheel.keys(x: 0, y: 0, isFine: false) == [])
        // One without notches says much smaller steps.
        #expect(wheel.keys(x: 0, y: 10, isFine: true) == [])
        #expect(wheel.keys(x: 1, y: 10, isFine: true) == [.louder])
        #expect(wheel.keys(x: 0, y: 10, isFine: true) == [])
        #expect(wheel.keys(x: -95, y: 0, isFine: true) == [.back])
    }

    @Test func everyKeyDoesOneThing() {
        let keys = FilmKey.allCases.flatMap(\.keys).map(\.character)
        #expect(Set(keys).count == keys.count)
        #expect(FilmKey.of("k") == .play)
        #expect(FilmKey.of("q") == nil)
        #expect(FilmKey.tenth("0") == 0 && FilmKey.tenth("7") == 7 && FilmKey.tenth("k") == nil)
    }
}

@MainActor private final class StandInLevels: Levels {
    var brightness: Double? = 0.5
    var volume: Double? = 0.5
    var opened = 0, closed = 0
    func open() { opened += 1 }
    func close() { closed += 1 }
}

@Suite @MainActor struct FingersTests {
    private let player = StandIn()
    private let levels = StandInLevels()
    private let model: PlayerModel
    private let fingers: Fingers
    private let step = PlaybackSettings.skipStep

    init() {
        let player = player
        model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A", start: 600), mpv: { player })
        model.start()
        player.say(.ready)
        player.say(.time(600, duration: 3600, buffered: 700))
        fingers = Fingers(model: model, levels: levels)
    }

    @Test func addsUpTheTaps() {
        defer { model.close() }
        #expect(!fingers.tapped(at: 0.9))       // for the controls
        fingers.tappedTwice(at: 0.9)
        #expect(fingers.isSkipping(at: 0.8))
        #expect(!fingers.isSkipping(at: 0.1))
        #expect(fingers.tapped(at: 0.9))
        #expect(fingers.shown == .skipped(step * 2))
        #expect(model.time == 600 + Double(step * 2))
        // The other side starts anew.
        fingers.tappedTwice(at: 0.1)
        #expect(fingers.shown == .skipped(-step))
    }

    @Test func numbersGoToATenthOfTheFilm() {
        defer { model.close() }
        fingers.jump(toTenth: 5)
        #expect(model.time == 1800)
        #expect(fingers.cameFrom == 600)
        fingers.jump(toTenth: 0)
        #expect(player.seeks == [1800, 0])
    }

    @Test func aHeldButtonNeedsNoPanel() {
        defer { model.close() }
        let sleep = SleepTimer()
        fingers.hold(.speed, sleep: sleep)
        #expect(model.choices.speed == 1.5)
        model.setSpeed(1.25)
        fingers.hold(.speed, sleep: sleep)
        #expect(model.choices.speed == 1 && fingers.shown == .word("Speed 1×"))
        fingers.hold(.speed, sleep: sleep)
        #expect(model.choices.speed == 1.25)
        player.say(.tracks(audio: [], subtitles: [PlayerTrack(id: 1, name: "a", selected: true)]))
        fingers.hold(.tracks, sleep: sleep)
        #expect(player.chosenSubtitles.last == 0)
        fingers.hold(.sleep, sleep: sleep)
        #expect(sleep.choice == .minutes(30))
        fingers.hold(.sleep, sleep: sleep)
        #expect(sleep.choice == nil)
        fingers.lock()
        fingers.hold(.speed, sleep: sleep)
        #expect(model.choices.speed == 1.25)
    }

    #if os(iOS)
    @Test func brightnessThatWasChangedElsewhereStays() {
        #expect(ScreenLight.isOurs(0.42, 0.4) && !ScreenLight.isOurs(0.7, 0.4))
    }
    #endif

    @Test func goesFromChapterToChapter() {
        defer { model.close() }
        fingers.press(.nextChapter)
        #expect(fingers.shown == .word("This film has no chapters"))
        player.say(.chapters([Chapter(title: "One", start: 0, end: 590), Chapter(title: "", start: 590, end: 2000), Chapter(title: "Three", start: 2000, end: 3600)]))
        fingers.press(.nextChapter)
        #expect(model.time == 2000)
        #expect(fingers.shown == .word("Three"))
        fingers.press(.nextChapter)
        #expect(model.time == 2000, "it is the last one")
        // Its own start first is only for someone who is well into it.
        fingers.press(.lastChapter)
        #expect(model.time == 590)
        #expect(fingers.shown == .word("Chapter 2"))
        model.seek(to: 700)
        fingers.press(.lastChapter)
        #expect(model.time == 590)
        fingers.press(.lastChapter)
        fingers.press(.lastChapter)
        #expect(model.time == 0)
    }

    @Test func pausesInTheMiddle() {
        defer { model.close() }
        fingers.tappedTwice(at: 0.5)
        #expect(model.paused)
        #expect(fingers.shown == .paused(true))
    }

    @Test func movesOnlyWhenTheFingerLetsGo() {
        defer { model.close() }
        fingers.swipeBegins(at: 0.3)
        fingers.swipes(x: 12, y: 0, width: 800)
        #expect(fingers.isMoving)
        fingers.swipes(x: 412, y: 30, width: 800)
        #expect(fingers.shown == .moving(from: 600, to: 660))
        #expect(player.seeks.isEmpty)
        fingers.swipeEnds()
        #expect(player.seeks == [660])
        #expect(!fingers.isMoving)
        #expect(fingers.cameFrom == 600)
        fingers.goBack()
        #expect(player.seeks == [660, 600])
        #expect(fingers.cameFrom == nil)
    }

    @Test func staysWhenTheFingerComesBack() {
        defer { model.close() }
        fingers.swipeBegins(at: 0.3)
        fingers.swipes(x: 12, y: 0, width: 800)
        fingers.swipes(x: 300, y: 0, width: 800)
        fingers.swipes(x: 15, y: 0, width: 800)
        fingers.swipeEnds()
        #expect(player.seeks.isEmpty)
        #expect(fingers.shown == nil)
    }

    @Test func aFingerTakenBySystemMovesNothing() {
        defer { model.close() }
        fingers.swipeBegins(at: 0.3)
        fingers.swipes(x: 12, y: 0, width: 800)
        fingers.swipes(x: 300, y: 0, width: 800)
        fingers.swipeEnds(isMeant: false)
        #expect(player.seeks.isEmpty)
        #expect(!fingers.isMoving)
    }

    @Test func changesTheLevels() {
        defer { model.close() }
        fingers.swipeBegins(at: 0.2)
        fingers.swipes(x: 0, y: -12, width: 800)
        fingers.swipes(x: 0, y: -67, width: 800)
        fingers.swipeEnds()
        #expect(levels.brightness == 0.75)
        #expect(levels.opened == 0)
        fingers.swipeBegins(at: 0.8)
        fingers.swipes(x: 0, y: 12, width: 800)
        fingers.swipes(x: 0, y: 67, width: 800)
        fingers.swipeEnds()
        #expect(levels.volume == 0.25)
        #expect((levels.opened, levels.closed) == (1, 1))
        #expect(player.volumes.isEmpty)
    }

    @Test func turnsTheFilmDownWhereTheDeviceCant() {
        defer { model.close() }
        levels.volume = nil
        fingers.swipeBegins(at: 0.8)
        fingers.swipes(x: 0, y: 12, width: 800)
        fingers.swipes(x: 0, y: 122, width: 800)
        #expect(player.volumes == [1, 0.5])
    }

    @Test func holdsForDoubleSpeed() {
        defer { model.close() }
        model.setSpeed(1.25)
        fingers.holds()
        #expect(model.choices.speed == 2)
        fingers.letsGo()
        #expect(model.choices.speed == 1.25)
        #expect(fingers.shown == nil)
        fingers.holds()
        fingers.holds(up: 20)
        #expect(fingers.shown == .fast(stays: false))
        fingers.holds(up: 45)
        fingers.letsGo()
        #expect(model.choices.speed == 2)
    }

    @Test func doesntHoldWhilePaused() {
        defer { model.close() }
        model.pause()
        fingers.holds()
        #expect(model.choices.speed == 1)
        #expect(fingers.shown == nil)
    }

    @Test func aLockedScreenTakesNothing() {
        defer { model.close() }
        fingers.lock()
        #expect(fingers.isLocked && fingers.showsUnlock)
        #expect(fingers.tapped(at: 0.5))
        fingers.tappedTwice(at: 0.9)
        fingers.holds()
        fingers.swipeBegins(at: 0.5)
        fingers.swipes(x: 100, y: 0, width: 800)
        fingers.togglePlay()
        #expect(player.seeks.isEmpty)
        #expect(!model.paused)
        #expect(model.choices.speed == 1)
        fingers.unlock()
        #expect(!fingers.isLocked && !fingers.showsUnlock)
    }

    @Test func keysChangeTheFilm() {
        defer { model.close() }
        fingers.press(.faster)
        #expect(model.choices.speed == 1.25)
        #expect(fingers.shown == .word("Speed \(PlayerWords.speed(1.25))"))
        fingers.press(.slower)
        fingers.press(.slower)
        #expect(model.choices.speed == 0.75)
        fingers.press(.later)
        #expect(model.choices.subtitleDelay == 0.1)
        fingers.press(.mute)
        #expect(model.choices.volume == 0)
        fingers.press(.mute)
        #expect(model.choices.volume == 1)
        fingers.press(.frame)
        #expect(model.paused)
        #expect(player.steps == [1])
        fingers.press(.lastFrame)
        #expect(player.steps == [1, -1])
    }

    @Test func turnsSubtitlesOffAndOnAgain() {
        defer { model.close() }
        func say(_ on: Int?) { player.say(.tracks(audio: [], subtitles: (1...3).map { PlayerTrack(id: $0, name: "\($0)", selected: $0 == on) })) }
        say(2)
        fingers.press(.subtitles)
        #expect(model.choices.subtitles == 0)
        say(nil)
        fingers.press(.subtitles)
        #expect(model.choices.subtitles == 2)
        say(2)
        fingers.press(.skip)
        #expect(model.choices.subtitles == 3)
        say(3)
        fingers.press(.skip)
        #expect(model.choices.subtitles == 0)
    }

    @Test func loopsBetweenTwoPlaces() {
        defer { model.close() }
        fingers.press(.loop)
        #expect(fingers.loop == .from(600))
        fingers.press(.loop)
        #expect(fingers.loop == .from(600))     // too short
        model.seek(to: 610)
        fingers.press(.loop)
        #expect(fingers.loop == .between(600, 610))
        #expect(model.time == 600)
        fingers.plays(at: 605)
        #expect(player.seeks == [610, 600])
        fingers.plays(at: 610.2)
        #expect(player.seeks == [610, 600, 600])
        fingers.plays(at: 900)      // moved out of it
        #expect(player.seeks.count == 3)
        fingers.press(.loop)
        #expect(fingers.loop == nil)
    }
}
