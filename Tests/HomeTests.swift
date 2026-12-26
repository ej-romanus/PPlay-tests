import Foundation
import Testing
@testable import PPlay

struct HomeTests {
    private func poster(_ id: String, type: String = "movie") -> Poster { Poster(id: id, type: type, name: "Film \(id)", poster: URL(string: "https://films.example/\(id).jpg"), shape: .poster) }

    private func row(_ id: String, _ state: LoadState, _ items: [String] = [], type: String = "movie") -> BoardRow {
        BoardRow(id: id, name: "Popular", type: type, addon: "Films", state: state, problem: nil, items: items.map { poster($0) })
    }

    private func kept(_ id: String, video: String? = nil, season: Int? = nil, episode: Int? = nil, progress: Double = 0.4,
                      left: TimeInterval? = nil, new: Int = 0) -> KeptTitle {
        KeptTitle(id: id, type: season == nil ? "movie" : "series", name: "Kestrel Station", shape: .poster, video: video, season: season,
                  episode: episode, progress: progress, left: left, watched: false, newEpisodes: new)
    }

    private func about(_ id: String, type: String = "movie", _ state: LoadState = .ready, background: Bool = true, inLibrary: Bool = false,
                       video: About.Video? = nil) -> About {
        About(id: id, type: type, state: state, background: background ? URL(string: "https://films.example/\(id)-wide.jpg") : nil,
              inLibrary: inLibrary, video: video)
    }

    // MARK: Rows

    @Test func rowsKeepTheCoresOrder() {
        let before = HomeShown(HomeNow(board: [row("b", .ready, ["2"]), row("a", .ready, ["1"])]), before: nil)
        let now = HomeShown(HomeNow(board: [row("a", .waiting), row("c", .ready, ["3"]), row("b", .ready, ["4"])]), before: before)
        #expect(now.rows.map(\.id) == ["a", "c", "b"])
        #expect(now.rows.map(\.place) == [0, 1, 2])
        #expect(now.rows.map { $0.items.map(\.id) } == [["1"], ["3"], ["4"]])
        #expect(now.rows.map(\.isWaiting) == [true, false, false])
    }

    @Test(arguments: [LoadState.waiting, .loading, .failed]) func aRowWithoutAnAnswerShowsWhatWasSaved(state: LoadState) {
        let before = HomeShown(HomeNow(board: [row("a", .ready, ["1", "2"])]), before: nil).lasting
        #expect(HomeShown(HomeNow(board: [row("a", state)]), before: before).rows.first?.items.map(\.id) == ["1", "2"])
    }

    @Test func emptyRowsAndFailedOnesWithNothingSavedGo() {
        let before = HomeShown(HomeNow(board: [row("a", .ready, ["1"])]), before: nil)
        let now = HomeShown(HomeNow(board: [row("a", .empty), row("b", .failed), row("c", .ready), row("d", .loading)]), before: before)
        #expect(now.rows.map(\.id) == ["d"])
        #expect(now.rows.first?.items.isEmpty == true)
        #expect(now.rows.first?.place == 3)
    }

    @Test func savedRowsStandInUntilTheBoardIsOpen() {
        let before = HomeShown(HomeNow(board: [row("a", .ready, ["1"])]), before: nil)
        #expect(HomeShown(HomeNow(), before: before).rows.map(\.place) == [nil])
        #expect(HomeShown(HomeNow(givesRows: false), before: before).rows.isEmpty)
    }

    /// Such as "TorBox Torrents, other".
    @Test func rowsOfFilesComeLast() {
        let board = [row("files", .ready, ["f"], type: "other"), row("a", .loading), row("more files", .ready, ["g"], type: "other"), row("b", .loading, type: "series")]
        let early = HomeShown(HomeNow(board: board), before: nil)
        #expect(early.rows.map(\.id) == ["a", "b", "files", "more files"])
        #expect(early.rows.map(\.place) == [1, 3, 0, 2])
        #expect(early.featured == nil)          // the films are still on the way
        #expect(HomeShown(HomeNow(), before: early.lasting).rows.map(\.id) == ["files", "more files"])
        #expect(HomeShown(HomeNow(board: [board[0], row("a", .ready, ["1"])]), before: early).featured?.id == "1")
        #expect(HomeShown(HomeNow(board: [board[0]]), before: nil).featured?.id == "f")
    }

    @Test func aTitleIsInARowOnce() {
        #expect(HomeShown(HomeNow(board: [row("a", .ready, ["1", "2", "1"])]), before: nil).rows.first?.items.map(\.id) == ["1", "2"])
    }

    // MARK: The featured title

