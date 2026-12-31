import Foundation
import Testing
@testable import PPlay

struct TasteTableTests {
    private let table = TasteTable.shared

    @Test func hasAllThatItWasMadeWith() throws {
        #expect(table.titles.count > 5000 && Set(table.titles.map(\.id)).count == table.titles.count)
        #expect(table.titles.allSatisfy { !$0.name.isEmpty && $0.poster != nil && table.entry($0.id) != nil })
        let film = try #require(table.titles.first { $0.id == "tt0117951" })
        #expect(film.name == "Trainspotting" && film.type == "movie" && film.release == "1996" && film.genres.contains("Drama"))
        let entry = try #require(table.entry("tt0117951"))
        #expect(entry.quality > 75 && abs(entry.place.likeness(entry.place) - 1) < 0.05)
        for odd in ["", "tt", "tt1", "tt99999999999999", "kitsu:12", "tt00x"] { #expect(table.entry(odd) == nil) }
    }

    @Test func everyMoodHasTitlesAndANameOfItsOwn() {
        #expect(Set(Mood.all.map(\.key)).count == Mood.all.count && Set(Mood.all.map(\.name)).count == Mood.all.count)
        let named = Set(table.titles.map(\.id))
        for mood in Mood.all + [.christmas] { #expect((table.collections[mood.key] ?? []).intersection(named).count >= 12, "\(mood.key)") }
    }

    @Test func aTitleThatIsNewerThanTheTableIsWorthWhatItsRatingSays() {
        func film(_ rating: Double?, _ genres: [String] = ["Drama"], type: String = "movie") -> Double {
            table.entry(AlikeTitle(id: "tt99999999", type: type, name: "New", release: "2027", genres: genres, rating: rating)).quality
        }
        #expect(film(8) > film(7) && film(7) > TasteTable.worthIt && film(6) < TasteTable.worthIt)
        #expect(film(7, type: "series") < film(7) && film(6.4, ["Horror"]) > film(6.4))
        // A few fans can give anything a 10.
        #expect(film(10) == 70)
        #expect(film(nil) >= TasteTable.worthIt && film(nil) < 60)
    }

    @Test func brokenFilesKnowNothing() {
        for data in [Data(), Data("TST1".utf8), Data(repeating: 0xff, count: 400), Data("TST1".utf8) + Data([53, 0, 0, 0, 0, 0, 0x80, 0x3f, 0xff, 0xff, 0xff, 0x7f])] {
            let table = TasteTable(places: data, names: data, collections: data, guess: data)
            #expect(table.entry("tt0117951") == nil && table.titles.isEmpty)
            #expect(table.entry(AlikeTitle(id: "tt0117951", type: "movie", name: "")).place == TastePlace())
        }
    }
}

struct TasteTests {
    private let table = TasteTable.shared

    private func title(_ id: String) -> AlikeTitle { table.titles.first { $0.id == id } ?? AlikeTitle(id: id, type: "movie", name: id) }
    private func taste(_ ids: [String], not: [String] = []) -> TasteOrder {
        TasteOrder(Taste(liked: ids.map { Taste.Sign(title: title($0), weight: 1) }, unwanted: not.map { Taste.Sign(title: title($0), weight: 1) }), table: table)
    }

    private let scares = ["tt7784604", "tt1457767", "tt0081505", "tt0070047", "tt5052448"]        // Hereditary, The Conjuring, The Shining, The Exorcist, Get Out
    private let laughs = ["tt0829482", "tt1119646", "tt0357413", "tt0838283", "tt1478338"]        // Superbad, The Hangover, Anchorman, Step Brothers, Bridesmaids

    @Test func bringsWhatGoesWithWhatTheyLike() {
        func share(_ order: TasteOrder, _ genre: String) -> Double {
            let first = TasteOrder.varied(order.sorted(table.titles), 30)
            return Double(first.filter { $0.title.genres.contains(genre) }.count) / 30
        }
        let scared = taste(scares), amused = taste(laughs)
        #expect(share(scared, "Horror") >= 0.35 && share(amused, "Horror") < 0.1)
        #expect(share(amused, "Comedy") > 0.7 && share(scared, "Comedy") < 0.3)
    }

    @Test func whoeverLikesTwoThingsGetsBoth() {
        let first = TasteOrder.varied(taste(scares + laughs).sorted(table.titles), 40).map(\.title.genres)
        #expect(first.filter { $0.contains("Horror") }.count >= 5 && first.filter { $0.contains("Comedy") }.count >= 5)
    }

    @Test func notForMeKeepsSimilarOnesAway() {
        let with = taste(laughs + scares), without = taste(laughs + scares, not: ["tt0387564", "tt0432348", "tt1591095"])        // Saw, Saw II, Insidious
        let ghosts = table.entry(title("tt1179904").id)?.place ?? table.entry("tt5052448")!.place        // Paranormal Activity
        #expect(without.fit(ghosts) < with.fit(ghosts))
    }

    @Test func aFewSignsAreNoTaste() {
        // A film that they watched to its end, and one that they love.
        #expect(!Taste(liked: [Taste.Sign(title: title("a"), weight: 0.6)]).isKnown)
        #expect(Taste(liked: [Taste.Sign(title: title("a"), weight: 1)]).isKnown)
        // The strongest sign counts once, and nothing that they don't want counts.
        let taste = Taste(liked: [("a", 0.3), ("a", 1), ("b", 1), ("c", 0)].map { Taste.Sign(title: title($0.0), weight: $0.1) }, unwanted: [Taste.Sign(title: title("b"), weight: 1)])
        #expect(taste.liked.map(\.title.id) == ["a"] && taste.liked.first?.weight == 1)
        #expect(TasteOrder(Taste(), table: table).fit(table.entry("tt5052448")!.place) == 0)
    }

    @Test func watchingSaysLessThanLovingAndLessAfterYears() throws {
        let now = Date(timeIntervalSince1970: 1_800_000_000), year = 365 * 24 * 3600.0
        func weight(_ hours: Double, _ type: String = "movie", done: Bool = false, ago: Double = 0) -> Double? {
            Taste.weight(watched: hours * 3600, of: type, isDone: done, last: now.addingTimeInterval(-ago), now: now)
        }
        #expect(weight(0.3) == nil && weight(0.5, "series") == nil)
        let film = try #require(weight(2, done: true)), old = try #require(weight(2, done: true, ago: 5 * year))
        #expect(film < 1 && old < film && old > film * 0.55)
        let long = try #require(weight(40, "series")), short = try #require(weight(2, "series"))
        #expect(long > short)
        // Left in the middle, lately and long ago.
        #expect(weight(0.4) == 0.2 && weight(1, ago: 90 * 24 * 3600) == nil)
    }

    @Test func whatIsOnlyMarkedSaysSomethingToo() {
        let now = Date(timeIntervalSince1970: 1_800_000_000), old = Date(timeIntervalSince1970: 1_000_000_000)
        func weight(_ episodes: Int, seconds: Double = 0, whole: Bool = false) -> Double? {
            Taste.weight(watched: seconds, episodes: episodes, of: "series", isDone: whole, last: old, now: now)
        }
        #expect(weight(0) == nil && weight(1) == 0.32 && weight(10) == 0.5 && weight(80) == 0.6 && weight(0, whole: true) == 0.5)
        // The first episode, and then never again.
        #expect(weight(1, seconds: 1800) == nil)
    }

    @Test func aRowIsNotFiveTimesTheSame() {
        let parts = (0..<6).map { AlikeTitle(id: "\($0)", type: "movie", name: "Fast Cars: Part \($0)", genres: ["Action"], rating: 8) }
        let others = (0..<6).map { AlikeTitle(id: "o\($0)", type: "movie", name: "Film number\($0)", genres: ["Drama"], rating: 7.6) }
        let first = TasteOrder.varied(TasteOrder(Taste(), table: .none).sorted(parts + others), 6).map(\.title.id)
        #expect(first.filter { !$0.hasPrefix("o") }.count <= 3, "\(first)")
        #expect(TasteOrder.story("The Dark Knight Rises") == TasteOrder.story("The Dark Knight") && TasteOrder.story("Dune: Part Two") == "Dune")
        #expect(TasteOrder.story("The Lord of the Rings: The Two Towers") != TasteOrder.story("The Matrix"))
    }

    @Test func picksThatNobodyOpensRest() {
        var rest = PicksRest()
        for day in ["2026-06-01", "2026-06-02", "2026-06-02", "2026-06-03"] { rest.note(["a"], day: day) }
        #expect(!rest.isResting("a", day: "2026-06-04"))
        rest.note(["a", "b"], day: "2026-06-04")
        // Not in the middle of the day.
        #expect(!rest.isResting("a", day: "2026-06-04") && rest.isResting("a", day: "2026-06-05") && !rest.isResting("b", day: "2026-06-05"))
        #expect(rest.isResting("a", day: "2026-06-25") && !rest.isResting("a", day: "2026-06-27"))
        rest.note(["a"], day: "2026-06-27")
        #expect(!rest.isResting("a", day: "2026-06-28"))
    }
}
