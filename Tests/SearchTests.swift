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
        #expect(Typed("https://mdblist.com/lists/snoak/heist") == .list(TitleList(owner: "snoak", slug: "heist")))
    }

    @Test(arguments: ["https://films.example/key/manifest.json", "stremio://films.example/manifest.json",
                      "Take these: https://films.example/manifest.json and https://words.example/manifest.json"])
    func knowsAnAddOnByItsAddress(_ text: String) {
        #expect(Typed(text) == .addon(text))
        #expect(Typed(text).words == nil)
    }

    @Test(arguments: ["https://", "magnet:?dn=Film", "https://letterboxd.com/dave/list/official-top-250/"]) func saysThatALinkIsBad(_ text: String) {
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

    @Test func keepsTheNameOfWhatWasOpened() throws {
        let recents = RecentSearches(defaults: try store())
        recents.add("interst")
        recents.opened("Interstellar", after: "interst", fits: true)
        #expect(recents.texts == ["Interstellar"])
        recents.opened("Oldboy", after: "korean thrillers", fits: false)
        #expect(recents.texts == ["korean thrillers", "Interstellar"])
        recents.clear()
        #expect(recents.texts.isEmpty)
    }
}

/// A finder that only knows the titles it is given.
private func finder(_ titles: [Poster] = [], kept: [KeptTitle] = []) -> TitleFinder {
    TitleFinder(shelf: TitleFinder.Shelf(table: .none, names: SearchNames(nil)), popular: titles.enumerated().map { ($1, $0) }, kept: kept)
}

struct SearchShownTests {
    private func film(_ id: String, _ name: String, _ year: String? = nil, type: String = "movie") -> Poster {
        Poster(id: id, type: type, name: name, poster: nil, shape: .poster, release: year)
    }

    private func row(_ addon: String, _ type: String, _ state: LoadState, _ items: [Poster] = [], id: String = "a") -> BoardRow {
        BoardRow(id: addon + type + id, name: "Popular", type: type, addon: addon, state: state, items: items)
    }

    /// What is shown once these have answered.
    private func shown(_ words: String, state: LoadState = .ready, after held: SearchShown? = nil, found: SearchFound? = nil, isLate: Bool = false, _ rows: BoardRow...) -> SearchShown {
        let finder = finder(), typed = SearchWords(words, now: 2026)
        return SearchShown.next(after: held, Search(text: words, state: state, rows: rows), found ?? SearchFound(words: words), isLate: isLate) { finder.score($0, typed, place: $1) }
    }

    @Test func hasOneRowForEachKind() {
        let films = (0..<20).map { film("tt\($0)", "Tide \($0)", "2001") }
        let shown = shown("someone", row("One", "movie", .ready, films), row("Two", "movie", .ready, films), row("Three", "movie", .ready, films),
                          row("One", "series", .ready, [film("s", "Low Tide", type: "series")]), row("Two", "anime", .ready, [film("k", "High Tide", type: "anime"), film("tt3", "Tide 3", "2001")]))
        #expect(shown.groups.map(\.name) == ["Films", "Series"] && shown.top.isEmpty)
        #expect(shown.groups[0].items.map(\.id) == films.map(\.id), "as the add-ons have them, because no name has the words")
        #expect(shown.groups[1].items.map(\.id) == ["s", "k"])
        #expect(shown.isDone && shown.lack == nil && shown.spoken == "22 results")
    }

    @Test func hasEachTitleOnce() {
        let one = row("One", "movie", .ready, [film("tt1160419", "Dune", "2021"), film("tt0087182", "Dune", "1984")])
        let two = row("Two", "movie", .ready, [film("tmdb:438631", "Dune", "2021"), film("tmdb:841", "Dune", "1984"), film("tmdb:9", "Ghost", "1990"), film("tmdb:10", "Ghost")])
        let dune = shown("dune", two, one)
        #expect(dune.top.map(\.id) == ["tt1160419", "tt0087182", "tmdb:9", "tmdb:10"] && dune.groups.isEmpty)
        #expect(shown("ghost", two, one).top.map(\.id).prefix(2) == ["tmdb:9", "tmdb:10"], "nobody knows whether they are the same")
        let kept = KeptTitle(id: "tt1160419", type: "movie", name: "Dune", shape: .poster, progress: 0, watched: false, newEpisodes: 0)
        let own = shown("dune", found: SearchFound(words: "dune", yours: [kept]), one, two)
        #expect(!own.lines.contains { $0.id == "tt1160419" || $0.id == "tmdb:438631" }, "it stands above, from the library")
    }

