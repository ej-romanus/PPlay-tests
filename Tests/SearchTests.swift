import Foundation
import Testing
@testable import PPlay

private func poster(_ id: String, _ genres: [String] = [], type: String = "movie") -> Poster {
    Poster(id: id, type: type, name: id, poster: URL(string: "https://pictures.example/\(id).jpg"), shape: .poster, genres: genres)
}

struct TypedTests {
    @Test func tellsWordsFromLinks() {
        #expect(Typed("  ") == .nothing)
        #expect(Typed(" night  shift ") == .words("night shift"))
        #expect(Typed("Se7en.part") == .words("Se7en.part"))
        #expect(Typed("https://films.example/a.mkv") == .link(isMagnet: false))
        #expect(Typed("magnet:?xt=urn:btih:\(String(repeating: "a", count: 40))") == .link(isMagnet: true))
    }

    @Test(arguments: ["https://", "magnet:?dn=Film"]) func saysThatALinkIsBad(_ text: String) {
        guard case .badLink(let why) = Typed(text) else { return #expect(Bool(false)) }
        #expect(!why.isEmpty)
    }
}

struct RecentSearchesTests {
    private func store() throws -> UserDefaults { try #require(UserDefaults(suiteName: "SearchTests-\(UUID().uuidString)")) }

    @Test func keepsTheLastEight() throws {
        let defaults = try store(), recents = RecentSearches(defaults: defaults)
        for number in 1...10 { recents.add("\(number)") }
        #expect(recents.texts == ["10", "9", "8", "7", "6", "5", "4", "3"])
        #expect(RecentSearches(defaults: defaults).texts == recents.texts)
        recents.remove("9")
        #expect(RecentSearches(defaults: defaults).texts.count == 7)
    }

    @Test func movesTheSameOneToTheTop() throws {
        let recents = RecentSearches(defaults: try store())
        ["tide", "motel", "Tide", ""].forEach(recents.add)
        #expect(recents.texts == ["Tide", "motel"])
    }
}

struct SearchShownTests {
    private func row(_ addon: String, _ type: String, _ state: LoadState, _ items: [Poster] = [], id: String = "a") -> BoardRow {
        BoardRow(id: addon + type + id, name: "Popular", type: type, addon: addon, state: state, items: items)
    }

    private func shown(_ state: LoadState, _ rows: BoardRow...) -> SearchShown { SearchShown(Search(text: "st", state: state, rows: rows)) }

    @Test func hasOneGroupForEachAddonAndKind() {
        let shown = shown(.ready, row("One", "movie", .ready, [poster("a"), poster("b")]),
                          row("One", "series", .ready, [poster("c", type: "series")]),
                          row("One", "movie", .ready, [poster("b"), poster("d")], id: "b"), row("Two", "movie", .loading))
        #expect(shown.groups.map(\.name) == ["Films from One", "Series", "Films from Two"])
        #expect(shown.groups[0].items.map(\.id) == ["a", "b", "d"])
        #expect(!shown.isDone && shown.lack == nil && shown.spoken == "4 results")
    }

    @Test func leavesOutWhoFailed() {
        let shown = shown(.ready, row("One", "movie", .ready, [poster("a")]), row("Two", "movie", .failed))
        #expect(shown.groups.map(\.name) == ["Films"])
        #expect(shown.isDone && shown.spoken == "1 result")
    }

    @Test func aFewResultsShareOneRow() {
        let film = row("One", "movie", .ready, [poster("a")]), series = row("One", "series", .ready, [poster("b", type: "series")])
        #expect(shown(.ready, film, series).few?.map(\.id) == ["a", "b"])
        #expect(shown(.ready, film).few == nil, "that is one row already")
        #expect(shown(.ready, film, series, row("Two", "movie", .loading)).few == nil, "more may come")
        #expect(shown(.ready, film, row("One", "series", .ready, (1...6).map { poster("\($0)", type: "series") })).few == nil)
    }

    @Test func saysWhyThereIsNothing() {
        #expect(shown(.empty).lack == .nothingFound)
        #expect(shown(.failed, row("One", "movie", .failed)).lack == .failed)
        #expect(shown(.loading, row("One", "movie", .failed), row("Two", "movie", .waiting)).lack == nil)
    }
}

struct SearchFitTests {
    private func fit(_ name: String, _ typed: String) -> SearchName.Fit? { SearchName(name).fit(SearchName(typed)) }