    @Test func whatIsBeingWatchedIsFeatured() {
        let now = HomeNow(board: [row("a", .ready, ["1"])], kept: [kept("k", video: "k:1:2", season: 1, episode: 2), kept("l")], about: [about("k", type: "series")])
        let shown = HomeShown(now, before: nil)
        #expect(shown.featured?.id == "k")
        #expect(shown.featured?.video == "k:1:2")
        #expect(shown.featured?.background == URL(string: "https://films.example/k-wide.jpg"))
        #expect(shown.wanted == [Described(type: "series", id: "k", video: "k:1:2"), Described(type: "movie", id: "l")])
        #expect(shown.rowsBelow == shown.rows)
    }

    @Test func orElseTheFirstPosterWithAWidePicture() {
        var now = HomeNow(board: [row("a", .loading), row("b", .ready, ["1", "2", "3"])])
        #expect(HomeShown(now, before: nil).featured?.id == "1")
        now.about = [about("1", .loading), about("2")]
        #expect(HomeShown(now, before: nil).featured?.id == "1")        // its answer is still on the way
        now.about = [about("1", background: false), about("2")]
        let shown = HomeShown(now, before: nil)
        #expect(shown.featured?.id == "2")
        #expect(shown.rowsBelow.last?.items.map(\.id) == ["1", "3"])
        now.about = [about("1", background: false), about("2", .failed), about("3", .empty)]
        #expect(HomeShown(now, before: nil).featured?.id == "1")
    }

    @Test func onlyTheFirstTwelveAreAskedAbout() {
        #expect(HomeShown(HomeNow(kept: (0..<20).map { kept("\($0)") }), before: nil).wanted.map(\.id) == (0..<12).map(String.init))
    }

    @Test func whatWasKnownOfATitleStaysUntilThereIsMore() {
        let video = About.Video(id: "k:1:2", title: "Night Shift")
        let title = kept("k", video: "k:1:2", season: 1, episode: 2)
        let before = HomeShown(HomeNow(kept: [title], about: [about("k", type: "series", video: video)]), before: nil)
        let loading = HomeShown(HomeNow(kept: [title], about: [about("k", type: "series", .loading, background: false, inLibrary: true)]), before: before)
        #expect(loading.about.first?.background != nil)
        #expect(loading.about.first?.inLibrary == true)
        let ready = HomeShown(HomeNow(kept: [title], about: [about("k", type: "series")]), before: before)
        #expect(ready.about.first?.video == video)
    }

    // MARK: Accounts

    @Test func anotherAccountStartsWithNothing() {
        let one = HomeShown.owner(email: "one@example.com"), two = HomeShown.owner(email: "two@example.com")
        #expect(one != two && !one.contains("example"))
        let before = HomeShown(HomeNow(owner: one, board: [row("a", .ready, ["1"])]), before: nil)
        #expect(HomeShown(HomeNow(owner: one), before: before).rows.count == 1)
        #expect(HomeShown(HomeNow(owner: nil), before: before).rows.count == 1)      // still signing in
        #expect(HomeShown(HomeNow(owner: two), before: before).rows.isEmpty)
        #expect(HomeShown(HomeNow(owner: HomeShown.guest), before: before).rows.isEmpty)
    }

    // MARK: The file

    @Test func whatWasShownIsReadBack() throws {
        let file = URL.temporaryDirectory.appending(path: "\(UUID().uuidString)/Home.json")
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        #expect(HomeShown(file: file) == nil)
        let now = HomeNow(board: [row("a", .ready, ["1"]), row("b", .loading)], kept: [kept("k")], about: [about("k")])
        let shown = HomeShown(now, before: nil).lasting
        #expect(shown.rows.map(\.id) == ["a"])
        try shown.write(to: file)
        #expect(HomeShown(file: file) == shown)
    }

