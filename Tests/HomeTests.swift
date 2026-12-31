import Foundation
import SwiftUI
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

    /// The next rows on the page are asked for with the one that comes into sight, and never all of them.
    @Test func rowsAreAskedForBeforeTheyAreInSight() {
        let board = ["a", "b", "c", "d", "e"].map { row($0, .waiting) }
        let usual = HomeShown(HomeNow(board: board), before: nil).rows
        #expect(HomeShown.ahead(of: "a", in: usual) == [1, 2])
        #expect(HomeShown.ahead(of: nil, in: usual, count: 3) == [0, 1, 2])
        #expect(HomeShown.ahead(of: "e", in: usual).isEmpty && HomeShown.ahead(of: "gone", in: usual).isEmpty)
        // The viewer's order counts, not the core's.
        let own = HomeShown(HomeNow(board: board, order: HomeOrder(ids: ["d", "a", "e", "b", "c"])), before: nil).rows
        #expect(HomeShown.ahead(of: "d", in: own) == [0, 4])
        // Those that are there or on their way bring in no others.
        let some = HomeShown(HomeNow(board: [board[0], row("b", .loading), row("c", .ready, ["1"]), board[3], board[4]]), before: nil).rows
        #expect(HomeShown.ahead(of: "a", in: some).isEmpty && HomeShown.ahead(of: "b", in: some) == [3])
        // One that is only remembered has no place yet.
        #expect(HomeShown.ahead(of: nil, in: HomeShown(HomeNow(), before: HomeShown(HomeNow(board: [row("a", .ready, ["1"])]), before: nil)).rows).isEmpty)
    }

    /// Nothing comes in above what someone looks at.
    @Test @MainActor func lateRowsGoBelowWhatWasInSight() {
        let seen = SeenRows(), usual = HomeOrder()
        #expect(seen.order(["a", "b", "c", "d"], arranged: usual) == ["a", "b", "c", "d"])
        for id in ["a", "b"] { seen.came(id, in: ["a", "b", "c", "d"], arranged: usual) }
        let late = ["a", "coming", "b", "c", "made", "d"], shown = seen.order(late, arranged: usual)
        #expect(shown == ["a", "b", "coming", "c", "made", "d"])
        // Whoever goes on down and back up finds them where they were, and one that is gone just goes.
        seen.left("a")
        for id in ["coming", "c"] { seen.came(id, in: shown, arranged: usual) }
        #expect(seen.order(["x"] + late, arranged: usual) == ["a", "b", "coming", "c", "x", "made", "d"])
        #expect(seen.order(["a", "coming", "c", "d"], arranged: usual) == ["a", "coming", "c", "d"])
        // The viewer's own order counts at once.
        #expect(seen.order(["d", "c", "b", "a"], arranged: HomeOrder(ids: ["d", "c", "b", "a"])) == ["d", "c", "b", "a"])
        seen.startAgain()
        #expect(seen.order(late, arranged: usual) == late)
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

    @Test func theViewersOrderComesFirst() {
        let board = [row("a", .ready, ["1"]), row("files", .ready, ["f"], type: "other"), row("b", .ready, ["2"]), row("c", .ready, ["3"])]
        var now = HomeNow(board: board)
        let usual = HomeShown(now, before: nil).rows
        #expect(usual.map(\.id) == ["a", "b", "c", "files"])
        now.order.move("files", to: 0, in: usual)
        now.order.hidden = ["a"]
        let shown = HomeShown(now, before: nil)
        #expect(shown.rows.map(\.id) == ["files", "b", "c"])
        #expect(shown.featured?.id == "2")          // files aren't featured, wherever they are
        #expect(shown.rows.map(\.place) == [1, 2, 3])
        // One that is new comes after the one it usually comes after, and one that is gone keeps its place.
        now.board = [board[2], row("new", .ready, ["4"]), board[3]]
        #expect(HomeShown(now, before: nil).rows.map(\.id) == ["b", "new", "c"])
        now.order.move("c", to: 0, in: Array(usual[1...2]))
        now.board = board
        #expect(HomeShown(now, before: nil).rows.first?.id == "c")
        #expect(now.order.ids.count == 4)
        now.order.move("c", to: 9, in: usual)
        #expect(now.order.ids.first == "c")
    }

    @Test func theOrderIsReadBack() {
        let defaults = UserDefaults(suiteName: "HomeTests-\(UUID().uuidString)")!
        #expect(HomeOrder(from: defaults).isUsual)
        let order = HomeOrder(ids: ["b", "a"], hidden: ["c"], leadsWithNew: true, showsLibrary: false)
        order.save(to: defaults)
        #expect(HomeOrder(from: defaults) == order)
        // One that an older version saved.
        defaults.set(Data(#"{"ids": ["b"], "hidden": []}"#.utf8), forKey: HomeOrder.key)
        #expect(HomeOrder(from: defaults) == HomeOrder(ids: ["b"]))
        HomeOrder().save(to: defaults)
        #expect(defaults.object(forKey: HomeOrder.key) == nil)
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
        #expect(shown.wanted() == [Described(type: "series", id: "k", video: "k:1:2"), Described(type: "movie", id: "l"), Described(type: "movie", id: "1")])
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

    @Test func theViewerCanHaveSomethingNewAtTheTop() {
        var now = HomeNow(board: [row("a", .ready, ["k", "1", "2"])], kept: [kept("k")], about: [about("k"), about("1")])
        now.order.leadsWithNew = true
        let shown = HomeShown(now, before: nil)
        #expect(shown.featured?.id == "1")              // not what they are in the middle of
        #expect(shown.featuredCard?.kept == nil && shown.featuredCard?.playLabel == "Play")
        #expect(shown.keptCards.map(\.id) == ["k"])
        #expect(Set(shown.wanted().map(\.id)) == ["k", "1", "2"])
        #expect(shown.rowsBelow.first?.items.map(\.id) == ["k", "2"])
        // Without anything new it stays as it was.
        now.board = []
        #expect(HomeShown(now, before: nil).featured?.id == "k")
    }

    /// What someone goes on with stays the first, and what isn't known yet isn't among the others.
    @Test func othersStandBesideTheFeaturedTitle() {
        var now = HomeNow(board: [row("a", .ready, ["1", "2", "3", "4", "5", "6"])], kept: [kept("k")],
                          about: [about("k"), about("1"), about("2", .loading), about("3", background: false), about("4"), about("6")])
        let shown = HomeShown(now, before: nil)
        #expect(shown.featured?.id == "k" && shown.otherCards.map(\.title.id) == ["1", "4"])
        #expect(shown.otherCards.allSatisfy { $0.title.background != nil && !$0.isDeciding })
        // They are there from what was saved, too.
        #expect(HomeShown(HomeNow(kept: [kept("k")]), before: shown.lasting).otherCards.map(\.title.id) == ["1", "4"])
        now.kept = []
        let new = HomeShown(now, before: nil)
        #expect(new.featured?.id == "1" && new.otherCards.map(\.title.id) == ["4"])
        #expect(HomeShown(HomeNow(board: [row("a", .ready, ["1"])], about: [about("1")]), before: nil).otherCards.isEmpty)
    }

    @Test func whatWaitsInTheLibraryHasARow() {
        var now = HomeNow(board: [row("a", .ready, ["1"])], toWatch: [kept("w"), kept("s", season: 1)])
        #expect(HomeShown(now, before: nil).toWatch?.map(\.id) == ["w", "s"])
        #expect(HomeShown(now, before: nil).only(.films).toWatch?.map(\.id) == ["w"])
        now.order.showsLibrary = false
        #expect(HomeShown(now, before: nil).toWatch == [])
    }

    @Test func onlyTheFirstTwelveAreAskedAbout() {
        #expect(HomeShown(HomeNow(kept: (0..<20).map { kept("\($0)") }), before: nil).wanted().map(\.id) == (0..<12).map(String.init))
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

    // MARK: Films or series alone

    @Test func eachKindHasAFeaturedTitleOfItsOwn() {
        let board = [row("a", .ready, ["1", "2"]), row("b", .ready, ["8", "9"], type: "series")]
        var now = HomeNow(board: board, kept: [kept("k")], about: [about("k")])
        let films = HomeShown(now, before: nil).only(.films), series = HomeShown(now, before: nil).only(.series)
        #expect(films.featured?.id == "k" && films.rows.map(\.id) == ["a"] && films.kept.count == 1)
        #expect(series.featured?.id == "8" && series.rows.map(\.id) == ["b"] && series.kept.isEmpty)
        // Only what is looked at is asked about.
        #expect(HomeShown(now, before: nil).wanted().map(\.id) == ["k", "1", "2"])
        #expect(HomeShown(now, before: nil).wanted(alone: [.films]).map(\.id) == ["k", "1", "2"])
        #expect(HomeShown(now, before: nil).wanted(alone: [.series]).map(\.id) == ["k", "8", "9", "1", "2"])
        now.alone = [.series]
        now.about += [About(id: "8", type: "movie", state: .ready, inLibrary: false)]
        #expect(HomeShown(now, before: nil).about.count == 2)
    }

    // MARK: Numbers

    @Test func onlyWhatIsPopularHasNumbers() {
        let ten = (1...12).map(String.init)
        var other = row("c", .ready, ten)
        other.name = "New"
        let board = [other, row("a", .ready, ten), row("b", .ready, ten), row("d", .loading, type: "series"), row("e", .ready, ["1"], type: "series")]
        #expect(HomeShown.ranked(HomeShown(HomeNow(board: board), before: nil).rows) == ["a", "d"])
        #expect(HomeShown.ranked(HomeShown(HomeNow(board: [row("a", .ready, ["1", "2"])]), before: nil).rows).isEmpty)
        // The first one keeps its number below the card that shows it.
        #expect(HomeShown(HomeNow(board: [row("a", .ready, ten)]), before: nil).rowsBelow.first?.items.count == 12)
    }

    @Test(arguments: Theme.Name.allCases) @MainActor func everyThemeHasNumbers(name: Theme.Name) {
        Lettering.load(name)
        let area = CGRect(x: 0, y: 0, width: 180, height: 220)
        for number in 1...10 {
            let box = Numeral(number: number, family: Theme(name).lettering.family).path(in: area).boundingRect
            #expect(abs(box.height - area.height) < 1 && box.width > 40 && box.maxX <= area.maxX + 2, "\(number)")
        }
    }

    /// Digits that are made of parts had lines through them, where those lie over each other.
    @Test(arguments: Theme.Name.allCases) @MainActor func numbersHaveNoLinesInside(name: Theme.Name) throws {
        Lettering.load(name)
        let theme = Theme(name), size = CGSize(width: 180, height: 220), area = CGRect(origin: .zero, size: size)
        for number in 1...10 {
            let picture = ImageRenderer(content: OutlinedNumeral(number: number, theme: theme).frame(width: size.width, height: size.height).background(.red))
            let made = try #require(picture.cgImage), canvas = try #require(Cut.canvas(180, 220, isWhole: true))
            canvas.draw(made, in: area)
            let memory = try #require(canvas.data).assumingMemoryBound(to: UInt8.self), path = Numeral(number: number, family: theme.lettering.family).path(in: area)
            func tone(_ x: Int, _ y: Int) -> [Int] { (0..<3).map { Int(memory[y * canvas.bytesPerRow + x * 4 + $0]) } }
            var wrong = 0, inside = 0
            for y in stride(from: 4, to: 216, by: 2) {
                for x in stride(from: 4, to: 176, by: 2) where [(0, 0), (-3, 0), (3, 0), (0, -3), (0, 3)].allSatisfy({ path.contains(CGPoint(x: Double(x + $0.0) + 0.5, y: Double(y + $0.1) + 0.5)) }) {
                    inside += 1
                    if zip(tone(x, y), [theme.background.blue, theme.background.green, theme.background.red]).contains(where: { abs($0 - Int($1)) > 6 }) {
                        // The tip of a sharp corner from outside can lie between the four points around it.
                        let isDeep = (-6...6).allSatisfy { down in (-6...6).allSatisfy { path.contains(CGPoint(x: Double(x) + 0.5 + Double($0) / 4, y: Double(y) + 0.5 + Double(down) / 4)) } }
                        if isDeep { wrong += 1 }
                    }
                }
            }
            #expect(inside > 300 && wrong == 0, "\(number): \(wrong) of \(inside)")
        }
    }

    @Test(arguments: Theme.Name.allCases) @MainActor func bothDigitsOfTenAreBesideThePoster(name: Theme.Name) {
        Lettering.load(name)
        let poster = CGSize(width: 150, height: 225), ten = RankedPoster.numeral(10)
        let box = Numeral(number: 10, family: Theme(name).lettering.family).path(in: CGRect(x: 0, y: 0, width: poster.width * ten.width, height: poster.height - 4)).boundingRect
        #expect(poster.width * ten.seen > box.width * 0.8)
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
                      ("", "movie", "Films"), ("Filmmakers", "movie", "Filmmakers"), ("Something lighter", "movie", "Something lighter"),
                      ("Late night", "movie", "Late night"), ("Top 100", "movie", "Top 100 films"), ("Sci-Fi", "series", "Sci-Fi series")])
    func rowsHaveNamesForPeople(name: String, type: String, expected: String) { #expect(HomeWords.row(name, type: type) == expected) }

    @Test func theKindTellsRowsWithOneNameApart() {
        var films = row("a", .ready, ["1"]), series = row("b", .ready, ["2"], type: "series"), other = row("c", .ready, ["3"])
        (films.name, series.name, other.name) = ("Netflix", "Netflix ", "Late night")
        #expect(HomeShown(HomeNow(board: [films, series, other]), before: nil).rows.map(\.name) == ["Netflix films", "Netflix series", "Late night"])
        #expect(HomeShown(HomeNow(board: [films, other]), before: nil).rows.map(\.name) == ["Netflix", "Late night"])
    }

    @Test(arguments: [("118 min", "1 h 58 min"), ("126", "2 h 06 min"), ("1h 58min", "1 h 58 min"), ("2 hours", "2 h"), ("47 min", "47 min"),
                      ("1 hr 5 minutes", "1 h 05 min"), ("1:58:00", "1:58:00"), ("99999999999999999999", "99999999999999999999")])
    func lengthsAreInHours(text: String, expected: String) { #expect(HomeWords.runtime(text) == expected) }

    @Test func aStoryIsOnOneLine() {
        #expect(HomeWords.story("One line\n without  an end ") == "One line without an end")
        #expect(HomeWords.story(" \n") == nil)
    }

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
        #expect(HomeKept(title: title, about: more).next.background == more.background)
        #expect(HomeKept(title: title, about: more).film.detail == "S1 E2, Night Shift")
        more.video?.id = "k:1:1"
        #expect(HomeKept(title: title, about: more).still == nil)
        #expect(HomeKept(title: title).next.poster == poster && !HomeKept(title: title).isDeciding)
        more.state = .loading
        #expect(HomeKept(title: title, about: more).isDeciding)
    }
}