    @Test func aNameFitsHoweverItIsTyped() {
        #expect(fit("The Office", "office") == .whole && fit("Office", "the office") == .whole)
        #expect(fit("WALL·E", "walle") == .whole && fit("Amélie", "amelie") == .whole)
        #expect(fit("The King’s Speech", "kings speech") == .whole)
        #expect(fit("Spider-Man: No Way Home", "spiderman") == .beginning)
        #expect(fit("Mad Max: Fury Road", "fury") == .words && fit("Mad Max: Fury Road", "road max") == .words)
        #expect(fit("Mad Max: Fury Road", "axe") == nil && fit("Mad Max", "") == nil)
        #expect(fit("The", "the") == .whole)
        #expect(fit("千と千尋の神隠し", "千と") == .beginning)
    }

    private func group(_ type: String, _ names: [String]) -> BoardRow {
        let items = names.map { Poster(id: $0 + type, type: type, name: $0, poster: nil, shape: .poster, release: "2008–2013") }
        return BoardRow(id: type, name: "Popular", type: type, addon: "One", state: items.isEmpty ? .empty : .ready, items: items)
    }

    private func best(_ words: String, _ rows: BoardRow...) -> [Poster] {
        SearchShown(Search(text: words, state: .ready, rows: rows)).best(for: words)
    }

    @Test func theBestOnesOfAllGroupsComeFirst() {
        let films = group("movie", ["The Night Shift", "Night", "Someone Else"]), series = group("series", ["Night Shift", "Late Night"])
        #expect(best("night", films, series).map(\.name) == ["Night", "The Night Shift", "Night Shift", "Late Night"])
        #expect(best("night", films, series).last?.kindAndYears == "Series, 2008–2013")
        // One group holds them all, and an actor is in no name.
        #expect(best("night", films, group("series", [])).isEmpty)
        #expect(best("some actor", films, series).isEmpty)
    }

    @Test func theViewersOwnComeInTheirOrder() {
        func kept(_ name: String) -> KeptTitle { KeptTitle(id: name, type: "movie", name: name, shape: .poster, progress: 0, watched: false, newEpisodes: 0) }
        let known = KnownTitles(["Tidewater", "High Tide", "Tide", "Motel"].map(kept) + (0..<20).map { kept("Station \($0)") })
        #expect(known.fitting("tide").map(\.name) == ["Tide", "Tidewater", "High Tide"])
        #expect(known.fitting("station").count == KnownTitles.most)
        #expect(known.fitting("t").isEmpty && known.fitting("  ").isEmpty)
    }
}

struct DiscoverShownTests {
    private func choice(_ id: String, _ name: String, addon: String? = nil, selected: Bool = false) -> Discover.Choice {
        Discover.Choice(id: id, name: name, addon: addon, selected: selected)
    }

    private func discover(_ state: LoadState = .ready, items: [Poster] = []) -> Discover {
        let options = [choice("g", "", selected: true), choice("g1", "Horror"), choice("g2", "Western")]
        let genres = Discover.Filter(name: "genre", options: options)
        return Discover(types: [choice("m", "movie", selected: true), choice("s", "series")],
                        catalogues: [choice("p", "Popular", addon: "One", selected: true), choice("q", "Popular", addon: "Two"),
                                     choice("n", "New", addon: "Two")],
                        filters: [genres], state: state, items: items, hasMore: false)
    }

    @Test func namesWhatIsOpen() {
        let discover = discover()
        #expect(discover.name == "Popular films")
        #expect(discover.catalogues.map(discover.name(of:)) == ["Popular, One", "Popular, Two", "New"])
        #expect(discover.genres.map(\.id) == ["g1", "g2"])
        let filter = discover.filters[0]
        #expect(filter.name(of: filter.options[0]) == "Any genre" && filter.name(of: nil) == "Any genre")
        #expect(filter.name(of: filter.options[1]) == "Horror")
    }

    @Test func knowsHowItStands() {
        #expect(discover(.loading).standing == .loading)
        #expect(discover(.loading, items: [poster("a")]).standing == .showing)
        #expect(discover(.failed).standing == .failed)
        #expect(discover(.empty).standing == .empty)
    }

