import Foundation
import SwiftUI
import Testing
@testable import PPlay

struct RatingsTests {
    /// Shaped as open-source clients of MDBList read it. A number can be whole, a fraction, a text or missing.
    private static let answer = """
        {"title": "Example", "type": "movie", "score": 87, "score_average": 85, "ids": {"imdb": "tt1234567", "tmdb": 42},
         "ratings": [
          {"source": "imdb", "value": 8.7, "score": 87, "votes": 2100000, "url": 67},
          {"source": "letterboxd", "value": 4.23, "score": 85, "votes": 900000, "url": "/film/example/"},
          {"source": "metacriticuser", "value": 8.9, "score": 89, "votes": 1200, "url": null},
          {"source": "metacritic", "value": 84, "score": 84, "votes": 41, "url": "example"},
          {"source": "tomatoes", "value": 94, "score": 94, "votes": 310, "url": "/m/example"},
          {"source": "popcorn", "value": 71, "score": 71, "votes": 25000, "url": "/m/example"},
          {"source": "trakt", "value": null, "score": null, "votes": null, "url": null}]}
        """

    private func read(_ ratings: String) -> [String]? {
        Rating.read(Data("{\"ratings\": \(ratings)}".utf8))?.map { "\($0.site.name) \($0.value)" }
    }

    @Test func readsAnAnswerInTheSitesOwnWay() {
        let ratings = Rating.read(Data(Self.answer.utf8))
        #expect(ratings == [Rating(site: .metacritic, value: "84"), Rating(site: .rottenTomatoes, value: "94%"), Rating(site: .letterboxd, value: "4.2")])
    }

    @Test func readsNumbersThatAreTextAndScoresWithoutAValue() {
        #expect(read(#"[{"source": "Metacritic", "value": "61"}, {"source": "tomatoes", "value": "N/A", "score": 58}, {"source": "letterboxd", "value": null, "score": 70}]"#)
            == ["Metacritic 61", "Rotten Tomatoes 58%", "Letterboxd 3.5"])
    }

    @Test func leavesOutWhatIsNotARating() {
        #expect(read(#"[{"source": "metacritic", "value": 0, "votes": null}, {"source": "tomatoes", "value": 0, "votes": 12}, {"source": "letterboxd", "value": 900}, 7, null]"#)
            == ["Rotten Tomatoes 0%"])
        #expect(read("[]") == [])
        for odd in ["", "[]", "null", "<html>", #"{"error": "Invalid API key!"}"#, #"{"ratings": "none"}"#] { #expect(Rating.read(Data(odd.utf8)) == nil) }
    }

    @Test func everyMarkIsThere() {
        #expect(Rating(site: .rottenTomatoes, value: "60%").mark == "mark-tomato-fresh")
        #expect(Rating(site: .rottenTomatoes, value: "100%").mark == "mark-tomato-fresh")
        #expect(Rating(site: .rottenTomatoes, value: "59%").mark == "mark-tomato-rotten")
        #expect(Rating(site: .imdb, value: "8.4").mark == nil)
        #expect([Rating(site: .metacritic, value: "84"), Rating(site: .letterboxd, value: "4.2")].below.map(\.mark) == ["mark-letterboxd"])
        for name in ["mark-metacritic", "mark-letterboxd", "mark-tomato-fresh", "mark-tomato-rotten",
                     "mark-bluray", "mark-dolby", "mark-dts", "mark-dtsx", "mark-dvd"] {
            #if os(macOS)
            #expect(NSImage(named: name) != nil)
            #else
            #expect(UIImage(named: name) != nil)
            #endif
        }
    }

    @Test func readsWhatComesWithATitle() {
        #expect(Rating.imdb("8.4")?.value == "8.4")
        #expect(Rating.imdb("8")?.value == "8.0")
        #expect(Rating.imdb("7.25/10")?.value == "7.2" || Rating.imdb("7.25/10")?.value == "7.3")
        for odd in [nil, "", "N/A", "0", "84"] { #expect(Rating.imdb(odd) == nil) }
    }
}

struct RatingsLibraryTests {
    private final class Site: @unchecked Sendable {
        private let lock = NSLock()
        private var addresses: [String] = []
        private var _status = 200
        private var _key: String? = "a key+"
        private var _now = Date(timeIntervalSince1970: 1_800_000_000)

        var asked: [String] { lock.withLock { addresses } }
        var status: Int { get { lock.withLock { _status } } set { lock.withLock { _status = newValue } } }
        var key: String? { get { lock.withLock { _key } } set { lock.withLock { _key = newValue } } }
        var now: Date { get { lock.withLock { _now } } set { lock.withLock { _now = newValue } } }

