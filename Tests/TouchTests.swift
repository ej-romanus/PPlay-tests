import SwiftUI
import Testing
@testable import PPlay

@Suite struct SwipeTests {
    @Test func waitsUntilItIsClear() {
        #expect(Swipe.begins(x: 5, y: 5, at: 0.2, changesLevels: true) == nil)
        #expect(Swipe.begins(x: 20, y: 6, at: 0.2, changesLevels: true) == .across)
        #expect(Swipe.begins(x: 5, y: -20, at: 0.2, changesLevels: true) == .brightness)
        #expect(Swipe.begins(x: 5, y: -20, at: 0.8, changesLevels: true) == .volume)
        #expect(Swipe.begins(x: 5, y: -20, at: 0.8, changesLevels: false) == nil)
        // Nearly slanted could be either.
        #expect(Swipe.begins(x: 18, y: 20, at: 0.8, changesLevels: true) == nil)
    }

    /// Down in the middle third closes the film, and up does nothing there. Everything else is as it was.
    @Test func onlyDownInTheMiddleLeaves() {
        func begins(_ x: Double, _ y: Double, at part: Double, levels: Bool = true, leaves: Bool = true) -> Swipe? {
            Swipe.begins(x: x, y: y, at: part, changesLevels: levels, leaves: leaves)
        }
        #expect(begins(3, 20, at: 0.5) == .away && begins(3, 20, at: 0.35) == .away && begins(3, 20, at: 0.65) == .away)
        #expect(begins(3, 20, at: 0.5, levels: false) == .away)
        #expect(begins(3, -20, at: 0.45) == nil && begins(3, -20, at: 0.55) == nil)
        #expect(begins(3, -20, at: 0.55, leaves: false) == .volume)
        #expect(begins(3, -20, at: 0.5, levels: false) == nil)
        #expect(begins(3, 20, at: 0.2) == .brightness && begins(3, 20, at: 0.8) == .volume)
        #expect(begins(3, 20, at: 0.8, levels: false) == nil)
        #expect(begins(18, 20, at: 0.5) == nil)
        #expect(begins(20, 15, at: 0.5) == .across)
        #expect(begins(3, 20, at: 0.55, leaves: false) == .volume, "as before, when a panel is open")
    }

