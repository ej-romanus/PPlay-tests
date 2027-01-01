import Foundation
import Testing
@testable import PPlay

private func title(_ id: String, type: String = "movie", _ genres: [String] = ["Drama"], year: String = "2015", country: String? = nil, about: String? = nil,
                   rating: Double? = 7, minutes: Int? = nil, awards: String? = nil, trend: Int? = nil) -> AlikeTitle {
    AlikeTitle(id: id, type: type, name: id, release: year, genres: genres, country: country, about: about, rating: rating, minutes: minutes, awards: awards,
               trend: trend)
}

struct HomeIdeaTests {
    private let none = TasteOrder(Taste(), table: .none)

    @Test func takesWhatFitsAllOfItsRules() {
        let retro = HomeIdea(id: "", name: "", genres: ["Comedy"], years: 1980...1999, countries: ["France", "Spain"], longest: 90)
        #expect(retro.takes(title("a", ["Drama", "Comedy"], year: "1999–2003", country: "Spain", minutes: 90), usualTrend: 0))
        #expect(!retro.takes(title("a", ["Drama"], year: "1999", country: "Spain", minutes: 90), usualTrend: 0))
        #expect(!retro.takes(title("a", ["Comedy"], year: "2000", country: "Spain", minutes: 90), usualTrend: 0))
        #expect(!retro.takes(title("a", ["Comedy"], year: "1999", country: "Italy", minutes: 90), usualTrend: 0))
        #expect(!retro.takes(title("a", ["Comedy"], year: "1999", country: "Spain", minutes: 91), usualTrend: 0))
        // What nobody knows doesn't fit.
        #expect(!retro.takes(title("a", ["Comedy"], year: "1999", minutes: 90), usualTrend: 0))
        #expect(!retro.takes(title("a", ["Comedy"], year: "1999", country: "Spain"), usualTrend: 0))
    }

    @Test func aNominationIsNoPrize() {
        #expect(title("a", awards: "Won 6 Oscars. 177 wins & 299 nominations total").hasWon("Oscar"))
        #expect(title("a", awards: "Won 1 Primetime Emmy. 3 wins total").hasWon("Emmy"))
        #expect(!title("a", awards: "Nominated for 1 Oscar. 71 wins & 132 nominations total").hasWon("Oscar"))
        #expect(!title("a", awards: "Won 1 BAFTA Award. Nominated for 2 Oscars").hasWon("Oscar"))
        #expect(!title("a").hasWon("Oscar"))
        #expect(title("a", awards: "Nominated for 1 Oscar. 71 wins & 132 nominations total").wins == 71)
        #expect(title("a", awards: "1 win total").wins == 1)
    }

    @Test func gemsAreGoodButNotFamous() {
        let gems = HomeIdea(id: "", name: "", rating: 7.5, isHidden: true)
        #expect(gems.takes(title("a", rating: 7.9, trend: 3), usualTrend: 10))
        #expect(!gems.takes(title("a", rating: 9.1, trend: 3), usualTrend: 10))
        #expect(!gems.takes(title("a", rating: 7.9, trend: 300), usualTrend: 10))
        #expect(!gems.takes(title("a", rating: 7.9, awards: "Won 2 Oscars. 90 wins total", trend: 3), usualTrend: 10))
    }

    @Test(arguments: [("Two dogs run a bank.", true), ("A dogma is questioned.", false), ("A road trip goes wrong.", true), ("The road, a trip.", false),
                      ("Astronauts wait.", true), ("A concert", true)])
    func findsWordsAndNotPartsOfOthers(story: String, isThere: Bool) {
        #expect(title("a", about: story).speaks(of: ["dog", "road trip", "astronaut", "concert"]) == isThere)
    }

    @Test func theSameDayHasTheSameRows() {
        let ids = { (day: String) in HomePlan.ideas(only: nil, watching: [], taste: none, day: day).map(\.id) }
        #expect(ids("2026-06-01") == ids("2026-06-01"))
        #expect(ids("2026-06-01") != ids("2026-06-02"))
        #expect(Set(ids("2026-06-01")).count == ids("2026-06-01").count)
        #expect(ids("2026-06-01").count > 1000)
        #expect(ids("2026-12-26").contains("christmas") && !ids("2026-06-01").contains("christmas"))
    }