    @Test func aFewResultsShareOneRow() {
        let films = row("One", "movie", .ready, [film("a", "Office Space")]), series = row("One", "series", .ready, [film("b", "The Office", type: "series"), film("c", "Someone", type: "series")])
        let all = shown("office", films, series)
        #expect(all.top.map(\.id) == ["b", "a", "c"] && all.groups.isEmpty)
        let early = shown("office", films, series, row("Two", "movie", .loading))
        #expect(early.top.map(\.id) == ["b", "a"] && early.groups.map(\.type) == ["series"], "more may come")
    }

    @Test func nothingMovesUpForWhatComesLater() {
        let found = SearchFound(words: "night", top: [film("tt5", "Night", "1980")])
        let first = shown("night", state: .loading, found: found, row("One", "movie", .ready, [film("tt1", "The Night Shift", "2001"), film("tt2", "Else", "2002")]), row("Two", "movie", .loading))
        #expect(first.top.map(\.id) == ["tt5", "tt1"] && first.groups[0].items.map(\.id) == ["tt2"] && !first.isDone)
        let late = shown("night", after: first, found: found, row("One", "movie", .ready, [film("tt1", "The Night Shift", "2001"), film("tt2", "Else", "2002")]),
                         row("Two", "movie", .ready, [film("tt3", "Night", "2020"), film("tt4", "Other", "2004")]), row("Two", "series", .ready, [film("tt6", "Late", type: "series")]))
        #expect(late.top.map(\.id) == ["tt5", "tt1", "tt3"] && late.groups.map { $0.items.map(\.id) } == [["tt2", "tt4"], ["tt6"]])
    }

    @Test func theLastAnswerStaysWhileTheNextIsLookedUp() {
        let first = shown("kes", row("One", "movie", .ready, [film("tt1", "Kes", "1969"), film("tt2", "The Kestrel", "2001"), film("tt3", "Bird", "2002")]))
        let next = shown("kestr", state: .loading, after: first, row("One", "movie", .loading))
        #expect(next.isHeld && !next.isWaiting && next.lines.map(\.id) == ["tt2"], "only what still fits")
        let other = shown("night", state: .loading, after: first, row("One", "movie", .loading))
        #expect(!other.isHeld && other.isWaiting && other.lines.isEmpty)
        let answered = shown("kestr", after: next, row("One", "movie", .ready, [film("tt9", "Kestrels", "2020")]))
        #expect(!answered.isHeld && answered.lines.map(\.id) == ["tt9"])
    }

    @Test func aWellKnownOneMayComeFirstWithTheFirstAnswer() {
        let found = SearchFound(words: "venom", top: [film("tt8", "Venom Rising", "1980")])
        #expect(shown("venom", found: found, row("One", "movie", .ready, [film("tt1", "Venom", "2018")])).top.map(\.id) == ["tt1", "tt8"])
    }

    @Test func saysWhyThereIsNothing() {
        #expect(shown("st", state: .empty).lack == .nothingFound)
        #expect(shown("st", state: .failed, row("One", "movie", .failed)).lack == .failed)
        let waits = shown("st", state: .loading, row("One", "movie", .failed), row("Two", "movie", .waiting))
        #expect(waits.lack == nil && waits.isWaiting)
        let late = shown("st", state: .loading, isLate: true, row("One", "movie", .failed), row("Two", "movie", .waiting))
        #expect(late.lack == .nothingFound && late.isStillAsking && late.hasFailed && late.isDone)
        #expect(shown("st", state: .empty, found: SearchFound(words: "st", top: [film("a", "Still")])).lack == nil)
    }
}

struct SearchFitTests {
    private func fit(_ name: String, _ typed: String) -> SearchName.Fit? { SearchName(name).fit(SearchName(typed)) }

    @Test func aNameFitsHoweverItIsTyped() {
        #expect(fit("The Office", "office") == .whole && fit("Office", "the office") == .whole)
        #expect(fit("WALL·E", "walle") == .whole && fit("Amélie", "amelie") == .whole)
        #expect(fit("The King’s Speech", "kings speech") == .whole)
        #expect(fit("Spider-Man: No Way Home", "spiderman") == .beginning && fit("Spider-Man: No Way Home", "no way home spiderman") == .words)
        #expect(fit("Mad Max: Fury Road", "fury") == .words && fit("Mad Max: Fury Road", "road max") == .words)
        #expect(fit("Mad Max: Fury Road", "axe") == nil && fit("Mad Max", "") == nil)
        #expect(fit("The", "the") == .whole)
        #expect(fit("千と千尋の神隠し", "千と") == .beginning && fit("千と千尋の神隠し", "神隠し") == .words)
        #expect(fit("The Lord of the Rings: The Two Towers", "lotr") == .words && fit("The Lord of the Rings", "lord rings") == .words)
    }