    @Test func remembersTheWayToAChoice() {
        var discover = discover()
        #expect(discover.trail(to: "s", after: ["row"]) == ["s"])
        #expect(discover.trail(to: "n", after: ["row"]) == ["m", "n"])
        #expect(discover.trail(to: "g1", after: ["row"]) == ["m", "p", "g1"])
        #expect(discover.trail(to: "g2", after: ["m", "p", "g1"]) == ["m", "p", "g2"])
        discover.filters.append(Discover.Filter(name: "year", options: [choice("y", "2024")]))
        #expect(discover.trail(to: "y", after: ["m", "p", "g1"]) == ["m", "p", "g1", "y"])
    }

    /// - Parameter known: which choices the core knows after which one, with "" for the first list and "-" for none.
    @MainActor private func follow(_ trail: [String], _ known: [String: [String]]) async -> [String] {
        var opened: [String] = [], now = "-"
        await DiscoverTrail.follow(trail) { choice in
            guard let choice else {
                (now, opened) = ("", opened + [""])
                return true
            }
            guard known[now]?.contains(choice) == true else { return false }
            (now, opened) = (choice, opened + [choice])
            return true
        }
        return opened
    }

    @Test func findsTheWayBackToAChoice() async {
        let known = ["-": ["m", "s", "row"], "": ["m", "s", "p", "g1"], "s": ["q"], "q": ["g2"], "row": ["m"]]
        #expect(await follow([], known) == [""])
        #expect(await follow(["row"], known) == ["row"])
        #expect(await follow(["s", "q", "g2"], known) == ["s", "q", "g2"])
        // From a genre on the search page, which belongs to the first list.
        #expect(await follow(["g1"], known) == ["", "g1"])
        #expect(await follow(["gone"], known) == [""])
    }

    @Test func leavesOutWhatCameBefore() {
        #expect([poster("a"), poster("b"), poster("a"), poster("a", type: "series")].unique.map(\.type) == ["movie", "movie", "series"])
    }

    @Test func givesEachGenreAPictureOfItsOwn() {
        let wide = URL(string: "https://pictures.example/wide.jpg")
        let about = About(id: "a", type: "movie", state: .ready, background: wide, genres: ["horror"], inLibrary: false)
        let genres = ["Horror", "Western", "Comedy"]
        let first = GenrePicture.add(to: [:], for: genres, about: [about], posters: [poster("b", ["Western", "Comedy"])])
        #expect(first["Horror"]?.address == wide && first["Horror"]?.isWide == true)
        #expect(first["Western"]?.isWide == false && first["Comedy"] == nil)
        // One that has a picture keeps it.
        let next = GenrePicture.add(to: first, for: genres, about: [], posters: [poster("c", ["Western"]), poster("d", ["Comedy"])])
        #expect(next["Horror"] == first["Horror"] && next["Western"] == first["Western"] && next["Comedy"] != nil)
    }
}

struct WishedTests {
    private func film(_ text: String) -> HomeIdea? { Wished(text, year: 2026)?.ideas.first { $0.id == "described/movie" } }
    private func series(_ text: String) -> HomeIdea? { Wished(text, year: 2026)?.ideas.first { $0.id == "described/series" } }

    @Test func understandsWhatPeopleWrite() throws {
        let korean = try #require(series("Funny Korean series from the 90's"))
        #expect(korean.genres == ["Comedy"] && korean.countries == ["South Korea"] && korean.years == 1990...1999)
        #expect(film("Funny Korean series from the 90's") == nil)
        let short = try #require(film("sci-fi movies under 2 hours"))
        #expect(short.genres == ["Sci-Fi"] && short.longest == 120)
        let old = try #require(film("best westerns before 1970"))
        #expect(old.genres == ["Western"] && old.years == 1900...1969 && old.rating == 7.5 && old.order == .rating)
        #expect(film("show me something scary")?.genres == ["Horror"])
        #expect(film("films about time travel")?.words.contains("time loop") == true)
        #expect(film("zombie movies with a heist")?.alsoWords.count == 1)
        #expect(series("anime")?.countries == ["Japan"])
        #expect(film("hidden gems")?.isHidden == true)
        #expect(film("Oscar-winning dramas")?.prize == "Oscar" && series("award winning series")?.prize == "Emmy")
        #expect(film("new horror films")?.years == 2025...2026)
        #expect(film("reality tv") == nil && series("reality tv")?.genres == ["Reality-TV"])
        #expect(film("films from new zealand") == nil)
    }

