import Foundation
import Testing
@testable import PPlay

struct SmoothnessTests {
    @Test func countsOnlyWhatTheViewerDidNotCause() {
        var film = Smoothness()
        film.went(at: 100)
        film.waits(true, at: 101)
        film.waits(false, at: 103)
        #expect(film.stops == 0, "it has just begun")
        film.waits(true, at: 120)
        film.waits(true, at: 121)
        film.waits(false, at: 122.5)
        #expect(film.stops == 1 && film.stood == 2.5)
        // A skip ends the wait before it.
        film.waits(true, at: 200)
        film.went(at: 201)
        film.waits(true, at: 202)
        film.waits(false, at: 204)
        #expect(film.stops == 2 && film.stood == 3.5)
    }

    @Test func saysHowMuchWasWatched() {
        var film = Smoothness()
        for place in stride(from: 0.0, through: 59, by: 0.25) { film.plays(at: place) }
        #expect(film.summary(dropped: 0, load: nil) == nil, "too short to say anything")
        film.plays(at: 3000)
        #expect(film.shown == 59, "that was a skip")
        for place in stride(from: 3000.25, through: 3061, by: 0.25) { film.plays(at: place) }
        #expect(film.summary(dropped: 3, load: nil) == "Watched 2 min: stopped 0 times for 0.0 s, 3 dropped")
        let load = PictureLoad(milliseconds: 9, limit: 41, skipped: 2, late: 1, usesNeuralEngine: false)
        #expect(film.summary(dropped: 0, load: load)?.hasSuffix("2 skipped and 1 late with shaders") == true)
    }
}
