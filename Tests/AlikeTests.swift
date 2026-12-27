import Foundation
import Testing
@testable import PPlay

private func film(_ id: String, _ genres: [String], makers: [String] = [], cast: [String] = [], about: String? = nil, year: String = "2015",
                  day: String? = nil, country: String? = nil, rating: Double? = 7) -> AlikeTitle {
    AlikeTitle(id: id, type: "movie", name: id, release: year, day: day, genres: genres, makers: makers, cast: cast, country: country, about: about,
               rating: rating)
}

private func order(_ others: [AlikeTitle], like title: AlikeTitle) -> [String] {
    AlikeOrder.sorted(others, like: title, today: "2026-12-26").map(\.id)
}

struct AlikeOrderTests {
    @Test func allGenresCountTogether() {
        let heist = film("heist", ["Action", "Crime", "Drama"])
        // The old way was to take whatever shared one genre, in the order that Home had them.
        let others = [film("weepie", ["Drama", "Romance"]), film("space", ["Action", "Adventure", "Sci-Fi"]), film("mob", ["Crime", "Drama"]),
                      film("chase", ["Drama", "Crime", "Action"]), film("farce", ["Comedy"])]
        #expect(order(others, like: heist) == ["chase", "mob"])
    }

    @Test func aRareGenreSaysMoreThanACommonOne() {
        let western = Set(["Western", "Drama"])
        #expect(AlikeOrder.alike(western, ["Western"]) > AlikeOrder.alike(western, ["Drama"]))
        #expect(AlikeOrder.alike(western, western) == 1)
        #expect(AlikeOrder.alike(western, ["Comedy"]) == 0)
        #expect(AlikeOrder.alike(western, []) == 0)
    }

    @Test func drawnFilmsAndDocumentariesStayAmongThemselves() {
        let toys = film("toys", ["Animation", "Adventure", "Comedy"])
        let others = [film("jungle", ["Adventure", "Comedy"]), film("cars", ["Adventure", "Animation", "Family"])]
        #expect(order(others, like: toys) == ["cars"])
        #expect(order([film("cave", ["Documentary", "History"])], like: film("rome", ["History", "Drama"])) == [])
    }

    @Test func makersCastAndStoryDecideAmongTheSameGenres() {
        let title = film("Sand", ["Adventure", "Sci-Fi"], makers: ["D. Villard"], cast: ["Z. Coleman"], about: "A prince on a desert planet leads a rebellion.")
        let others = [film("Ice", title.genres, about: "Two climbers are lost."), film("Moon", title.genres, cast: ["Z. Coleman"], about: "A robot wakes up."),
                      film("Dust", title.genres, about: "A miner on a desert planet hears a voice."),
                      film("Sand: Part Two", title.genres, makers: ["D. Villard"], cast: ["Z. Coleman"], about: "The prince unites the desert planet.")]
        #expect(order(others, like: title) == ["Sand: Part Two", "Moon", "Dust", "Ice"])
    }

    @Test func leavesOutItselfOtherTypesAndWhatIsntOutYet() {
        let title = film("a", ["Horror"])
        var series = film("series", ["Horror"])
        series.type = "series"
        let others = [title, series, film("next year", ["Horror"], year: "2027"), film("next week", ["Horror"], year: "2026", day: "2027-01-02"),
                      film("today", ["Horror"], year: "2026", day: "2026-12-26"), film("old", ["Horror"], year: "2014")]
        #expect(Set(order(others, like: title)) == ["today", "old"])
        #expect(order(others, like: film("b", [])) == [])
    }

    @Test func thoseThatAreEvenStayInTheirOrder() {
        let others = (0..<30).map { film("\($0)", ["War"]) }
        #expect(order(others, like: film("a", ["War"])) == others.map(\.id))
    }

    @Test func genresAreKnownByAllTheirNames() {
        #expect(AlikeGenres.usual(["Science Fiction", "drama", "Action & Adventure", "Sci-Fi/Fantasy", "Musical", "Drama", "Komödie", ""])
            == ["Sci-Fi", "Drama", "Action", "Adventure", "Fantasy", "Music", "Komödie"])
    }
}

/// Stands in for the add-on with the lists.
private final class Lists: @unchecked Sendable {
    private let lock = NSLock()
    private var addresses: [String] = []
    private var _isDown = false

    var asked: [String] { lock.withLock { addresses } }
    var isDown: Bool { get { lock.withLock { _isDown } } set { lock.withLock { _isDown = newValue } } }

    func answer(_ address: URL) throws -> (status: Int, answer: Data) {
        try lock.withLock {
            let path = address.absoluteString.replacingOccurrences(of: "https://v3-cinemeta.strem.io/", with: "")
            addresses.append(path)
            if _isDown { throw URLError(.notConnectedToInternet) }
            let text = switch path {
            case "meta/movie/tt1.json": #"{"meta": \#(Self.item("tt1", "Heat", ["Crime"]))}"#
            case "catalog/movie/top/genre=Crime.json":
                #"{"metas": [\#(Self.item("tt1", "Heat", ["Crime"])), \#(Self.item("tt2", "Mob", ["Crime"])), \#(Self.item("tt3", "Cop", ["Drama"])), 7, {"id": "x"}]}"#
            case "catalog/movie/top/genre=Crime&skip=50.json": #"{"metas": [\#(Self.item("tt2", "Mob", ["Crime"])), \#(Self.item("tt4", "Law", ["Crime"]))]}"#
            case "catalog/movie/top/genre=Drama.json": #"{"metas": [\#(Self.item("tt1", "Heat", ["Crime"])), \#(Self.item("tt5", "Tears", ["Drama", "Romance"]))]}"#
            default: #"{"metas": []}"#
            }
            return (200, Data(text.utf8))
        }
    }

