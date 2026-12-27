import CoreMedia
import Testing
@testable import PPlay

@Suite struct OutputTests {
    @Test func theFilmStartsWhereItsPlaceIsNow() {
        let range = FilmTime.range(now: 5000, position: 1200, length: 6000)
        #expect(range.start.seconds == 3800)
        #expect(range.duration.seconds == 6000)
    }

    @Test(arguments: [-3.0, 0, 42, 6000, 6100])
    func theRangeAlwaysHoldsNow(position: Double) {
        let now = 123_456.789
        let range = FilmTime.range(now: now, position: position, length: 6000)
        #expect(range.start.seconds <= now + 0.001)
        #expect(range.end.seconds >= now - 0.001)
    }

    @Test func aFilmWithoutLengthIsLive() {
        let range = FilmTime.range(now: 5000, position: 10, length: 0)
        #expect(range.duration == .positiveInfinity)
        #expect(range.isValid)
    }

    @Test func skipsStayInTheFilm() {
        #expect(FilmTime.place(after: 10, from: 50, length: 100) == 60)
        #expect(FilmTime.place(after: 10, from: 95, length: 100) == 100)
        #expect(FilmTime.place(after: -10, from: 5, length: 100) == 0)
        #expect(FilmTime.place(after: 10, from: 95, length: 0) == 105)
    }

    @Test func saysWhichOutputDraws() {
        #expect(PlaybackInfo.output("avfoundation") == "Straight from the decoder")
        #expect(PlaybackInfo.output("gpu-next") == "Drawn by mpv")
        #expect(PlaybackInfo.output("—") == "Not started")
    }
}
