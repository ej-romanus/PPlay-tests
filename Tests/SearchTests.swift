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