    private static func item(_ id: String, _ name: String, _ genres: [String]) -> String {
        """
        {"id": "\(id)", "type": "movie", "name": "\(name)", "poster": "https://pictures.example/\(id).jpg", "releaseInfo": "1995",
         "released": "1995-12-15T00:00:00.000Z", "genres": ["\(genres.joined(separator: #"", ""#))"], "director": ["M. Mann"], "writer": ["M. Mann", "B. Lee"],
         "cast": ["A. P."], "country": "France, United States", "imdbRating": "8.3", "description": "A film."}
        """
    }
}

struct AlikeLibraryTests {
    private let lists = Lists()
    private let folder = URL.temporaryDirectory.appending(path: "alike-\(UUID().uuidString)", directoryHint: .isDirectory)

    private func library() -> AlikeLibrary { AlikeLibrary(folder: folder, fetch: { [lists] in try lists.answer($0) }) }

    @Test func readsWhatAnAddonSays() throws {
        let list = try #require(AlikeTitle.read(try lists.answer(URL(string: "https://v3-cinemeta.strem.io/catalog/movie/top/genre=Crime.json")!).answer))
        #expect(list.map(\.id) == ["tt1", "tt2", "tt3"])
        #expect(list[0] == AlikeTitle(id: "tt1", type: "movie", name: "Heat", poster: URL(string: "https://pictures.example/tt1.jpg"), release: "1995",
                                      day: "1995-12-15", genres: ["Crime"], makers: ["M. Mann", "B. Lee"], cast: ["A. P."], country: "France",
                                      about: "A film.", rating: 8.3))
        for odd in ["", "[]", "null", "{}", "<html>"] { #expect(AlikeTitle.read(Data(odd.utf8)) == nil) }
    }

    @Test func findsTitlesInTheListsOfItsGenres() async {
        // The add-on that described it writes genres in another language.
        let found = await library().titles(like: film("tt1", ["Krimi"]), orAmong: [])
        #expect(found.map(\.id) == ["tt2", "tt4", "tt3"])
        #expect(found.first?.poster == URL(string: "https://pictures.example/tt2.jpg"))
        #expect(Set(lists.asked) == ["meta/movie/tt1.json", "catalog/movie/top/genre=Crime.json", "catalog/movie/top/genre=Crime&skip=50.json",
                                     "catalog/movie/top/genre=Crime&skip=100.json"])
        // From the device.
        lists.isDown = true
        #expect(await library().titles(like: film("tt1", ["Krimi"]), orAmong: []) == found)
    }

    @Test func seriesHaveListsOfTheirOwn() async {
        var show = film("tt7", ["Reality-TV", "Comedy"])
        show.type = "series"
        _ = await library().titles(like: show, orAmong: [])
        #expect(Set(lists.asked.filter { !$0.contains("skip") })
            == ["meta/series/tt7.json", "catalog/series/top/genre=Reality-TV.json", "catalog/series/top/genre=Comedy.json"])
        _ = await library().titles(like: film("home:quiz", ["Game-Show"]), orAmong: [])
        #expect(!lists.asked.contains { $0.hasPrefix("catalog/movie") })
    }

    @Test func onlyIMDbsNumbersAreSent() async {
        _ = await library().titles(like: film("home:secret", ["Crime"]), orAmong: [])
        #expect(lists.asked.allSatisfy { $0.hasPrefix("catalog/movie/top/genre=Crime") })
    }

    @Test func fallsBackToWhatHomeHas() async {
        lists.isDown = true
        let known = [("a", ["Drama"]), ("b", ["Crime", "Drama"]), ("a", ["Drama"]), ("c", ["Crime"])].map { id, genres in
            Poster(id: id, type: "movie", name: id, shape: .poster, genres: genres)
        }
        #expect(await library().titles(like: film("tt9", ["Crime"]), orAmong: known).map(\.id) == ["c", "b"])
    }

    @MainActor @Test func whatTheViewerHasSeenIsLeftOut() {
        let found = (1...30).map { Poster(id: "\($0)", type: "movie", name: "", shape: .poster) }
        #expect(MoreLikeThis.shown(found, seen: SeenTitles(ids: ["1", "3"])).map(\.id).prefix(3) == ["2", "4", "5"])
        #expect(MoreLikeThis.shown(found, seen: SeenTitles()).count == 20)
        #expect(MoreLikeThis.shown(Array(found.prefix(3)), seen: SeenTitles(ids: ["1"])).isEmpty)        // too few for a row
    }
}