    @Test(arguments: ["Fargo", "Tom Hanks", "1917", "2012", "The Best", "Series", "movies", "Good Night", "The Lego Movie", "Under 90", "Before Sunrise", "Like", "", "Show"])
    func leavesNamesAlone(text: String) { #expect(Wished(text, year: 2026) == nil) }

    @Test func knowsWhatCouldBeAName() {
        #expect(Wished("Scary Movie", year: 2026)?.isSure == false)
        #expect(Wished("The Good Doctor", year: 2026)?.isSure == false)
        #expect(Wished("scary movies", year: 2026)?.isSure == true)
        #expect(Wished("80s horror", year: 2026)?.isSure == true)
    }

    @Test func understandsLikeness() {
        let one = Wished("films like The Long Tide", year: 2026), other = Wished("something similar to Heat", year: 2026)
        #expect(one?.like == "the long tide" && one?.likeType == "movie")
        #expect(other?.like == "heat" && other?.likeType == nil)
        #expect(Wished("Some Like It Hot", year: 2026) == nil && Wished("Like Water for Chocolate", year: 2026) == nil)
    }

    @Test func findsThemInTheListsWithWhatWasSeenLast() async throws {
        let answer = Data(#"""
        {"metas":[{"id":"tt1","type":"movie","name":"One","poster":"https://p.example/1.jpg","releaseInfo":"1994","genres":["Comedy"],"popularities":{"trakt":9}},
        {"id":"tt2","type":"movie","name":"Two","poster":"https://p.example/2.jpg","releaseInfo":"1998","genres":["Comedy"],"popularities":{"trakt":5}},
        {"id":"tt3","type":"movie","name":"Three","poster":"https://p.example/3.jpg","releaseInfo":"2004","genres":["Comedy"]}]}
        """#.utf8)
        let folder = FileManager.default.temporaryDirectory.appending(path: "Wished-\(UUID().uuidString)")
        let lists = PopularLists(folder: folder, fetch: { _ in (200, answer) }), finder = DescribedFinder(lists: lists)
        let wish = try #require(Wished("90s comedies", year: 2026)), films = await finder.rows(wish, seen: SeenTitles(ids: ["tt1"]), day: "2026-06-01")?.first
        #expect(films?.items.map(\.id) == ["tt2", "tt1"])
        #expect(await finder.title(called: "two")?.id == "tt2")
        let silent = DescribedFinder(lists: PopularLists(folder: folder.appending(path: "none"), fetch: { _ in throw URLError(.timedOut) }))
        #expect(await silent.rows(wish, seen: SeenTitles(), day: "2026-06-01") == nil)
    }
}

struct SpellingTests {
    private let names = ["Inception", "The Long Low Tide", "Interstellar", "Heat", "Amélie"]

    @Test(arguments: [("incepton", "Inception"), ("Intersteler", "Interstellar"), ("long low tdie", "The Long Low Tide"), ("ameile", "Amélie")])
    func findsTheNameThatWasMeant(typed: String, name: String) { #expect(Spelling.meant(typed, among: names).first == name) }

    @Test(arguments: ["Inception", "incep", "hat", "Tom Hanks", ""]) func staysQuiet(typed: String) { #expect(Spelling.meant(typed, among: names).isEmpty) }

    @Test func picksGoodOnesThatWerentSeen() {
        var dice = Dice("a")
        let day = "2026-06-01", picture = URL(string: "https://p.example/1.jpg")
        let titles = (0..<20).map { AlikeTitle(id: "\($0)", type: "movie", name: "\($0)", poster: picture, release: "2010", rating: $0 < 10 ? 6 : 8) }
        let picked = (0..<40).compactMap { _ in Surprise.pick(titles, taste: TasteOrder(), seen: SeenTitles(ids: ["10"]), day: day, using: &dice)?.id }
        #expect(picked.count == 40 && picked.allSatisfy { (Int($0) ?? 0) > 10 } && Set(picked).count > 4)
        #expect(Surprise.pick([], taste: TasteOrder(), seen: SeenTitles(), day: day, using: &dice) == nil)
    }
}
