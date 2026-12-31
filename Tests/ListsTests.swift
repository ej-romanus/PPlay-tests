import Foundation
import Testing
@testable import PPlay

struct TitleListTests {
    /// Shaped as MDBList's own description of its answers has it.
    private static let answer = """
        [{"id": 2236, "user_id": 5, "user_name": "snoak", "user_avatar_url": null, "user_avatar_frame": "", "name": "Lighthouse Films, Ranked", "slug": "lighthouse",
          "description": "All of them.", "mediatype": "movie", "items": 120, "movies": 120, "shows": 0, "seasons": 0, "episodes": 0, "likes": 41, "private": false,
          "dynamic": false, "liked": null, "poster": ["https://p.example/1.jpg", "/2.jpg", "http://p.example/3.jpg"]},
         {"id": "7", "user_name": null, "name": "Mixed", "description": "  ", "mediatype": "", "items": 12, "movies": null, "shows": null, "likes": null, "dynamic": true},
         {"id": 8, "user_name": "a", "name": "Only counted together", "mediatype": "show", "items": 9, "movies": null, "shows": null, "poster": {"poster": "https://p.example/8.jpg"}},
         {"id": 9, "name": "Episodes", "mediatype": "episode", "items": 60, "movies": 0, "shows": 0},
         {"id": 10, "name": "Empty", "mediatype": "movie", "items": 0},
         {"id": 11, "name": "Nobody else’s", "mediatype": "movie", "items": 4, "private": true},
         {"id": 12, "mediatype": "movie", "items": 4}, {"name": "Without a number"}, 7, null]
        """

