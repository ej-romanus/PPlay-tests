import Foundation
import Testing
@testable import PPlay

struct CalloutTests {
    private let now = Date(timeIntervalSince1970: 1_780_000_000)

    private func about(_ awards: String? = nil, rating: Double? = nil) -> AlikeTitle { AlikeTitle(id: "tt1", type: "movie", name: "One", rating: rating, awards: awards) }

    private func episode(_ season: Int, _ number: Int, daysAgo: Double, upcoming: Bool = false) -> Episode {
        Episode(id: "\(season):\(number)", title: "", season: season, episode: number, released: now.addingTimeInterval(-daysAgo * 86_400), watched: false, upcoming: upcoming)
    }

    private func best(rank: Int? = nil, _ episodes: [Episode] = [], _ about: AlikeTitle? = nil, isNew: Bool = false) -> Callout? {
        Callout.best(rank: rank, isSeries: false, episodes: episodes, about: about, isNew: isNew, now: now)
    }

    @Test func theBestOneWins() {
        let season = [episode(1, 1, daysAgo: 400), episode(2, 1, daysAgo: 5)], prized = about("Won 6 Oscars. 177 wins", rating: 9)
        #expect(best(rank: 3, season, prized, isNew: true) == .popular(3, isSeries: false))
        #expect(best(season, prized, isNew: true) == .season(2))
        #expect(best([], prized, isNew: true) == .won(.oscar, 6))
        #expect(best([], about("Nominated for 1 Oscar. 71 wins", rating: 9), isNew: true) == .nominated)
        #expect(best([], about(rating: 8.5), isNew: true) == .rated)
        #expect(best([], about(rating: 8.4), isNew: true) == .new)
        #expect(best([], about(rating: 8.4)) == nil && best() == nil)
        // When it comes out counts more than how many people wait for it.
        let coming = Callout.best(coming: "Comes out tomorrow", rank: 1, isSeries: false, about: prized, isNew: false, now: now)
        #expect(coming == .coming("Comes out tomorrow") && coming?.words == "Comes out tomorrow" && coming?.icon == .calendar)
    }

    @Test(arguments: [("Won 1 Primetime Emmy. 3 wins total", Callout.won(.emmy, 1)), ("Won 1 Oscar and 2 Emmys. 12 wins total", .won(.oscar, 1)),
                      ("Won 1 BAFTA Award. Nominated for 2 Oscars", nil), ("Nominated for 3 Primetime Emmys. 8 wins", nil), ("177 wins", nil)])
    func readsPrizes(awards: String, callout: Callout?) {
        #expect(best([], about(awards)) == callout)
    }

    @Test func aSeasonIsNewForAMonth() {
        #expect(best([episode(1, 1, daysAgo: 2)]) == nil)
        #expect(best([episode(2, 1, daysAgo: 31), episode(2, 5, daysAgo: 3)]) == nil)
        #expect(best([episode(2, 1, daysAgo: 29), episode(3, 1, daysAgo: -10, upcoming: true)]) == .season(2))
        // The specials are no season.
        #expect(best([episode(0, 1, daysAgo: 2)]) == nil)
    }

    @Test func theLastScoresAreKept() {
        var scores = HeroScores(kept: [["odd"]])
        #expect(scores.of("odd") == nil && scores.keep("82", of: "tt1") && !scores.keep("82", of: "tt1") && scores.of("tt1") == "82")
        #expect(scores.keep("83", of: "tt1") && scores.of("tt1") == "83")
        for number in 2...41 { _ = scores.keep("50", of: "tt\(number)") }
        #expect(scores.kept.count == 40 && scores.of("tt1") == nil && scores.of("tt41") == "50")
    }

    @MainActor @Test func whatComesLateWaitsForTheNextTime() async {
        let film = TitleRef(type: "movie", id: "tt1", name: "One"), known = about("Won 6 Oscars. 177 wins")
        let quick = CalloutFacts { _ in known }
        await quick.ask(about: film)
        #expect(quick.shown["tt1"] == known)
        let slow = CalloutFacts { _ in try? await Task.sleep(for: .seconds(CalloutFacts.patience + 0.1)); return known }
        await slow.ask(about: film)
        #expect(slow.shown.isEmpty)
        await slow.ask(about: film)
        #expect(slow.shown["tt1"] == known)
        // Nothing known is no answer.
        let none = CalloutFacts { $0 }
        await none.ask(about: film)
        #expect(none.shown.isEmpty)
    }
}