    @Test func leavesFromAClearPoint() {
        #expect(!Swipe.leaves(y: 150, speed: 0) && Swipe.leaves(y: 160, speed: 0))
        #expect(Swipe.leaves(y: 60, speed: 600), "a flick")
        #expect(!Swipe.leaves(y: 20, speed: 900), "a short one by accident")
        #expect(!Swipe.leaves(y: 200, speed: -400), "thought better of it")
        #expect(Swipe.scale(y: 0) == 1 && Swipe.scale(y: -50) == 1 && abs(Swipe.scale(y: 900) - 0.86) < 0.0001)
        #expect(Swipe.follows(y: 80) == 80 && Swipe.follows(y: -30) == -10)
        // On its way back it is as fast as the finger was, whichever way that went.
        #expect(Swipe.carriesOn(speed: -300, from: 100) == 3 && Swipe.carriesOn(speed: 300, from: 100) == -3)
        #expect(Swipe.carriesOn(speed: -5000, from: 20) == 10 && Swipe.carriesOn(speed: 900, from: 4) == 0)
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

    @Test func thePictureFollowsTwoFingers() {
        let whole = Pinch(growth: 1.4, fills: false), full = Pinch(growth: 1.4, fills: true)
        #expect(whole.scale(1.2) == 1.2 && whole.end(fills: true) == 1.4 && whole.end(fills: false) == 1)
        #expect(full.scale(0.8) == 0.8 && abs(full.end(fills: false) - 1 / 1.4) < 0.0001 && full.end(fills: true) == 1)
        // A third of the way past the ends, and not far.
        #expect(abs(whole.scale(1.7) - 1.5) < 0.0001 && abs(whole.scale(0.7) - 0.9) < 0.0001)
        #expect(abs(whole.scale(9) - 1.6) < 0.0001 && abs(full.scale(1.3) - 1.1) < 0.0001)
        // To the nearer end, or on with a flick.
        #expect(!whole.ends(1.15) && whole.ends(1.25) && whole.ends(1.15, speed: 1) && !whole.ends(1.25, speed: -1))
        #expect(full.ends(0.9) && !full.ends(0.8))
        // A wide film on an upright iPhone.
        #expect(Pinch(growth: 5, fills: false).ends(1.4) && !Pinch(growth: 5, fills: true).ends(0.7))
        // Caught while it was still on its way.
        #expect(abs(Pinch(growth: 1.4, fills: false, start: 1.2).scale(1.1) - 1.32) < 0.0001)
    }

    @Test func aFilmOfTheScreensShapeOnlyGivesWay() {
        let pinch = Pinch(growth: 1.01, fills: false)
        #expect(abs(pinch.scale(3) - 1.06) < 0.0001 && abs(pinch.scale(0.1) - 0.94) < 0.0001)
        #expect(pinch.end(fills: true) == 1 && pinch.end(fills: false) == 1)
        #expect(!pinch.ends(1.1) && pinch.ends(1.2))
        let close = Pinch(growth: 1.04, fills: false)
        #expect(!close.ends(1.03) && close.ends(1.06), "a tremble changes nothing")
    }

    @Test func aLevelGivesWayAtItsEnds() {
        #expect(Swipe.past(from: 0.5, y: -55) == 0)
        #expect(abs(Swipe.past(from: 0.5, y: -132) - 22) < 0.0001 && abs(Swipe.past(from: 0.5, y: 132) + 22) < 0.0001)
        #expect(Swipe.gives(past: 0) == 0 && Swipe.gives(past: -60) == Swipe.gives(past: 60))
        #expect(Swipe.gives(past: 30) > 3 && Swipe.gives(past: 5000) <= 8)
        var stop = EndStop(at: 0.5)
        var felt: [Bool] = []
        for level in [0.9, 1, 1, 0.97, 1, 0.9, 1, 0.02, 0] { felt.append(stop.reaches(level)) }
        #expect(felt == [false, true, false, false, false, false, true, false, false])
        var full = EndStop(at: 1)
        let again = full.reaches(1)
        #expect(!again, "it was there already")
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
        #expect(fingers.skipped(1) == nil)
        // The button in the menu, a key and a tap are one and the same.
        fingers.skip(-1, feels: false)
        fingers.press(.back)
        #expect(fingers.skipped(-1) == step * -3)
        #expect(model.time == 600 - Double(step))
    }

    @Test func aButtonIsOnlyFeltOnce() {
        defer { model.close() }
        var felt = 0
        fingers.feel = { felt += 1 }
        fingers.skip(1, feels: false)
        #expect(felt == 0)
        fingers.skip(1)
        #expect(felt == 1)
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

    @Test func aFilmIsSwipedAway() {
        defer { model.close() }
        var left = 0, felt = 0
        fingers.leave = { left += 1 }
        fingers.feel = { felt += 1 }
        func swipe(_ ways: [Double], speed: Double = 0, isMeant: Bool = true, mayLeave: Bool = true) {
            fingers.swipeBegins(at: 0.5, mayLeave: mayLeave)
            for y in ways { fingers.swipes(x: 0, y: y, width: 800) }
            fingers.swipeEnds(isMeant: isMeant, speed: speed)
        }
        swipe([12, 100])
        #expect(left == 0 && felt == 0 && !fingers.isCarried)
        swipe([12, 200, 100, 200], isMeant: false)
        #expect(left == 0 && felt == 1, "the system took the finger")
        swipe([12, 80], speed: 900)
        #expect(left == 1 && fingers.isCarried, "nothing comes back while it closes")
        #expect(!model.paused && levels.volume == 0.5 && levels.brightness == 0.5)
        swipe([12, 67], mayLeave: false)
        #expect(left == 1 && levels.volume == 0.25)
    }

    @Test func pinchesAsBeforeWithoutApplesPicture() {
        defer { model.close() }
        fingers.pinchBegins(mayMove: true)
        fingers.pinches(1.3)
        #expect(!fingers.isCarried && !model.choices.fills)
        fingers.pinchEnds(1.3)
        #expect(model.choices.fills)
        fingers.pinchBegins(mayMove: true)
        fingers.pinchEnds(0.95)
        #expect(model.choices.fills, "too little")
        fingers.pinchBegins(mayMove: true)
        fingers.pinchEnds(0.5, isMeant: false)
        #expect(model.choices.fills)
    }

    @Test func feelsTheEndOfALevelOnce() {
        defer { model.close() }
        var felt = 0
        fingers.feel = { felt += 1 }
        fingers.swipeBegins(at: 0.8)
        for y in [-12.0, -100, -130, -160, -190] { fingers.swipes(x: 0, y: y, width: 800) }
        #expect(levels.volume == 1 && felt == 1)
        #expect(abs(fingers.past - 68) < 0.0001)
        fingers.swipeEnds()
        #expect(fingers.past == 0)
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

    /// Add-ons can find hundreds of files, and each would be fetched on the way.
    @Test func theKeyForSubtitlesPassesOverThoseOfAddons() {
        defer { model.close() }
        var tracks = ["ara", "eng", "fre"].enumerated().map { PlayerTrack(id: $0 + 1, name: $1, selected: false, label: TrackLabel(language: $1, title: "")) }
        tracks += (4...203).map { PlayerTrack(id: $0, name: "French", selected: false, label: TrackLabel(language: "fre", title: "", addon: "Subs")) }
        func say(_ on: Int) {
            for place in tracks.indices { tracks[place].selected = tracks[place].id == on }
            player.say(.tracks(audio: [], subtitles: tracks))
        }
        say(0)
        var seen: [Int] = []
        for _ in 0..<4 {
            fingers.press(.skip)
            seen.append(model.choices.subtitles ?? -1)
            say(seen.last ?? 0)
        }
        #expect(seen == [1, 2, 3, 0])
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