    @Test func readsListsHoweverOddTheyAre() throws {
        let lists = try #require(TitleList.read(Data(Self.answer.utf8)))
        #expect(lists.map(\.path) == ["lists/2236", "lists/7", "lists/8"])
        #expect(lists[0].owner == "snoak" && lists[0].about == "All of them." && lists[0].size == 120 && lists[0].kinds == [.films] && lists[0].isRanked)
        #expect(lists[0].posters?.map(\.absoluteString) == ["https://p.example/1.jpg", "https://image.tmdb.org/t/p/w342/2.jpg"])
        #expect(lists[1].owner == nil && lists[1].about == nil && lists[1].size == 12 && lists[1].kinds == [.films, .series] && !lists[1].isRanked)
        #expect(lists[2].kinds == [.series] && lists[2].size == 9 && lists[2].posters?.count == 1)
        for odd in ["", "{}", "null", "<html>", #"{"error": "Invalid API key!"}"#] { #expect(TitleList.read(Data(odd.utf8)) == nil) }
        #expect(TitleList.readOne(Data(#"{"id": 3, "name": "One", "movies": 2, "shows": 30}"#.utf8))?.kinds == [.series, .films])
        #expect(TitleList.readOne(Data("[]".utf8)) == nil)
    }

    private func list(_ id: Int, _ name: String, likes: Int? = nil, count: Int? = 10) -> TitleList {
        TitleList(path: "lists/\(id)", name: name, count: count, likes: likes)
    }

    @Test func theBestFitComesFirstAndTheMostLikedOfTheSame() {
        let found = [list(1, "All about horror", likes: 900), list(2, "Horror", likes: 3), list(3, "horror!", likes: 20), list(4, "Horror movies", likes: 5, count: 80),
                     list(5, "Horror of the 80s", likes: 60), list(6, "Something else", likes: 5000), list(7, "Horror of the 90s")]
        #expect(TitleList.sorted(found, for: "horror").map(\.path) == ["lists/3", "lists/4", "lists/5", "lists/7", "lists/1", "lists/6"])
        #expect(TitleList.once(found + [list(1, "Another name")]).count == 6)
    }

    @Test func readsTitlesThatCanBeOpened() throws {
        let answer = """
            {"movies": [
              {"id": 1, "rank": 1, "title": "The Long Low Tide", "imdb_id": "tt9000002", "mediatype": "movie", "release_year": 2025, "poster": "https://p.example/a.jpg",
               "ratings": [{"source": "imdb", "value": 8.4, "votes": 5}, {"source": "letterboxd", "value": "4.2"}, {"source": "tomatoes", "value": null},
                           {"source": "metacritic", "value": 0}, {"source": "popcorn", "value": 700}, {"source": "somebody", "value": 5}, 3]},
              {"id": 2, "title": "Nobody numbered it", "imdb_id": null, "mediatype": "movie"}, {"id": 3, "title": "Oddly numbered", "imdb_id": "9", "mediatype": "movie"},
              {"id": 4, "title": null, "imdb_id": "tt9000004"}, {"title": "Only in ids", "ids": {"imdb": "tt9000005"}, "release_year": 0}, null],
             "shows": [{"title": "Kestrel Station", "imdb_id": "tt9000001", "mediatype": "show", "release_year": "2026"}, {"title": "A season", "imdb_id": "tt9000009", "mediatype": "season"}],
             "seasons": [], "pagination": {"has_more": true, "next_cursor": "abc"}}
            """
        let page = try #require(ListedTitle.read(Data(answer.utf8)))
        #expect(page.next == "abc" && page.titles.map(\.id) == ["tt9000002", "tt9000005", "tt9000001"] && page.titles.map(\.type) == ["movie", "movie", "series"])
        #expect(page.titles[0].ratings == [.imdb: 8.4, .letterboxd: 4.2] && page.titles[1].year == nil && page.titles[2].poster.release == "2026")
        #expect(ListOrder.rated(.letterboxd).note(page.titles[0]) == "4.2" && ListOrder.rated(.tomatoes).note(page.titles[0]) == nil)
        #expect(ListOrder.newest.note(page.titles[0]) == "2025" && ListOrder.own.note(page.titles[0]) == nil)
        #expect(ListedTitle.read(Data(#"[{"title": "Flat", "imdb_id": "tt9000003", "mediatype": "show"}]"#.utf8))?.titles.map(\.type) == ["series"])
        #expect(ListedTitle.read(Data(#"{"movies": [], "pagination": {"has_more": false, "next_cursor": "abc"}}"#.utf8)) == ListedTitle.Page(titles: []))
        for odd in ["", "null", "{}", #"{"error": "no"}"#, #"{"movies": 4}"#] { #expect(ListedTitle.read(Data(odd.utf8)) == nil) }
    }

    @Test func everyOrderHasAWordAtMDBList() {
        #expect(ListOrder.all(isAnime: true).filter { $0.sort == nil } == [.own])
        #expect(ListOrder.all(isAnime: true).contains(.rated(.anime)) && !ListOrder.all(isAnime: false).contains(.rated(.anime)))
        #expect(list(1, "Best anime").isAnime && !list(1, "Animated").isAnime)
    }
}

struct ListWordsTests {
    @Test(arguments: ["letterboxd top 500", "Letterboxd", "imdb top 250", "rotten tomatoes certified fresh", "top 100 horror", "best horror list", "horror list", "lists about time travel",
                      "list of heist films", "listas de terror", "liste horror", "ホラー リスト", "топ 100", "top 250"])
    func asksForAList(_ words: String) { #expect(ListWords.asks(words, year: 2026)) }

    @Test(arguments: ["top gun", "Top Gun: Maverick", "the list", "list", "schindler's list", "Schindler’s List", "the black list", "the blacklist", "the bucket list", "the hit list",
                      "top 5", "the wish list", "best in show", "a24", "criterion", "christmas films", "nolan", "", "300"])
    func isATitleOrSomethingElse(_ words: String) { #expect(!ListWords.asks(words, year: 2026)) }

    @Test func asksAgainWithoutWhatOnlySaysThatAListIsWanted() {
        #expect(ListWords.questions("a24") == ["a24"])
        #expect(ListWords.questions("Letterboxd  top 500") == ["Letterboxd top 500"])
        #expect(ListWords.questions("letterboxd list of heist films") == ["letterboxd list of heist films", "heist"])
        #expect(ListWords.questions("lists about space") == ["lists about space", "space"])
        #expect(ListWords.questions("the imdb top 250 list") == ["the imdb top 250 list", "imdb top 250"])
        #expect(ListWords.questions("list of films") == ["list of films", "films"])
        #expect(ListWords.questions("the list") == ["the list"])
    }

    @Test func tellsHowWellANameFits() {
        #expect(ListWords.fit("IMDb Top 250 Movies", "imdb top 250") == .whole)
        #expect(ListWords.fit("Christmas", "christmas films") == .whole)
        #expect(ListWords.fit("A24: Everything", "a24") == .beginning)
        #expect(ListWords.fit("Every A24 film", "a24") == .words)
        #expect(ListWords.fit("Best of Pixar", "a24") == .none)
        #expect(ListWords.fit("Films", "the films") == .whole)
    }

    @Test func knowsAnAddress() {
        guard case .list(let list) = ListWords.linked("https://www.mdblist.com/lists/Snoak/latest-horror?sort=rank") else { return #expect(Bool(false)) }
        #expect(list.path == "lists/snoak/latest-horror" && list.name == "Latest horror" && list.owner == "snoak" && list.size == nil)
        #expect(ListWords.linked("mdblist.com/lists/snoak/latest-horror/") == .list(list))
        #expect(ListWords.linked("https://letterboxd.com/dave/list/official-top-250/") == .closed("Letterboxd"))
        #expect(ListWords.linked("https://www.imdb.com/chart/top/") == .closed("IMDb"))
        #expect(ListWords.linked("https://m.imdb.com/de/list/ls012345678/") == .closed("IMDb"))
        for other in ["https://mdblist.com/lists/snoak", "https://mdblist.com/movie/tt1", "https://letterboxd.com/film/heat-1995/", "https://www.imdb.com/title/tt0113277/",
                      "https://films.example/lists/a/b", "schindler's list", "a24", "", "https://mdblist.com/lists/../user"] { #expect(ListWords.linked(other) == nil) }
    }

    @Test func leadsToLetterboxdsOwnSearch() {
        #expect(ListWords.letterboxdSearch("letterboxd list heist films")?.absoluteString == "https://letterboxd.com/search/lists/heist+films/")
        #expect(ListWords.letterboxdSearch("what/ever? é")?.absoluteString == "https://letterboxd.com/search/lists/what%2Fever%3F+%C3%A9/")
        #expect(ListWords.letterboxdSearch("Letterboxd")?.absoluteString == "https://letterboxd.com/lists/")
    }
}

struct AddonListTests {
    @Test func findsTheListsOfTheViewersOwnAddons() {
        func row(_ addon: String, _ name: String, _ type: String = "movie", _ state: LoadState = .ready) -> BoardRow {
            BoardRow(id: "\(addon)/\(name)/\(type)", name: name, type: type, addon: addon, state: state,
                     items: [Poster(id: "tt1", type: type, name: "", poster: URL(string: "https://p.example/1.jpg"), shape: .poster)])
        }
        let board = [row("Trakt", "Late heists"), row("Stremboxd", "Top 250", "movie", .waiting), row("Trakt", "Heist"), row("Trakt", "Heist", "series"), row("Trakt", "Heist again", "movie", .failed)]
        let heists = AddonList.fitting("heist films", in: board)
        #expect(heists.map(\.id) == ["Trakt/Heist/movie", "Trakt/Heist/series", "Trakt/Late heists/movie"] && heists[0].posters.count == 1 && heists[0].name != heists[1].name)
        #expect(AddonList.fitting("stremboxd top 250", in: board).map(\.id) == ["Stremboxd/Top 250/movie"])
        #expect(AddonList.fitting("tide", in: board).isEmpty)
    }
}

/// Answers like MDBList, and notes what it was asked.
private actor Asked {
    private(set) var questions: [String] = []
    private let answers: [(part: String, status: Int, answer: String)]

    init(_ answers: [(part: String, status: Int, answer: String)]) { self.answers = answers }

    func answer(_ address: URL) -> (Int, Data) {
        let address = address.absoluteString.replacingOccurrences(of: "https://api.mdblist.com/", with: "")
        questions.append(address)
        let found = answers.first { address.contains($0.part) }
        return (found?.status ?? 404, Data((found?.answer ?? "").utf8))
    }

    nonisolated func base(key: String? = "k") -> MDBList {
        MDBList(folder: FileManager.default.temporaryDirectory.appending(path: "ListsTests-\(UUID().uuidString)"), key: { key }, fetch: { address in
            let (status, answer) = await self.answer(address)
            return (status, answer, { _ in nil })
        })
    }
}

@MainActor
struct ListReaderTests {
    private static func page(_ ids: ClosedRange<Int>, next: String? = nil, type: String = "movie") -> String {
        let entries = ids.map { "{\"title\": \"Title \($0)\", \"imdb_id\": \"tt900\($0)\", \"mediatype\": \"\(type)\"}" }.joined(separator: ",")
        return "{\"\(type)s\": [\(entries)], \"pagination\": {\"next_cursor\": \(next.map { "\"\($0)\"" } ?? "null")}}"
    }

    @Test func goesOnFromPageToPage() async {
        // The second page has nothing that can be opened, and the third begins with one that was there before.
        let asked = Asked([("cursor=b", 200, #"{"movies": [{"title": "Unnumbered"}], "pagination": {"next_cursor": "c"}}"#), ("cursor=c", 200, Self.page(3...5)),
                           ("lists/1/items", 200, Self.page(1...3, next: "b"))])
        let reader = ListReader(base: asked.base()), wish = ListReader.Wish(path: "lists/1", kind: .films, order: .rated(.letterboxd))
        await reader.open(wish)
        #expect(reader.state == .showing && reader.titles.count == 3 && reader.hasMore)
        await reader.more()
        #expect(reader.titles.map(\.name) == ["Title 1", "Title 2", "Title 3", "Title 4", "Title 5"] && !reader.hasMore)
        await reader.more()
        await reader.open(wish)
        let questions = await asked.questions
        #expect(questions.count == 3)
        #expect(questions.first?.hasPrefix("lists/1/items?limit=100&mediatype=movie&append_to_response=poster%2Cratings_all&sort=letterrating&order=asc") == true)
    }

    @Test func saysWhyThereIsNothing() async {
        let wish = ListReader.Wish(path: "lists/1", kind: .series)
        func state(_ status: Int, _ answer: String, key: String? = "k") async -> ListReader.State {
            let reader = ListReader(base: Asked([("lists/1/items", status, answer)]).base(key: key))
            await reader.open(wish)
            return reader.state
        }
        #expect(await state(200, Self.page(1...2)) == .empty)
        #expect(await state(200, "<html>") == .failed(.unreachable))
        #expect(await state(403, "") == .failed(.refused))
        #expect(await state(429, "") == .failed(.usedUp))
        #expect(await state(200, Self.page(1...2, type: "show"), key: nil) == .failed(.noKey))
        #expect(await state(200, Self.page(1...2, type: "show")) == .showing)
    }

    @Test func whatIsThereStaysWhenTheNextPageDoesNotCome() async {
        let reader = ListReader(base: Asked([("cursor=b", 500, ""), ("lists/1/items", 200, Self.page(1...3, next: "b"))]).base())
        await reader.open(ListReader.Wish(path: "lists/1", kind: .films))
        await reader.more()
        #expect(reader.state == .showing && reader.titles.count == 3 && reader.isStuck && reader.hasMore)
    }

    @Test func looksForAListTwiceAtMost() async throws {
        let one = #"[{"id": 1, "name": "Heist", "items": 5, "mediatype": "movie"}]"#
        let asked = Asked([("query=heist&", 200, one), ("lists/search", 200, "[]")])
        #expect(try await ListFinder(base: asked.base()).lists("list of heist films").map(\.name) == ["Heist"])
        #expect(await asked.questions.count == 2)
        #expect(try await ListFinder(base: asked.base()).lists("nothing at all").isEmpty)
        await #expect(throws: MDBList.Failure.refused) { try await ListFinder(base: Asked([("lists/search", 401, "")]).base()).lists("heist") }
    }

    @Test func popularListsTakeTurns() async {
        func lists(_ ids: ClosedRange<Int>) -> String { "[" + ids.map { "{\"id\": \($0), \"name\": \"List \($0)\", \"items\": 5}" }.joined(separator: ",") + "]" }
        let asked = Asked([("lists/top", 200, lists(1...3)), ("lists/curated", 200, lists(3...9))])
        #expect(await ListFinder(base: asked.base()).popular(6).map(\.name) == ["List 1", "List 3", "List 2", "List 4", "List 5", "List 6"])
        #expect(await ListFinder(base: Asked([("lists/curated", 200, lists(1...2))]).base()).popular().count == 2)
    }
}

@MainActor
struct KeptListsTests {
    private func store() throws -> UserDefaults { try #require(UserDefaults(suiteName: "KeptListsTests-\(UUID().uuidString)")) }

    @Test func keepsTheNewestThirty() throws {
        let defaults = try store(), kept = KeptLists(defaults: defaults)
        for number in 1...32 { kept.toggle(TitleList(path: "lists/\(number)", name: "List \(number)")) }
        #expect(kept.lists.count == 30 && kept.lists.first?.name == "List 32")
        kept.toggle(TitleList(path: "lists/32", name: "Another name by now"))
        #expect(!kept.holds(TitleList(path: "lists/32", name: "")) && KeptLists(defaults: defaults).lists == kept.lists)
    }

    @Test func surviveAnUpdate() throws {
        let defaults = try store()
        defaults.set(Data(#"[{"path": "lists/1", "name": "Old", "posters": 7, "new": true}, {"path": "lists/2"}, {"name": "Nowhere"}]"#.utf8), forKey: KeptLists.key)
        #expect(KeptLists(defaults: defaults).lists.map(\.path) == ["lists/1", "lists/2"])
    }
}