    @Test func andAndNumbersAreTheSameInAnyWay() {
        #expect(fit("Law & Order", "law and order") == .whole && fit("Fast and Furious", "fast & furious") == .whole && fit("Rick and Morty", "rick morty") == .whole)
        #expect(fit("Rocky IV", "rocky 4") == .whole && fit("Rocky IV", "rocky four") == .whole && fit("Twelve Monkeys", "12 monkeys") == .whole)
        #expect(fit("Dune: Part Two", "dune 2") == .words && fit("Dune 2000", "dune 2") == .words, "it may be on its way to that")
        #expect(SearchName("Dune: Part Two").match(SearchName("dune 2"))!.score > SearchName("Dune 2000").match(SearchName("dune 2"))!.score)
        #expect(fit("Rocky", "rocky 4") == nil && fit("Rocky II", "rocky 4") == nil)
        #expect(fit("Wonder Woman 1984", "wonder woman 1984") == .whole)
    }

    @Test func aYearOrAnEpisodeIsNotAName() {
        let year = SearchWords("dune (2021)", now: 2026), episode = SearchWords("breaking bad s2 e5", now: 2026)
        #expect(year.year == 2021 && year.restText == "dune" && !year.isEpisode)
        #expect(episode.restText == "breaking bad" && episode.isEpisode && episode.year == nil)
        #expect(SearchWords("Dark 2. Staffel", now: 2026).restText == "Dark" && SearchWords("進撃の巨人 シーズン2", now: 2026).restText == "進撃の巨人")
        #expect(["1917", "blade runner 2049", "season of the witch", "Episode"].allSatisfy { SearchWords($0, now: 2026).rest == nil })
    }

    @Test func theViewersOwnComeInTheirOrder() {
        func kept(_ name: String) -> KeptTitle { KeptTitle(id: name, type: "movie", name: name, shape: .poster, progress: 0, watched: false, newEpisodes: 0) }
        let known = finder(kept: ["Tidewater", "High Tide", "Tide", "Motel"].map(kept) + (0..<20).map { kept("Station \($0)") })
        #expect(known.find("tide").yours.map(\.name) == ["Tide", "Tidewater", "High Tide"])
        #expect(known.find("station").yours.count == 12)
        #expect(known.find("t").isEmpty && known.find("  ").isEmpty)
    }

