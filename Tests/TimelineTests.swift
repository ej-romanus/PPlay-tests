import CoreGraphics
import Foundation
import Testing
@testable import PPlay

@Suite struct ScrubTests {
    private func scrub(reach: Int = 2) -> Scrub { Scrub(from: 3600, duration: 7200, reach: reach) }

    @Test func aFingerOnTheTimelineIsAtThatPlace() {
        var scrub = scrub()
        #expect(scrub.stays)
        scrub.move(x: 175, lift: 0, width: 700)
        #expect(scrub.to == 1800 && !scrub.isFine && !scrub.stays)
        scrub.move(x: 355, lift: 10, width: 700)
        #expect(scrub.stays)
        scrub.move(x: 900, lift: 0, width: 700)
        #expect(scrub.to == 7200)
    }

    @Test func takingHoldOfTheKnobMovesNothing() {
        var scrub = Scrub(from: 3600, duration: 7200)
        scrub.move(x: 515, lift: 0, width: 1000)
        #expect(scrub.to == 3600)
        scrub.move(x: 615, lift: 0, width: 1000)
        #expect(abs(scrub.to - 4320) < 0.001)
    }

    @Test func aboveItItGoesPictureByPicture() {
        var scrub = scrub()
        scrub.move(x: 175, lift: 30, width: 700)
        scrub.move(x: 180, lift: 61, width: 700)
        #expect(scrub.isFine && scrub.to == 1800)
        scrub.move(x: 221, lift: 90, width: 700)
        #expect(scrub.to == 1815)
        scrub.move(x: 100, lift: 45, width: 700)
        #expect(scrub.isFine && scrub.to == 1770)
        scrub.move(x: 350, lift: 39, width: 700)
        #expect(!scrub.isFine && scrub.to == 3600)
    }

    @Test func itStaysWithinTheFilm() {
        var scrub = Scrub(from: 100, duration: 7200)
        scrub.move(x: 1, lift: 0, width: 700)
        scrub.move(x: 1, lift: 70, width: 700)
        scrub.move(x: -399, lift: 70, width: 700)
        #expect(scrub.to >= 0)
        #expect(scrub.places.allSatisfy { $0 >= 0 })
    }

    @Test func oneStepIsNotStaying() {
        var scrub = scrub()
        scrub.move(x: 350, lift: 0, width: 700)
        scrub.move(x: 350, lift: 70, width: 700)
        #expect(scrub.stays)
        scrub.move(x: 390, lift: 70, width: 700)
        #expect(scrub.to == 3615 && !scrub.stays)
    }

    @Test func theMiddleComesFirst() {
        var scrub = scrub(reach: 3)
        scrub.move(x: 176, lift: 0, width: 700)
        #expect(scrub.places == [1810])
        scrub.move(x: 700, lift: 0, width: 700)
        #expect(scrub.places == [7199], "still in the film")
        scrub.move(x: 175, lift: 0, width: 700)
        scrub.move(x: 175, lift: 70, width: 700)
        #expect(scrub.places == [1800, 1815, 1785, 1830, 1770, 1845, 1755])
        #expect(Scrub(from: 60, duration: 600).step == 5)
    }
}

private final class Taker: PictureTaker {
    var asked: [Int] = []
    var hasPictures = true
    var stopped = false

    func picture(at second: Int) async -> CGImage? {
        asked.append(second)
        guard hasPictures else { return nil }
        return CGContext(data: nil, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                         bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)?.makeImage()
    }
    func stop() { stopped = true }
}

@Suite @MainActor struct PreviewsTests {
    private let taker = Taker()

    private func finger(_ time: TimeInterval, lift: Double = 0) -> Scrub {
        var scrub = Scrub(from: 0, duration: 7200)
        scrub.move(x: time / 10, lift: 0, width: 720)
        if lift > 0 { scrub.move(x: time / 10, lift: lift, width: 720) }
        return scrub
    }

    private func wait(_ isThere: () -> Bool) async throws {
        for _ in 0..<200 where !isThere() { try await Task.sleep(for: .milliseconds(10)) }
        #expect(isThere())
    }

    @Test func theFilmOpensOnceForAllPictures() async throws {
        var opened = 0
        let previews = Previews(patience: .zero, rest: .milliseconds(50)) { [taker] in opened += 1; return taker }
        previews.scrub = finger(1000)
        try await wait { previews.current != nil }
        previews.scrub = finger(1003)
        previews.scrub = finger(2000, lift: 70)
        try await wait { previews.pictures.count == 6 }
        #expect(taker.asked == [1000, 2000, 2015, 1985, 2030, 1970])
        #expect(opened == 1 && !taker.stopped)
        previews.scrub = nil
        try await wait { taker.stopped }
        #expect(previews.pictures.count == 6)
        previews.scrub = finger(3000)
        #expect(previews.current == nil, "not the picture of the last time")
        try await wait { opened == 2 }
        previews.close()
    }

    @Test func aTapOpensNothing() async throws {
        let previews = Previews(patience: .milliseconds(60)) { Issue.record("opened"); return nil }
        previews.scrub = finger(1000)
        previews.scrub = nil
        try await Task.sleep(for: .milliseconds(150))
        #expect(previews.pictures.isEmpty && !previews.isOff)
        previews.close()
    }

    @Test func itGivesUpOnAFilmWithoutPictures() async throws {
        taker.hasPictures = false
        let previews = Previews(patience: .zero) { [taker] in taker }
        previews.scrub = finger(1000)
        try await wait { previews.isOff }
        #expect(taker.asked.count == 3 && taker.stopped)
        let torrent = Previews(patience: .zero) { nil }
        torrent.scrub = finger(1000)
        try await wait { torrent.isOff }
    }