    @Test func lovedFilmsTakeTurnsWithWatchedOnes() {
        let loved = (0..<80).map { title("l\($0)") }
        let ideas = HomePlan.ideas(only: nil, watching: [title("w0"), title("w1"), title("l3")], loved: loved, taste: none, day: "2026-06-01")
        let likes = ideas.filter { if case .like = $0.way { true } else { false } }.map { $0.id.prefix { $0 != "/" } }
        #expect(likes.prefix(6) == ["like", "loved", "like", "loved", "like", "loved"])
        #expect(likes.count == 23)
        // The one that is being watched is there once.
        #expect(ideas.filter { $0.id.hasSuffix("/l3") }.map(\.id) == ["like/l3"])
        #expect(!HomePlan.ideas(only: "series", watching: [], loved: loved, taste: none, day: "2026-06-01").contains { $0.id.hasPrefix("loved") })
    }

    @Test func filmsAloneHaveNoSeries() {
        for (only, other) in [("movie", "series"), ("series", "movie")] {
            let ideas = HomePlan.ideas(only: only, watching: [title("f"), title("s", type: "series")], taste: none, day: "2026-12-26")
            #expect(ideas.flatMap(\.pages).allSatisfy { $0.type == only })
            #expect(ideas.contains { $0.id == "like/" + (only == "movie" ? "f" : "s") } && !ideas.contains { $0.id == "like/" + (only == "movie" ? "s" : "f") })
            #expect(!HomePlan.further(0, only: only).contains { $0.id.contains("/\(other)/") })
        }
    }
}

/// Stands in for the add-on with the lists: thirty titles on each of the first four pages of a genre, and nothing after that.
private final class Shelves: @unchecked Sendable {
    private let lock = NSLock()
    private var _isDown = false
    private var _asked = 0

    var isDown: Bool { get { lock.withLock { _isDown } } set { lock.withLock { _isDown = newValue } } }
    var asked: Int { lock.withLock { _asked } }

    func answer(_ address: URL) throws -> (status: Int, answer: Data) {
        let isDown = lock.withLock { _asked += 1; return _isDown }
        if isDown { throw URLError(.notConnectedToInternet) }
        guard let found = address.absoluteString.firstMatch(of: #/catalog/(\w+)/top/genre=([\w-]+?)(?:&skip=(\d+))?\.json/#) else { return (404, Data()) }
        let page = (found.3.flatMap { Int($0) } ?? 0) / 50
        let titles: [[String: Any]] = page > 3 ? [] : (0..<30).map { place in
            let id = "tt\(found.1)\(found.2)\(page)\(place)"
            return ["id": id, "type": String(found.1), "name": id, "poster": "https://pictures.example/\(id).jpg", "releaseInfo": "\(1960 + place * 2)",
                    "background": "https://pictures.example/\(id)-wide.jpg", "logo": "https://pictures.example/\(id).png",
                    "genres": [String(found.2)], "imdbRating": "8.9", "popularities": ["trakt": place]]
        }
        return (200, try JSONSerialization.data(withJSONObject: ["metas": titles]))
    }
}

struct RowMakerTests {
    private let shelves = Shelves()
    private var table = TasteTable.none
    private var chart: [AlikeTitle] = []

    private func maker(only: String? = nil) -> RowMaker {
        let folder = URL.temporaryDirectory.appending(path: "rows-\(UUID().uuidString)", directoryHint: .isDirectory), fetch: PublicList.Fetch = { [shelves] in try shelves.answer($0) }
        let lists = PopularLists(folder: folder, fetch: fetch)
        return RowMaker(only: only, day: "2026-06-01", lists: lists, alike: AlikeLibrary(folder: folder, lists: lists, fetch: fetch), taste: { [table] in TasteOrder(Taste(), table: table) },
                        chart: { [chart] in chart })
    }

    @Test func makesAFewAtATimeWithTheMostWatchedFirst() async {
        let answer = await maker().next(5, seen: SeenTitles())
        #expect(answer.rows.count == 5 && !answer.hasFailed && !answer.isOver)
        #expect(answer.rows.first?.name == "Good places to start" && answer.rows.dropFirst().first?.name == "Trending now")
        let watched = answer.rows[1].items.compactMap(\.release).compactMap(Int.init)
        #expect(watched.prefix(8).reduce(0, +) > watched.suffix(8).reduce(0, +))
        // Only what these need was asked for, not every list there is.
        #expect(shelves.asked < 40)
    }

    @Test func someRowsHaveWideArtwork() async throws {
        let rows = await maker(only: "movie").next(12, seen: SeenTitles()).rows
        #expect(rows.first?.isWide == false)
        let wide = rows.indices.filter { rows[$0].isWide }
        #expect(wide.first == 1 && zip(wide, wide.dropFirst()).allSatisfy { $1 - $0 == 4 }, "\(wide)")
        let title = try #require(rows[1].items.first)
        #expect(title.background?.lastPathComponent == "\(title.id)-wide.jpg" && title.logo != nil)
        #expect(TitleRef(title).background == title.background)
    }

