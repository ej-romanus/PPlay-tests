import Foundation
import Testing
@testable import PPlay

struct BatteryUseTests {
    /// A note every ten seconds, for so many minutes, while the level falls by five hundredths in as many minutes as it says.
    private func film(minutes: Int, step: Int, from start: Double = 1, before use: BatteryUse = BatteryUse(), at began: Double = 0) -> BatteryUse {
        var use = use
        for second in stride(from: 0, through: minutes * 60, by: 10) {
            use.note(level: start - Double(second / (step * 60)) * 0.05, isCharging: false, isPlaying: true, heat: .nominal, at: began + Double(second))
        }
        return use
    }

    @Test func countsFromOneStepToAnother() throws {
        #expect(film(minutes: 29, step: 15).anHour == nil, "it went down once, and nobody knows how full it was before")
        let use = film(minutes: 50, step: 15)
        #expect(abs(try #require(use.anHour) - 0.2) < 0.001)
        #expect(use.words == "20% an hour, lasts 5 hours")
        #expect(use.summary?.hasPrefix("Battery: 20% an hour, after 50 minutes without power") == true)
    }

    @Test func aPauseCostsTheFilmNothing() throws {
        var use = film(minutes: 40, step: 10)
        let before = try #require(use.anHour)
        use.note(level: 0.8, isCharging: false, isPlaying: false, heat: .nominal, at: 2401)
        use = film(minutes: 20, step: 10, from: 0.8, before: use, at: 90_000)
        #expect(abs(try #require(use.anHour) - before) < 0.01)
        #expect(Int(use.played / 60) == 60)
    }

    /// Nor does what went while it stood still and was then closed or moved, which is told before it plays again.
    @Test func whatGoesInAPauseIsNoFilms() throws {
        var use = film(minutes: 40, step: 10)
        let before = try #require(use.anHour)
        use.note(level: 0.8, isCharging: false, isPlaying: false, heat: .nominal, at: 2401)
        use.note(level: 0.65, isCharging: false, isPlaying: false, heat: .nominal, at: 2600)
        #expect(abs(try #require(use.anHour) - before) < 0.001)
        use.stop(at: 2601)
        use = film(minutes: 40, step: 10, from: 0.65, before: use, at: 2700)
        #expect(abs(try #require(use.anHour) - before) < 0.001)
    }

    @Test func powerBeginsItAgain() {
        var use = film(minutes: 40, step: 10)
        use.note(level: 0.8, isCharging: true, isPlaying: true, heat: .fair, at: 2410)
        #expect(use.anHour == nil)
        use.note(level: 0.9, isCharging: false, isPlaying: true, heat: .serious, at: 2420)
        use.note(level: 0.9, isCharging: false, isPlaying: true, heat: .fair, at: 2430)
        #expect(use.anHour == nil && use.hottest == .serious)
    }

    /// An hour at double speed is two hours of film, and most of that is what the log names.
    @Test func theLogTellsSpeedAndDrawing() {
        var use = BatteryUse()
        for second in stride(from: 0, through: 3000, by: 10) {
            use.note(level: 1 - Double(second / 600) * 0.05, isCharging: false, isPlaying: true, heat: .nominal, speed: 2, drawn: second > 600 ? "FSRCNNX" : nil, at: Double(second))
        }
        #expect(use.summary == "Battery: 30% an hour (15% for an hour of film, at 2 times its speed), after 50 minutes without power, at most cool, drawn: FSRCNNX for 80%, nothing for 20%")
        #expect(film(minutes: 50, step: 15).summary?.hasSuffix("at most cool, drawn: nothing") == true)
    }

    /// Episodes of ten minutes each: in none of them the level goes down twice.
    @Test func shortFilmsCountTogether() throws {
        var use = BatteryUse()
        for number in 0..<6 {
            let began = Double(number) * 660
            for second in stride(from: 0, through: 600, by: 10) {
                // Nothing is used between them, so that the time of the films alone is what counts.
                use.note(level: 1 - Double((number * 600 + second) / 900) * 0.05, isCharging: false, isPlaying: true, heat: .nominal, at: began + Double(second))
            }
            use.stop(at: began + 600)
        }
        #expect(abs(try #require(use.anHour) - 0.2) < 0.001)
        #expect(Int(use.played / 60) == 60)
    }

    /// What something else took between two films is no film's.
    @Test func aLongWayBetweenFilmsIsLeftOut() throws {
        var use = film(minutes: 40, step: 10)
        let before = try #require(use.anHour)
        use.stop(at: 2400)
        use = film(minutes: 40, step: 10, from: 0.5, before: use, at: 9000)
        #expect(abs(try #require(use.anHour) - before) < 0.001)
        // Also where it went down in a short one.
        use.stop(at: 11400)
        use.note(level: 0.2, isCharging: false, isPlaying: true, heat: .nominal, at: 11460)
        #expect(abs(try #require(use.anHour) - before) < 0.001)
    }

    @Test func isToldWhenThereIsMore() {
        var use = film(minutes: 12, step: 15)
        #expect(use.tell() != nil && use.tell() == nil)
        use = film(minutes: 2, step: 15, from: 1, before: use, at: 730)
        #expect(use.tell() == nil)
        use = film(minutes: 5, step: 15, from: 1, before: use, at: 860)
        #expect(use.tell() != nil)
    }

    @Test func saysNothingItDoesNotKnow() {
        var use = BatteryUse()
        for second in 0..<2000 { use.note(level: -1, isCharging: false, isPlaying: true, heat: .nominal, at: Double(second)) }
        #expect(use.anHour == nil && use.words == nil)
        #expect(film(minutes: 5, step: 1).summary == nil, "too short to say anything")
    }
}
