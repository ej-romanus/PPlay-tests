import Foundation
import Testing
@testable import PPlay

struct EpisodePartTests {
    private func season(_ count: Int, from first: Int = 1) -> Season {
        Season(number: 1, episodes: (0..<count).map { Episode(id: "\($0)", title: "", season: 1, episode: first + $0, watched: false, upcoming: false) })
    }

    @Test func onlyLongSeasonsHaveParts() throws {
        #expect(season(24).parts == nil && season(75).parts == nil)
        let parts = try #require(season(120).parts)
        #expect(parts.map(\.name) == ["1 to 50", "51 to 100", "101 to 120"])
        #expect(parts.flatMap(\.places) == Array(0..<120))
        #expect(season(101, from: 900).parts?.last?.name == "1000")
    }

    @Test func whatWasSeenIsLeftOutButForTheLastOne() {
        #expect(EpisodePart.hidden(before: nil) == 0 && EpisodePart.hidden(before: 3) == 0)
        #expect(EpisodePart.hidden(before: 4) == 3 && EpisodePart.hidden(before: 20) == 19)
    }
}