        func answer(_ address: URL) -> (status: Int, answer: Data) {
            lock.withLock {
                addresses.append(address.absoluteString)
                return (_status, Data(#"{"ratings": [{"source": "metacritic", "value": 84}]}"#.utf8))
            }
        }
    }

    private let site = Site()
    private let file = FileManager.default.temporaryDirectory.appending(path: "ratings-\(UUID().uuidString)/ratings.json")
    private let found = [Rating(site: .metacritic, value: "84")]

    private func library() -> RatingsLibrary {
        RatingsLibrary(file: file, key: { [site] in site.key }, fetch: { [site] address in
            try await Task.sleep(for: .milliseconds(20))
            return site.answer(address)
        }, now: { [site] in site.now })
    }

    private func title(_ id: String = "tt0111161", _ type: String = "movie") -> TitleRef { TitleRef(type: type, id: id, name: "Example") }

    @Test func asksOnceForATitle() async {
        let library = library(), title = title()
        async let one = library.ratings(for: title)
        async let two = library.ratings(for: title)
        #expect(await one == found)
        #expect(await two == found)
        #expect(await library.ratings(for: title) == found)
        #expect(site.asked == ["https://api.mdblist.com/imdb/movie/tt0111161?apikey=a%20key%2B"])
        _ = await library.ratings(for: self.title("tt0903747", "series"))
        #expect(site.asked.last == "https://api.mdblist.com/imdb/show/tt0903747?apikey=a%20key%2B")
    }

    @Test func asksNothingWithoutAKeyOrForOtherIds() async {
        let library = library()
        for id in ["kitsu:12", "tt", "tt12/../user", "tt12?x", "xtt123", "tt١٢٣", ""] { #expect(await library.ratings(for: title(id)) == []) }
        #expect(await library.ratings(for: title("tt123", "channel")) == [])
        site.key = nil
        #expect(await library.ratings(for: title()) == [])
        #expect(site.asked.isEmpty)
    }

    @Test func theOpenListFillsInForMetacriticOnly() async {
        let open = RatingsLibrary(file: file, key: { [site] in site.key }, fetch: { [site] in site.answer($0) },
                                  openScore: { $0 == "tt0111161" ? Rating(site: .metacritic, value: "82") : nil }, now: { [site] in site.now })
        #expect(await open.ratings(for: title()) == found)              // MDBList knows it
        site.key = nil
        #expect(await open.ratings(for: title()) == [Rating(site: .metacritic, value: "82")])
        #expect(await open.ratings(for: title("tt2")) == [])
        #expect(await open.ratings(for: title("tt0111161", "channel")) == [])
        #expect(site.asked.count == 1)
    }

    @Test func keepsAnswersForAWeekWithoutTheKey() async throws {
        _ = await library().ratings(for: title())
        #expect(try !String(contentsOf: file, encoding: .utf8).contains("a key"))
        site.now += 6 * 24 * 3600
        #expect(await library().ratings(for: title()) == found)
        #expect(site.asked.count == 1)
        site.now += 2 * 24 * 3600
        #expect(await library().ratings(for: title()) == found)
        #expect(site.asked.count == 2)
    }

    @Test(arguments: [401, 403, 429]) func restsAfterARefusalUntilTheKeyChanges(status: Int) async {
        let library = library()
        site.status = status
        #expect(await library.ratings(for: title()) == [])
        site.status = 200
        #expect(await library.ratings(for: title("tt2")) == [])
        #expect(site.asked.count == 1)
        site.key = "another"
        #expect(await library.ratings(for: title("tt2")) == found)
    }

    @Test func triesAgainAfterAFailure() async {
        let library = library()
        site.status = 500
        #expect(await library.ratings(for: title()) == [])
        site.status = 200
        #expect(await library.ratings(for: title()) == found)
    }

    @Test func forgetsEverything() async {
        let library = library()
        _ = await library.ratings(for: title())
        await library.forget()
        #expect(!FileManager.default.fileExists(atPath: file.path))
        async let late = library.ratings(for: title("tt2"))
        try? await Task.sleep(for: .milliseconds(5))
        await library.forget()
        _ = await late
        #expect(!FileManager.default.fileExists(atPath: file.path))
    }

    @Test func checksAKeyWithoutNamingATitle() async {
        let library = library()
        #expect(await library.check("new") == .works)
        #expect(site.asked == ["https://api.mdblist.com/user?apikey=new"])
        site.status = 403
        #expect(await library.check("new") == .refused)
        site.status = 503
        #expect(await library.check("new") == .unreachable)
    }
}

struct OpenScoresTests {
    private func read(_ scores: [String]) -> [String]? {
        let rows = scores.map { #"{"score": {"type": "literal", "value": "\#($0)"}}"# }.joined(separator: ", ")
        return OpenScores.read(Data(#"{"head": {"vars": ["score"]}, "results": {"bindings": [\#(rows)]}}"#.utf8))?.map(\.value)
    }

    @Test func readsTheNewestScoreOutOfAHundred() {
        #expect(read(["82/100", "80/100"]) == ["82"])
        #expect(read(["8.1/10", "", "0/100", "101/100", "82", "61 / 100"]) == ["61"])
        #expect(read([]) == [])
        for odd in ["", "null", "[]", "<html>", #"{"results": 1}"#] { #expect(OpenScores.read(Data(odd.utf8)) == nil) }
    }

    @Test func asksByIMDbIdAloneAndOnlyOnce() async throws {
        let asked = Asked(), file = FileManager.default.temporaryDirectory.appending(path: "open-\(UUID().uuidString)/scores.json")
        let scores = OpenScores(file: file) { address in
            asked.note(address)
            return (200, Data(#"{"results": {"bindings": [{"score": {"value": "82/100"}}]}}"#.utf8))
        }
        for odd in ["", "tt", "kitsu:12", "tt1\"} #", "tt1:2:3"] { #expect(await scores.metacritic(odd) == nil) }
        #expect(await scores.metacritic("tt0111161")?.value == "82")
        #expect(await scores.metacritic("tt0111161")?.value == "82")
        let address = try #require(asked.all.first)
        #expect(asked.all.count == 1)
        #expect(address.host() == "query.wikidata.org")
        #expect(URLComponents(url: address, resolvingAgainstBaseURL: false)?.queryItems?.last?.value?.contains(#"wdt:P345 "tt0111161""#) == true)
    }

    private final class Asked: @unchecked Sendable {
        private let lock = NSLock()
        private var addresses: [URL] = []
        var all: [URL] { lock.withLock { addresses } }
        func note(_ address: URL) { lock.withLock { addresses.append(address) } }
    }
}