    @Test func aBrokenConnectionIsForgiven() async throws {
        let previews = Previews(patience: .zero, grudge: .milliseconds(50)) { [taker] in taker }
        previews.scrub = finger(1000)
        try await wait { previews.current != nil }
        taker.hasPictures = false
        previews.scrub = finger(2000)
        try await wait { previews.isOff }
        taker.hasPictures = true
        try await wait { !previews.isOff && previews.pictures[2000] != nil }
        previews.close()
        try await Task.sleep(for: .milliseconds(100))
        #expect(previews.isOff)
    }

    @Test func aPointerSeesItBeforeAnyonePresses() async throws {
        let previews = Previews(patience: .zero, rest: .milliseconds(50)) { [taker] in taker }
        previews.glance = Scrub(at: 100, width: 720, duration: 7200)
        #expect(previews.glance?.to == 1000)
        try await wait { previews.current != nil }
        #expect(previews.scrub == nil)
        // The finger that presses has the say.
        previews.scrub = finger(3000)
        try await wait { taker.asked == [1000, 3000] }
        previews.scrub = nil
        #expect(!taker.stopped)
        previews.glance = nil
        try await wait { taker.stopped }
        previews.close()
    }

    @Test func aPointerOnItsWayOpensNothing() async throws {
        let previews = Previews(patience: .zero, glancing: .milliseconds(60)) { Issue.record("opened"); return nil }
        previews.glance = Scrub(at: 100, width: 720, duration: 7200)
        previews.glance = nil
        try await Task.sleep(for: .milliseconds(150))
        #expect(!previews.isOff)
        previews.close()
    }

    @Test func aListGetsItsPicturesAfterTheFinger() async throws {
        let previews = Previews(patience: .zero, rest: .milliseconds(50)) { [taker] in taker }
        previews.want([10, 20, 30])
        previews.scrub = finger(1000)
        try await wait { previews.pictures.count == 4 }
        #expect(taker.asked == [1000, 10, 20, 30])
        previews.scrub = nil
        #expect(!taker.stopped)
        previews.want([])
        try await wait { taker.stopped }
        previews.close()
    }

    @Test func aPlaceWithoutAPictureIsAskedOnce() async throws {
        taker.hasPictures = false
        let previews = Previews(patience: .zero) { [taker] in taker }
        previews.want([10, 20])
        try await wait { taker.asked == [10, 20] }
        try await Task.sleep(for: .milliseconds(50))
        #expect(taker.asked == [10, 20] && !previews.isOff)
        previews.close()
    }

    @Test func onlyLinksAndFilesHavePictures() {
        func has(_ address: String) -> Bool { FilmPictures.of(PlayerItem(url: URL(string: address)!, title: ""), trustsServer: false) != nil }
        #expect(has("https://example.com/a.mkv"))
        #expect(has("file:///tmp/a.mkv"))
        #expect(!has("https://example.com/live.m3u8"))
        #expect(!has("rtsp://example.com/a"))
        #expect(FilmPictures.has(PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "")))
    }
}

@Suite(.serialized) @MainActor struct SleepTimerTests {
    private func playing() -> (PlayerModel, StandIn) {
        let player = StandIn()
        let model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A"), mpv: { player })
        model.start()
        player.say(.ready)
        player.say(.paused(false))
        player.say(.time(60, duration: 6000, buffered: 80))
        return (model, player)
    }

    private func wait(_ isThere: () -> Bool) async throws {
        for _ in 0..<300 where !isThere() { try await Task.sleep(for: .milliseconds(10)) }
        #expect(isThere())
    }

    @Test func theSoundFadesAndTheFilmStops() async throws {
        let (model, player) = playing()
        defer { model.close() }
        let timer = SleepTimer(minute: .milliseconds(20), fade: .milliseconds(100))
        timer.model = model
        timer.set(.minutes(10))
        #expect(timer.left == 10 && timer.words == "10 min")
        try await wait { timer.choice == nil }
        #expect(model.paused)
        #expect(player.fades.count == 51)
        #expect(player.fades.dropLast().last == 0)
        #expect(player.fades.last == 1, "the next film can be heard again")
        #expect(timer.words == "Off")
    }

    @Test func aTouchWhileItFadesGivesMoreTime() async throws {
        let (model, player) = playing()
        defer { model.close() }
        let timer = SleepTimer(minute: .milliseconds(100), fade: .milliseconds(900))
        timer.model = model
        timer.touched()
        #expect(timer.choice == nil)
        timer.set(.minutes(10))
        try await wait { timer.isFading }
        timer.touched()
        #expect(timer.choice == .minutes(10) && timer.left == 10 && !timer.isFading)
        #expect(player.fades.last == 1)
        #expect(!model.paused)
        timer.set(nil)
    }

    @Test func itWaitsForTheNextEpisode() async throws {
        let timer = SleepTimer(minute: .milliseconds(1), fade: .milliseconds(10))
        timer.set(.minutes(10))
        try await Task.sleep(for: .milliseconds(100))
        #expect(timer.choice != nil)
        let (model, _) = playing()
        defer { model.close() }
        timer.model = model
        try await wait { timer.choice == nil }
        #expect(model.paused)
    }

    @Test func atTheEndNothingCounts() {
        let timer = SleepTimer()
        timer.set(.atEnd)
        #expect(timer.left == nil && timer.words == "At the end")
    }
}