    @Test func leavesOutWhatTheViewerHasSeen() async throws {
        let first = try #require(await maker().next(1, seen: SeenTitles()).rows.first), seen = Set(first.items.prefix(3).map(\.id))
        let again = try #require(await maker().next(1, seen: SeenTitles(ids: seen)).rows.first)
        #expect(seen.isDisjoint(with: again.items.map(\.id)))
    }

    @Test func goesOnUntilTheListsEnd() async {
        let maker = maker(only: "movie")
        var rows: [RowMaker.Row] = [], isOver = false
        while !isOver, rows.count < 3000 {
            let answer = await maker.next(20, seen: SeenTitles())
            rows += answer.rows
            isOver = answer.isOver
            if answer.hasFailed { break }
        }
        #expect(isOver)
        #expect(rows.count > 60)
        #expect(Set(rows.map(\.id)).count == rows.count && Set(rows.map(\.name)).count == rows.count)
        #expect(rows.allSatisfy { $0.items.count >= 5 && Set($0.items.map(\.id)).count == $0.items.count })
        #expect(rows.last?.name.hasPrefix("More ") == true)
    }

    @Test func waitsWhenTheListsDontAnswer() async {
        let maker = maker()
        shelves.isDown = true
        let nothing = await maker.next(5, seen: SeenTitles())
        #expect(nothing.rows.isEmpty && nothing.hasFailed && !nothing.isOver)
        shelves.isDown = false
        #expect(await maker.next(5, seen: SeenTitles()).rows.count == 5)
    }
}

@MainActor struct EndlessRowsTests {
    private func wait(_ rows: EndlessRows, for count: Int) async throws {
        for _ in 0..<200 where rows.rows.count < count { try await Task.sleep(for: .milliseconds(10)) }
        #expect(rows.rows.count == count)
    }

    @Test func moreComeNearTheEndAndTheyStartAgainTheNextDay() async throws {
        let shelves = Shelves(), folder = URL.temporaryDirectory.appending(path: "rows-\(UUID().uuidString)", directoryHint: .isDirectory)
        let lists = PopularLists(folder: folder, fetch: { try shelves.answer($0) })
        let rows = EndlessRows(only: nil) { _, viewer in
            RowMaker(only: nil, watching: viewer.watching, day: viewer.day, lists: lists, alike: AlikeLibrary(folder: folder, lists: lists, fetch: { try shelves.answer($0) }))
        }
        var viewer = EndlessRows.Viewer(owner: "a", watching: [], day: "2026-06-01")
        rows.open(for: viewer, seen: SeenTitles())
        try await wait(rows, for: 5)
        rows.reached(rows.rows[0], seen: SeenTitles())        // far from the end
        try await Task.sleep(for: .milliseconds(50))
        #expect(rows.rows.count == 5)
        rows.reached(rows.rows[3], seen: SeenTitles())
        try await wait(rows, for: 10)
        // The same page again, a moment later.
        rows.open(for: viewer, seen: SeenTitles())
        #expect(rows.rows.count == 10)
        viewer.day = "2026-06-02"
        rows.open(for: viewer, seen: SeenTitles())
        #expect(rows.rows.isEmpty)
        try await wait(rows, for: 5)
        // Letterboxd's answer came after the first rows did.
        viewer.loved = [title("ttmovieDrama00", rating: 8)]
        rows.open(for: viewer, seen: SeenTitles())
        #expect(rows.rows.isEmpty)
        try await wait(rows, for: 5)
    }

