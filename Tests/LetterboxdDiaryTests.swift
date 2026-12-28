import Foundation
import Testing
import WebKit
@testable import PPlay

struct LetterboxdDiaryTests {
    private let feed = """
    <?xml version='1.0' encoding='utf-8'?>
    <rss version="2.0" xmlns:letterboxd="https://letterboxd.com" xmlns:tmdb="https://themoviedb.org"><channel><title>Letterboxd - Marlow</title>
    <item><title>Dust Choir, 2026 - ★★★½</title><guid isPermaLink="false">letterboxd-review-2</guid><pubDate>Thu, 24 Dec 2026 06:44:44 +1300</pubDate>
    <letterboxd:watchedDate>2026-12-22</letterboxd:watchedDate><letterboxd:rewatch>Yes</letterboxd:rewatch>
    <letterboxd:filmTitle>Dust Choir</letterboxd:filmTitle><letterboxd:filmYear>2026</letterboxd:filmYear>
    <letterboxd:memberRating>3.5</letterboxd:memberRating><letterboxd:memberLike>No</letterboxd:memberLike><tmdb:movieId>1</tmdb:movieId>
    <description><![CDATA[<p>Loud & long.</p>]]></description></item>
    <item><title>Films with rain</title><guid isPermaLink="false">letterboxd-list-1</guid><pubDate>Wed, 23 Dec 2026 06:44:44 +1300</pubDate></item>
    <item><title>Salt &amp; Smoke, 1999</title><guid isPermaLink="false">letterboxd-watch-1</guid><pubDate>Tue, 1 Dec 2026 20:00:00 +1300</pubDate>
    <letterboxd:watchedDate>2026-11-30</letterboxd:watchedDate><letterboxd:rewatch>No</letterboxd:rewatch>
    <letterboxd:filmTitle>Salt &amp; Smoke</letterboxd:filmTitle><letterboxd:filmYear>1999</letterboxd:filmYear><letterboxd:memberLike>Yes</letterboxd:memberLike></item>
    </channel></rss>
    """

