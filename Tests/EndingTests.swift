import Foundation
import Testing
@testable import PPlay

@Suite struct EndingTests {
    private let now = Date(timeIntervalSince1970: 1_780_000_000)

    private func episode(_ season: Int?, _ number: Int?, watched: Bool = true, in days: Double? = nil, isOut: Bool = true) -> Episode {
        var one = Episode(id: "\(season ?? -1):\(number ?? -1)", title: "A", season: season, episode: number, watched: watched, upcoming: days != nil || !isOut)
        one.released = days.map { now.addingTimeInterval($0 * 24 * 60 * 60) }
        return one
    }

    private func ending(_ videos: [Episode], _ video: String?) -> Ending {
        let details = Title.Details(name: "A", shape: .poster, genres: [], cast: [], directors: [], inLibrary: false, watched: false, progress: 0, videos: videos)
        return .of(details, video: video, now: now)
    }

    @Test func aFilmWasWatched() {
        #expect(Ending.of(nil, video: nil) == .watched)
        #expect(ending([], "a") == .watched)
        #expect(ending([episode(nil, nil)], "-1:-1") == .watched)
        #expect(Ending.watched.facts == nil && Ending.watched.dots == 0)
    }

    @Test func aSeriesIsFinished() {
        // The one that has just ended counts, and specials don't.
        let all = [episode(0, 1, watched: false), episode(1, 1), episode(1, 2), episode(2, 1, watched: false)]
        #expect(ending(all, "2:1") == .series(seasons: 2, episodes: 3))
        #expect(ending(all, "2:1").dots == 2)
        #expect(ending(all, "1:2") == .watched, "one is left")
        #expect(ending(all, "0:1") == .watched, "a special")
    }

    @Test func notWithGaps() {
        #expect(ending([episode(1, 1, watched: false), episode(1, 2)], "1:2") == .watched)
        #expect(ending([episode(1, 1), episode(1, 2, watched: false, isOut: false)], "1:1") == .watched, "it goes on, and nobody knows when")
    }

    @Test func saysWhenItGoesOn() {
        #expect(ending([episode(1, 1), episode(2, 1, watched: false, in: 1)], "1:1") == .waits("Season 2 begins tomorrow"))
        #expect(!Ending.waits("A").isFinished && Ending.waits("A").facts == "A")
    }

    @Test func aLongSeriesHasNoEndlessRow() {
        #expect(Ending.series(seasons: 34, episodes: 750).dots == 12)
        #expect(Ending.series(seasons: 1, episodes: 8).dots == 0)
    }
}