    @Test func whatIsLovedGetsARowBelowWhatWasSeen() async throws {
        let shelves = Shelves(), folder = URL.temporaryDirectory.appending(path: "rows-\(UUID().uuidString)", directoryHint: .isDirectory)
        let lists = PopularLists(folder: folder, fetch: { try shelves.answer($0) })
        let rows = EndlessRows(only: nil) { _, viewer in
            RowMaker(only: nil, loved: viewer.own, day: viewer.day, lists: lists, alike: AlikeLibrary(folder: folder, lists: lists, fetch: { try shelves.answer($0) }))
        }
        var viewer = EndlessRows.Viewer(owner: "a", watching: [], day: "2026-06-01")
        rows.open(for: viewer, seen: SeenTitles())
        try await wait(rows, for: 5)
        rows.reached(rows.rows[1], seen: SeenTitles())
        try await wait(rows, for: 10)
        let before = rows.rows.map(\.id), film = title("ttmovieDrama00"), id = HomeIdea.loved(film).id
        #expect(await rows.love(film, seen: SeenTitles()))
        let after: [String] = Array(before.prefix(2)) + [id] + Array(before.dropFirst(2))
        #expect(rows.rows.map(\.id) == after)
        #expect(rows.rows[2].items.contains { $0.id == film.id } == false)
        // Neither a second time nor for the thumb itself do the rows start again.
        #expect(await rows.love(film, seen: SeenTitles()))
        viewer.own = [film]
        rows.open(for: viewer, seen: SeenTitles())
        #expect(rows.rows.count == 11)
        // Taken back before it was seen.
        rows.forget(film.id)
        #expect(rows.rows.map(\.id) == before)
        // Taken back while it was made.
        #expect(await rows.love(film, seen: SeenTitles()) { false } == false)
        #expect(rows.rows.map(\.id) == before)
        // Without a connection and without lists there is none, and nothing says that there is.
        #expect(await rows.love(title("x", ["No such genre"]), seen: SeenTitles()) == false)
        #expect(rows.rows.count == 10)
    }
}

/// With the real table, as in the app.
struct TastefulRowsTests {
    private func rows(liking ids: [String], _ count: Int = 40, only: String? = nil, seen: Set<String> = [], day: String = "2026-06-01") async -> [RowMaker.Row] {
        let shelves = Shelves(), folder = URL.temporaryDirectory.appending(path: "rows-\(UUID().uuidString)", directoryHint: .isDirectory), fetch: PublicList.Fetch = { try shelves.answer($0) }
        let lists = PopularLists(folder: folder, fetch: fetch), table = TasteTable.shared, known = Dictionary(uniqueKeysWithValues: table.titles.map { ($0.id, $0) })
        let taste = TasteOrder(Taste(liked: ids.compactMap { known[$0] }.map { Taste.Sign(title: $0, weight: 1) }), table: table)
        let maker = RowMaker(only: only, day: day, lists: lists, alike: AlikeLibrary(folder: folder, lists: lists, table: table, fetch: fetch), taste: { taste },
                             chart: { table.titles.suffix(30) })
        return await maker.next(count, seen: SeenTitles(ids: seen)).rows
    }

    private let space = ["tt0816692", "tt1375666", "tt1856101", "tt0133093", "tt3659388", "tt0475784", "tt5753856"]        // Interstellar, Inception, Blade Runner 2049 ...

    @Test func theBestForTheViewerComesFirst() async throws {
        let rows = await rows(liking: space, seen: Set(space)), first = try #require(rows.first)
        #expect(first.name == "Top picks for you" && first.items.count >= 20)
        #expect(Set(space).isDisjoint(with: rows.flatMap(\.items).map(\.id)))
        #expect(first.items.contains { $0.type == "series" } && first.items.contains { $0.type == "movie" })
        #expect(first.items.filter { $0.genres.contains("Sci-Fi") || $0.genres.contains("Mystery") }.count >= 10, "\(first.items.map(\.name))")
        let moods = rows.filter { $0.id.hasPrefix("mood/") }.map(\.id)
        #expect(moods.count >= 12, "\(rows.map(\.name))")
        let fitting: Set = ["mood/cerebralscifi", "mood/space", "mood/aibots", "mood/puzzles", "mood/twists", "mood/dystopia", "mood/timetravel", "mood/mysterybox", "mood/beauty"]
        #expect(moods.prefix(8).filter(fitting.contains).count >= 4, "\(moods)")
    }

    @Test func nothingComesTwiceAmongTheFirstRows() async {
        let rows = await rows(liking: space, 12).filter { !$0.id.hasPrefix("like") && !$0.id.hasPrefix("person") }
        let ids = rows.flatMap(\.items).map(\.id)
        #expect(Set(ids).count == ids.count)
    }

    @Test func seriesAloneHaveOnlySeries() async {
        let rows = await rows(liking: space, 15, only: "series")
        #expect(rows.flatMap(\.items).allSatisfy { $0.type == "series" })
    }

    @Test func anotherDayHasOthers() async {
        let one = await rows(liking: space, 10), two = await rows(liking: space, 10, day: "2026-06-02")
        #expect(one.map(\.id) != two.map(\.id) && one.first?.items.map(\.id) != two.first?.items.map(\.id))
    }
}
