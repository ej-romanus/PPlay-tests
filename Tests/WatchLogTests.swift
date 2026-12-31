import Foundation
import Testing
@testable import PPlay

struct WatchLogTests {
    private let began = ContinuousClock.now

    /// What the core hears from positions at moments, both in seconds.
    private func hear(_ log: inout WatchLog, _ reports: [(at: Double, place: Double)]) -> [CoreCommand] {
        reports.flatMap { log.commands(for: .moved(to: $0.place, of: 5400), at: began + .seconds($0.at)) }
    }

    @Test func playingIsToldNowAndThen() {
        var log = WatchLog(start: 60)
        let heard = hear(&log, (0...48).map { (Double($0) / 4, 60 + Double($0) / 4) })
        #expect(heard == [.played(position: 60, length: 5400), .paused(paused: false),
                          .played(position: 65, length: 5400), .played(position: 70, length: 5400)])
        #expect(log.close() == [.played(position: 72, length: 5400), .closePlayer])
    }

    @Test func aSkipIsNotWatched() {
        var log = WatchLog(start: 0)
        _ = hear(&log, [(0, 0), (1, 1)])
        #expect(hear(&log, [(1.25, 11)]) == [.played(position: 1, length: 5400), .skipped(position: 11, length: 5400)])
        #expect(hear(&log, [(1.5, 1)]) == [.skipped(position: 1, length: 5400)])
        #expect(hear(&log, [(1.75, 1.25)]).isEmpty)
    }

    @Test func playingAtDoubleSpeedIsWatched() {
        var log = WatchLog(start: 0)
        let heard = hear(&log, [(0, 0), (1, 2), (2, 4), (3, 6)])
        #expect(heard.last == .played(position: 6, length: 5400))
    }

    @Test func afterAStallASkipIsStillASkip() {
        var log = WatchLog(start: 0)
        _ = hear(&log, [(0, 0), (1, 1)])
        #expect(hear(&log, [(60, 1.25), (120, 41)]) == [.played(position: 1.25, length: 5400), .skipped(position: 41, length: 5400)])
    }

    @Test func theCreditsAreTheLastTenth() {
        var log = WatchLog(start: 0)
        #expect(!log.isInCredits)
        _ = hear(&log, [(0, 4860)])
        #expect(!log.isInCredits)
        _ = hear(&log, [(0.25, 4861)])
        #expect(log.isInCredits)
    }

    @Test func anEpisodeWithLongCreditsIsOverOnceTheyBegin() {
        var log = WatchLog(start: 0)
        #expect(log.commands(for: .credits(4500)).isEmpty)
        _ = hear(&log, [(0, 4502)])
        #expect(!log.isInCredits)
        _ = hear(&log, [(5, 4506)])
        #expect(log.isInCredits)
        #expect(log.close() == [.played(position: 4506, length: 5400), .skipped(position: 5399, length: 5400), .closePlayer])
    }

    @Test func aLongFilmIsNotOverBeforeItsCredits() {
        var log = WatchLog(start: 0)
        _ = log.commands(for: .credits(5200))
        _ = hear(&log, [(0, 5000)])
        #expect(!log.isInCredits)
        #expect(log.close() == [.skipped(position: 5400 * 0.895, length: 5400), .closePlayer])
        // What the core would do anyway needs no word.
        log = WatchLog(start: 0)
        _ = log.commands(for: .credits(5200))
        _ = hear(&log, [(0, 5300)])
        #expect(log.close() == [.closePlayer])
    }

    @Test func aLogThatStartsPausedSaysSo() {
        var log = WatchLog(start: 0, paused: true)
        #expect(hear(&log, [(0, 0)]) == [.played(position: 0, length: 5400), .paused(paused: true)])
    }

    @Test func openingAtAnEarlierKeyframeIsASkip() {
        var log = WatchLog(start: 60)
        #expect(hear(&log, [(0, 55)]) == [.played(position: 60, length: 5400), .paused(paused: false), .skipped(position: 55, length: 5400)])
    }

    @Test func movingWhilePausedIsASkip() {
        var log = WatchLog(start: 0)
        _ = hear(&log, [(0, 0), (1, 1)])
        #expect(log.commands(for: .paused(true), at: began + .seconds(1)) == [.played(position: 1, length: 5400), .paused(paused: true)])
        #expect(log.commands(for: .paused(true), at: began + .seconds(2)).isEmpty)
        #expect(hear(&log, [(600, 90)]) == [.skipped(position: 90, length: 5400)])
        // The time that it was paused doesn't make the next skip look like playing.
        #expect(log.commands(for: .paused(false), at: began + .seconds(900)) == [.paused(paused: false)])
        #expect(hear(&log, [(900.25, 120)]) == [.skipped(position: 120, length: 5400)])
    }

    @Test func theEndIsToldAfterTheLastOfIt() {
        var log = WatchLog(start: 5398)
        _ = hear(&log, [(0, 5398), (2, 5400)])
        #expect(log.commands(for: .ended) == [.played(position: 5400, length: 5400), .ended])
        #expect(log.close() == [.closePlayer])
    }

    @Test func aFailureStopsTheCountUntilItPlaysAgain() {
        var log = WatchLog(start: 0)
        _ = hear(&log, [(0, 0), (2, 2)])
        #expect(log.commands(for: .failed) == [.played(position: 2, length: 5400), .failed])
        #expect(hear(&log, [(9, 2)]) == [.paused(paused: false)])
    }

    @Test func nothingIsToldBeforeItPlays() {
        var log = WatchLog(start: 60)
        #expect(log.commands(for: .paused(true)).isEmpty)
        #expect(log.commands(for: .paused(false)).isEmpty)
        #expect(log.commands(for: .moved(to: 0, of: 0)).isEmpty)
        #expect(log.close() == [.closePlayer])
    }
}