    @Test func readsTheDiaryWithoutTheLists() throws {
        let entries = try #require(LetterboxdFeed.read(Data(feed.utf8)))
        #expect(entries == [
            LetterboxdEntry(name: "Dust Choir", year: 2026, rating: 3.5, day: "2026-12-23", watchedOn: "2026-12-22", isReview: true),
            LetterboxdEntry(name: "Salt & Smoke", year: 1999, day: "2026-12-01", watchedOn: "2026-11-30", isLiked: true),
        ])
        #expect(LetterboxdFeed.read(Data("<html><body>One moment</body></html>".utf8)) == nil)
        #expect(LetterboxdFeed.read(Data()) == nil)
    }

    @Test func theNewestRatingCounts() {
        func entry(_ rating: Double?, _ day: String) -> LetterboxdEntry { LetterboxdEntry(name: "Dust Choir", year: 2026, rating: rating, day: day, watchedOn: day) }
        var diary = LetterboxdDiary()
        diary.take([entry(nil, "2026-12-03"), entry(4, "2026-12-02"), entry(2, "2026-12-01")])
        #expect(diary.films == [LetterboxdFilm(name: "Dust Choir", year: 2026, rating: 4, ratedOn: "2026-12-02", watchedOn: "2026-12-03")])
        // The film's page knows better than an entry from the same day, and an entry from a later day counts again.
        diary.rate("Dust Choir", 2026, 5, on: "2026-12-04")
        diary.take([entry(3, "2026-12-04")])
        #expect(diary.films.first?.rating == 5)
        diary.take([entry(1, "2026-12-05")])
        #expect(diary.films.first?.rating == 1 && diary.films.count == 1)
    }

    @Test func aRatingFindsItsFilm() {
        var diary = LetterboxdDiary(films: [LetterboxdFilm(name: "Tide", year: 1990), LetterboxdFilm(name: "Tide", year: 2020)])
        diary.rate("TIDE", 2021, 4, on: "2026-12-04")
        #expect(diary.films.map(\.rating) == [nil, 4])
        diary.rate("Tide", 2005, 2, on: "2026-12-04")
        #expect(diary.films.count == 3)
    }

    // MARK: The file with all films

    /// Made with other names and the same tables as Letterboxd's own.
    private let export = """
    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\
    AAATBAAAAAA=
    """

    @Test func readsTheFileWithAllFilms() throws {
        let file = try #require(Data(base64Encoded: export)), date = Date()
        let diary = try #require(LetterboxdExport.read(file, on: date)), films = LetterboxdFilms(diary)
        #expect(diary.films.count == 4 && diary.broughtIn == date)
        // The diary has 3 stars, and they were changed later.
        #expect(films.film("Dust Choir", release: "2026")
            == LetterboxdFilm(name: "Dust Choir", year: 2026, rating: 2.5, ratedOn: "2024-01-02", isRatingSure: true, watchedOn: "2024-02-01", isReviewed: true))
        #expect(films.film("Salt, Smoke and Silver", release: "2000")?.name == "Salt, Smoke & \"Silver\"")
        #expect(films.film("Cafe Lumen", release: nil)?.rating == 4)
        #expect(films.film("Nine Floors Down", release: "2026–")?.isLiked == true)
        #expect(films.film("Dial Tone", release: "2024") == nil)        // deleted there
        #expect(diary.loved.map(\.name) == ["Café Lumen", "Nine Floors Down"])
    }

    @Test func otherFilesAreNoExport() throws {
        let file = try #require(Data(base64Encoded: export))
        #expect(LetterboxdExport.read(Data(), on: Date()) == nil)
        #expect(LetterboxdExport.read(Data("<html></html>".utf8), on: Date()) == nil)
        for end in [10, 200, file.count - 30, file.count - 1] { #expect(LetterboxdExport.read(file.prefix(end), on: Date()) == nil) }
        // Damaged anywhere, it may be read or not, and nothing worse.
        for place in stride(from: 0, to: file.count, by: 7) {
            var damaged = file
            damaged[place] = 0xFF
            _ = LetterboxdExport.read(damaged, on: Date())
        }
    }

    // MARK: What is seen

    @Test func namesAreComparedLoosely() {
        #expect(FilmName.plain("WALL·E") == FilmName.plain("Wall-E"))
        #expect(FilmName.plain("Amélie") == "amelie")
        #expect(FilmName.plain("Fire & Ice") == FilmName.plain("Fire and Ice"))
        #expect(FilmName.plain("千と千尋の神隠し") != FilmName.plain("もののけ姫"))
        #expect(FilmName.plain("…") == "…")
    }

    @Test func knowsWhatWasSeen() {
        let films = LetterboxdFilms(LetterboxdDiary(films: [LetterboxdFilm(name: "Dust Choir", year: 2026), LetterboxdFilm(name: "Tide")]))
        let seen = SeenTitles(ids: ["tt1"], films: films.years)
        #expect(seen.contains(id: "tt1", type: "series", name: "Other", release: nil))
        #expect(seen.contains(id: "tt2", type: "movie", name: "Dust choir", release: "2025"))
        #expect(!seen.contains(id: "tt2", type: "movie", name: "Dust Choir", release: "2020"))
        #expect(!seen.contains(id: "tt2", type: "series", name: "Dust Choir", release: "2026"))
        #expect(seen.contains(id: "tt3", type: "movie", name: "Tide", release: "1950"))
        #expect(!SeenTitles().contains(id: "tt3", type: "movie", name: "Tide", release: "1950"))
    }

    @Test func saysWhatTheViewerThought() {
        #expect([0.5, 1, 3.5, 5].map(LetterboxdFilm.stars) == ["½", "★", "★★★½", "★★★★★"])
        #expect(LetterboxdWords.line(nil).main == "Rate or review")
        #expect(LetterboxdWords.line(LetterboxdFilm(name: "Tide", rating: 3.5)).below == "Your rating")
        let watched = LetterboxdWords.line(LetterboxdFilm(name: "Tide", rating: 3.5, watchedOn: "2026-12-23"))
        #expect(watched.main == "★★★½" && watched.below.contains("23") && watched.below.contains("2026"))
        #expect(LetterboxdWords.day("soon") == nil)
    }

    // MARK: The ids of loved films

    @Test func findsTheRightFilm() {
        let film = LetterboxdFilm(name: "Tide", year: 2020)
        let titles = [AlikeTitle(id: "tt1", type: "movie", name: "Tides", release: "2020"), AlikeTitle(id: "tt2", type: "movie", name: "Tide", release: "1990"),
                      AlikeTitle(id: "tt3", type: "movie", name: "Tide", release: "2021")]
        #expect(LetterboxdFinder.pick(film, from: titles)?.id == "tt3")
        #expect(LetterboxdFinder.pick(film, from: Array(titles.prefix(2))) == nil)
        #expect(LetterboxdFinder.address("Either/Or & more?")?.absoluteString
            == "https://v3-cinemeta.strem.io/catalog/movie/top/search=Either%2FOr%20%26%20more%3F.json")
    }
}