    @Test func aDamagedOrOlderFileCountsAsNone() throws {
        let file = URL.temporaryDirectory.appending(path: "\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: file) }
        try Data(#"{"version": 1, "rows": ["#.utf8).write(to: file)
        #expect(HomeShown(file: file) == nil)
        var shown = HomeShown()
        shown.version = 0
        try shown.write(to: file)
        #expect(HomeShown(file: file) == nil)
    }

    // MARK: Words

    @Test(arguments: [("Popular", "movie", "Popular films"), ("Popular", "series", "Popular series"), ("Popular movies", "movie", "Popular movies"),
                      ("TV of the week", "series", "TV of the week"), ("Popular", "anime", "Popular, anime"), ("Anime", "anime", "Anime"),
                      ("", "movie", "Films"), ("Filmmakers", "movie", "Filmmakers films")])
    func rowsHaveNamesForPeople(name: String, type: String, expected: String) { #expect(HomeWords.row(name, type: type) == expected) }

    @Test(arguments: [("118 min", "1 h 58 min"), ("126", "2 h 06 min"), ("1h 58min", "1 h 58 min"), ("2 hours", "2 h"), ("47 min", "47 min"),
                      ("1 hr 5 minutes", "1 h 05 min"), ("1:58:00", "1:58:00"), ("99999999999999999999", "99999999999999999999")])
    func lengthsAreInHours(text: String, expected: String) { #expect(HomeWords.runtime(text) == expected) }

    @Test(arguments: [
        ("Nineteen years of calling out. Tonight, an answer.", "Nineteen years of calling out."),
        ("Dr. J. Smith goes home. He stays.", "Dr. J. Smith goes home."), ("Who?! Nobody knows.", "Who?!"),
        ("Wait... what? Yes.", "Wait... what?"), ("It costs 3.50 now. Cheap.", "It costs 3.50 now."),
        ("He said “no.” Then he left.", "He said “no.”"), ("One line\n without an end", "One line without an end"),
        ("海が消えた。町は残った。", "海が消えた。"), ("Set in the U.S. Army. Then war.", "Set in the U.S. Army."), ("...", "..."), ("Room No. 9 is locked. Why?", "Room No. 9 is locked."),
    ])
    func theLineIsTheFirstSentence(text: String, expected: String) { #expect(HomeWords.firstSentence(text) == expected) }

    @Test func factsAreGenreLengthAndYear() {
        var title = about("1")
        #expect(HomeWords.facts(title).isEmpty)
        (title.genres, title.runtime, title.release) = (["Mystery", "Drama"], "118 min", "2025")
        #expect(HomeWords.facts(title) == ["Mystery", "1 h 58 min", "2025"])
        (title.seasons, title.release) = (2, "2019-2023")
        #expect(HomeWords.facts(title) == ["Mystery", "2 seasons", "2019"])
        title.rating = "8"
        let featured = HomeFeatured(title: TitleRef(type: "series", id: "1", name: "One"), about: title)
        #expect(featured.imdb == "8.0")
        #expect(HomeFeatured(title: featured.title).imdb == nil)
    }

    @Test func aCardSaysWhereTheViewerIs() {
        let card = HomeKept(title: kept("k", video: "k:1:2", season: 1, episode: 2, left: 29 * 60))
        #expect(card.detail == "S1 E2, 29 min left")
        #expect(card.spoken == "Kestrel Station, season 1 episode 2, 29 minutes left")
        #expect(card.playLabel == "Continue S1 E2")
        #expect(HomeKept(title: kept("k", season: 1, episode: 2)).detail == "S1 E2")
        // Every season is a title of its own on sites for anime.
        let anime = HomeKept(title: kept("k", video: "kitsu:7442:5", episode: 5))
        #expect(anime.detail == "E5" && anime.playLabel == "Continue E5" && anime.spoken.contains("episode 5") && !anime.spoken.contains("season"))
        #expect(HomeKept(title: kept("k", left: 61 * 60)).spoken == "Kestrel Station, 1 hour 1 minute left")
        #expect(HomeKept(title: kept("k")).detail == nil)
    }

    @Test func aNewEpisodeIsLookedUpOnlyWhenTheLastOneIsDone() {
        let done = HomeKept(title: kept("k", video: "k:1:2", season: 1, episode: 2, progress: 0, new: 1))
        #expect(done.detail == "New episode" && done.next.video == nil && done.playLabel == "Play")
        let next = HomeKept(title: kept("k", video: "k:1:3", season: 1, episode: 3, progress: 0.0000004, new: 1))
        #expect(next.next.video == "k:1:3" && next.playLabel == "Play S1 E3")
        let halfway = HomeKept(title: kept("k", video: "k:1:2", season: 1, episode: 2, new: 2))
        #expect(halfway.detail == "2 new episodes" && halfway.next.video == "k:1:2" && halfway.playLabel == "Continue S1 E2")
    }

    @Test func aCardShowsTheEpisodeAndOrElseTheFilmAndOrElseThePoster() {
        let still = URL(string: "https://films.example/still.jpg"), poster = URL(string: "https://films.example/poster.jpg")
        var title = kept("k", video: "k:1:2", season: 1, episode: 2)
        title.poster = poster
        var more = about("k", type: "series", video: About.Video(id: "k:1:2", title: "Night Shift", thumbnail: still))
        #expect(HomeKept(title: title, about: more).still?.given == still)
        // What stands in when nothing is there.
        #expect(HomeKept(title: title, about: more).picture == more.background)
        #expect(HomeKept(title: title, about: more).film.detail == "S1 E2, Night Shift")
        more.video?.id = "k:1:1"
        #expect(HomeKept(title: title, about: more).still == nil)
        #expect(HomeKept(title: title, about: more).picture == more.background)
        #expect(HomeKept(title: title).picture == poster)
        more.state = .loading
        #expect(HomeKept(title: title, about: more).picture == nil)
    }
}