    @Test func whatFitsBetterStandsFirst() {
        let heat = poster("tt1"), known = Poster(id: heat.id, type: "movie", name: "Heat", poster: nil, shape: .poster, release: "1995")
        func kept(_ id: String, _ name: String) -> KeptTitle { KeptTitle(id: id, type: "movie", name: name, shape: .poster, progress: 0, watched: false, newEpisodes: 0) }
        #expect(!finder([known], kept: [kept("tt2", "Body Heat")]).find("heat").areYoursFirst)
        #expect(finder([known], kept: [kept("tt1", "Heat")]).find("heat").areYoursFirst)
        #expect(finder([], kept: [kept("tt2", "Body Heat")]).find("heat").areYoursFirst)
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

    /// What people write about more than genres, with a letter that is wrong, or with a word that says nothing here.
    @Test func understandsTopics() {
        func topics(_ text: String) -> [String] { Wished(text, year: 2026, languages: [])?.topics.map(\.id) ?? [] }
        #expect(topics("christmas movies") == ["christmas"] && topics("xmas") == ["christmas"])
        #expect(topics("True crime documentaries") == ["truecrime"] && topics("movies based on a true story") == ["truestory"])
        #expect(topics("world war 2 films") == ["ww2"] && topics("musicals") == ["musicals"] && topics("sad movies") == ["sad"])
        #expect(series("k-dramas") != nil && film("k-dramas") == nil && topics("mini series") == ["miniseries"])
        #expect(film("dark comedies")?.genres == ["Comedy", "Crime"])
        #expect(film("movies under 2h")?.longest == 120 && film("best films of all time")?.rating == 7.5)
        #expect(film("imdb top 250")?.order == .rating && film("top 10 movies")?.order == .rating)
        #expect(film("thriler movies")?.genres == ["Thriller"] && film("horor films")?.genres == ["Horror"])
        #expect(Wished("zombie films", year: 2026, languages: [])?.only == "zombie")
    }

    @Test func leavesOneWordOut() {
        let wish = Wished("Netflix horror movies", year: 2026, languages: [])
        #expect(wish?.leftOut == "netflix" && wish?.isSure == true && wish?.ideas.first?.genres == ["Horror"])
        #expect(Wished("Netflix movies", year: 2026, languages: []) == nil && Wished("Netflix horror", year: 2026, languages: []) == nil)
        #expect(Wished("superhero movies not marvel", year: 2026, languages: []) == nil)
        #expect(Wished("Ted: The Animated Series", year: 2026, languages: [])?.isSure != true)
    }

    @Test func findsCollectionsWithoutTheLists() async throws {
        let table = TasteTable(places: nil, names: Data("m\t1\tSnow\t1994\te\nm\t2\tSand\t1994\te\nm\t3\tIce\t2004\th\n".utf8), collections: Data(#"{"christmas":[1,3]}"#.utf8), guess: nil)
        let folder = FileManager.default.temporaryDirectory.appending(path: "Wished-\(UUID().uuidString)")
        let finder = DescribedFinder(lists: PopularLists(folder: folder, fetch: { _ in throw URLError(.timedOut) }), table: table)
        func names(_ text: String) async throws -> [String] {
            let wish = try #require(Wished(text, year: 2026, languages: []))
            return await finder.rows(wish, seen: SeenTitles(), day: "2026-06-01")?.first?.items.map(\.name) ?? []
        }
        #expect(try await names("christmas movies") == ["Snow", "Ice"])
        #expect(try await names("christmas movies from the 90s") == ["Snow"])
    }

    /// On a device with another calendar the year can be 8.
    @Test func anyYearIsSafe() {
        #expect(Wished("2012", year: 8, languages: [.japanese]) == nil)
        #expect(Wished("films since 2010", year: 8, languages: []) == nil)
        #expect(Wished("2010年以降の映画", year: 8, languages: [.japanese]) == nil)
        let day = Date(timeIntervalSince1970: 1_781_000_000)
        for other in [Calendar.Identifier.japanese, .buddhist] { #expect(Calendar.viewers(like: Calendar(identifier: other)).component(.year, from: day) == 2026) }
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
        let lists = PopularLists(folder: folder, fetch: { _ in (200, answer) }), finder = DescribedFinder(lists: lists, table: .none, shelf: TitleFinder.Shelf(table: .none, names: SearchNames(nil)))
        let wish = try #require(Wished("90s comedies", year: 2026)), films = await finder.rows(wish, seen: SeenTitles(ids: ["tt1"]), day: "2026-06-01")?.first
        #expect(films?.items.map(\.id) == ["tt2", "tt1"])
        #expect(await finder.title(called: "two")?.id == "tt2")
        let silent = DescribedFinder(lists: PopularLists(folder: folder.appending(path: "none"), fetch: { _ in throw URLError(.timedOut) }), table: .none)
        #expect(await silent.rows(wish, seen: SeenTitles(), day: "2026-06-01") == nil)
    }
}

struct SpellingTests {
    private let names = ["Inception", "The Long Low Tide", "Interstellar", "Heat", "Amélie", "Собачье сердце"]
    private func meant(_ typed: String) -> [String] { finder(names.map { Poster(id: $0, type: "movie", name: $0, poster: nil, shape: .poster) }).find(typed).meant }

    @Test(arguments: [("incepton", "Inception"), ("Intersteler", "Interstellar"), ("long low tdie", "Long Low Tide"), ("ameile", "Amélie"), ("собачье сирдце", "Собачье сердце")])
    func findsTheNameThatWasMeant(typed: String, name: String) { #expect(meant(typed).first == name) }

    @Test(arguments: ["Inception", "incep", "hat", "Tom Hanks", ""]) func staysQuiet(typed: String) { #expect(meant(typed).isEmpty) }

    @Test func picksGoodOnesThatWerentSeen() {
        var dice = Dice("a")
        let day = "2026-06-01", picture = URL(string: "https://p.example/1.jpg")
        let titles = (0..<20).map { AlikeTitle(id: "\($0)", type: "movie", name: "\($0)", poster: picture, release: "2010", rating: $0 < 10 ? 6 : 8) }
        let picked = (0..<40).compactMap { _ in Surprise.pick(titles, taste: TasteOrder(), seen: SeenTitles(ids: ["10"]), day: day, using: &dice)?.id }
        #expect(picked.count == 40 && picked.allSatisfy { (Int($0) ?? 0) > 10 } && Set(picked).count > 4)
        #expect(Surprise.pick([], taste: TasteOrder(), seen: SeenTitles(), day: day, using: &dice) == nil)
    }
}