@MainActor
struct LetterboxdFilmsTests {
    private let folder = FileManager.default.temporaryDirectory.appending(path: "letterboxd-\(UUID().uuidString)", directoryHint: .isDirectory)
    private let someone = LetterboxdProfile(username: "Marlow_7", name: "Marlow Finch")

    private static let answers: PublicList.Fetch = { address in
        if address.absoluteString == "https://letterboxd.com/marlow_7/rss/" {
            return (200, Data("""
            <rss xmlns:letterboxd="https://letterboxd.com"><channel><item><guid>letterboxd-watch-1</guid><pubDate>Tue, 1 Dec 2026 20:00:00 +1300</pubDate>
            <letterboxd:filmTitle>Tide</letterboxd:filmTitle><letterboxd:filmYear>2020</letterboxd:filmYear><letterboxd:memberRating>4.5</letterboxd:memberRating>
            </item></channel></rss>
            """.utf8))
        }
        if address.path().contains("search=Tide") { return (200, Data(#"{"metas": [{"id": "tt3", "type": "movie", "name": "Tide", "releaseInfo": "2020"}]}"#.utf8)) }
        return (404, Data())
    }

    @Test func theFilmsStayWithTheirOwner() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let first = Letterboxd(folder: folder, fetch: Self.answers)
        await first.refresh()
        #expect(first.films.diary.films.isEmpty)        // nobody is signed in
        first.keep(someone)
        await first.refresh()
        #expect(first.films.film("Tide", release: "2020")?.rating == 4.5)
        #expect(first.loved.map(\.id) == ["tt3"])

        let next = Letterboxd(folder: folder, fetch: { _ in throw URLError(.notConnectedToInternet) })
        await next.refresh()
        #expect(next.films.film("Tide", release: "2020")?.rating == 4.5)
        #expect(next.loved.map(\.id) == ["tt3"])
        await next.rate("Tide", 2020, 2)
        #expect(Letterboxd(folder: folder).profile == someone)
        #expect(next.films.film("Tide", release: "2020")?.rating == 2)
        next.keep(LetterboxdProfile(username: "other", name: "Other"))
        #expect(next.films.diary.films.isEmpty && next.loved.isEmpty)
        #expect(!FileManager.default.fileExists(atPath: folder.appending(path: "Diary.json").path()))
    }

    @Test func aWrongFileChangesNothing() async {
        defer { try? FileManager.default.removeItem(at: folder) }
        let letterboxd = Letterboxd(folder: folder, fetch: Self.answers)
        letterboxd.keep(someone)
        await letterboxd.refresh()
        #expect(await letterboxd.bringIn(Data("something else".utf8)) == false)
        #expect(letterboxd.films.diary.films.count == 1)
    }

    // MARK: The film's page

    @Test func onlyFilmsOfIMDbHaveAPage() {
        #expect(LetterboxdVisit.Film(id: "tt0111161", name: "", year: nil).page?.absoluteString == "https://letterboxd.com/imdb/tt0111161/")
        for id in ["kitsu:12", "tt12/..", "", "tmdb:278"] { #expect(LetterboxdVisit.Film(id: id, name: "", year: nil).page == nil) }
    }

    @Test func readsTheViewersOwnStars() async throws {
        func stars(_ now: String, _ most: String) -> String { "<div class=\"rateit-range\" aria-valuenow=\"\(now)\" aria-valuemax=\"\(most)\"></div>" }
        #expect(try await rating("<section id=\"userpanel\">\(stars("7", "10"))</section>") == 3.5)
        #expect(try await rating("<ul class=\"actions-panel\">\(stars("3.5", "5"))</ul>") == 3.5)
        #expect(try await rating("<section id=\"userpanel\">\(stars("0", "10"))</section>") == nil)
        #expect(try await rating("<form class=\"review\">\(stars("8", "10"))</form>") == nil)        // still being written
        #expect(try await rating("<section id=\"userpanel\">\(stars("80", "100"))</section>") == nil)
        #expect(try await rating("<p>Nothing</p>") == nil)
    }

    private func rating(_ page: String) async throws -> Double? {
        let settings = WKWebViewConfiguration()
        settings.websiteDataStore = .nonPersistent()
        let view = WKWebView(frame: CGRect(x: 0, y: 0, width: 400, height: 400), configuration: settings)
        view.loadHTMLString("<html><body>\(page)<p id=\"end\"></p></body></html>", baseURL: nil)
        for _ in 0..<200 {
            if (try? await view.evaluateJavaScript("document.getElementById('end') !== null")) as? Bool == true { break }
            try await Task.sleep(for: .milliseconds(50))
        }
        return await LetterboxdVisit.rating(view)
    }
}
