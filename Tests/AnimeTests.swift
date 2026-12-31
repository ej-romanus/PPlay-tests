import Foundation
import Testing
@testable import PPlay

/// Stands in for the two public lists. It counts what it is asked.
private final class Lists: @unchecked Sendable {
    private let lock = NSLock()
    private var addresses: [String] = []
    private var _status = 200
    private var _now = Date(timeIntervalSince1970: 1_800_000_000)

    var asked: [String] { lock.withLock { addresses } }
    var status: Int { get { lock.withLock { _status } } set { lock.withLock { _status = newValue } } }
    var now: Date { get { lock.withLock { _now } } set { lock.withLock { _now = newValue } } }

    func answer(_ address: URL) -> (status: Int, answer: Data) {
        lock.withLock {
            addresses.append(address.absoluteString)
            let text = switch address.host() {
            case "arm.haglund.dev": address.absoluteString.contains("tt2560140") ? Self.seasons : address.path().hasSuffix("/ids") ? Self.one : "null"
            default: Self.releases
            }
            return (_status, Data(text.utf8))
        }
    }

    static let one = #"{"anilist": 16498, "myanimelist": 16498, "kitsu": 7442, "imdb": "tt2560140", "media": "TV", "thetvdb-season": 1}"#
    static let seasons = """
        [\(one), {"anilist": 20958, "myanimelist": 25777, "kitsu": 8671, "imdb": "tt2560140", "media": "TV", "thetvdb-season": 2},
         {"anilist": 99147, "kitsu": 13569, "imdb": "tt2560140", "media": "TV", "thetvdb-season": 3},
         {"anilist": 104578, "kitsu": 41982, "imdb": "tt2560140", "media": "TV", "thetvdb-season": 3},
         {"anilist": null, "kitsu": 1, "imdb": "tt2560140", "media": "SPECIAL", "thetvdb-season": 0}]
        """
    /// Shaped as open-source clients of SeaDex read it. The names are invented.
    static let releases = """
        {"items": [
          {"alID": 16498, "expand": {"trs": [
            {"infoHash": "0123456789ABCDEF0123456789abcdef01234567", "releaseGroup": "Paper Lantern", "isBest": true, "tags": ["Dual Audio"],
             "files": [{"length": 4831838208, "name": "Season 1/[Paper Lantern] Wall - 01 (BD 1080p HEVC FLAC) [1A2B3C4D].mkv"},
                       {"length": 9000, "name": "Season 1/notes.txt"}]},
            {"infoHash": "<redacted>", "releaseGroup": "KITE", "isBest": false, "tags": [],
             "files": [{"length": 1503238553, "name": "Wall.S01E01.1080p.BluRay.x265-KITE.mkv"}]},
            {"infoHash": "<redacted>", "releaseGroup": "Ruined", "isBest": true, "tags": ["Broken"], "files": []}]}},
          {"alID": 20958, "expand": {"trs": [
            {"infoHash": "ffffffffffffffffffffffffffffffffffffffff", "releaseGroup": "Second", "isBest": true, "tags": null,
             "files": [{"length": 734003200, "name": "[Second] Wall S2 - 01 (WEB 720p).mkv"}]}]}},
          {"alID": 5, "expand": {}}, 7]}
        """
}

private func source(_ file: String? = nil, _ description: String? = nil, size: Int64? = nil, hashes: [String] = [], name: String = "Cloud", id: String = "a",
                    kind: Source.Kind = .link) -> Source {
    Source(id: id, kind: kind, name: name, description: description, file: file, size: size, hashes: hashes)
}

struct AnimeNumberTests {
    @Test func readsTheIdsThatSitesUse() {
        func said(_ id: String) -> String? { AnimeNumber(id).map { "\($0.key) \($0.season.map(String.init) ?? "-")" } }
        #expect(said("tt2560140:3:5") == "imdb:tt2560140 3")
        #expect(said("tt5311514") == "imdb:tt5311514 -")
        #expect(said("tt2560140:0:1") == "imdb:tt2560140 0")
        #expect(said("tmdb:1429:2:5") == "tmdb:1429 2")
        #expect(said("kitsu:7442:5") == "kitsu:7442 -")
        #expect(said("kitsu:7442") == "kitsu:7442 -")
        #expect(said("mal:16498:12") == "mal:16498 -")
        for odd in ["", "tt", "ttx1", "tt١٢٣", "kitsu:", "kitsu", "imdb:12", "yt_id:abc:1", "kitsu:12a", "tt12/..", "home:12:1"] { #expect(AnimeNumber(odd) == nil) }
    }
}

struct AnimeSequelTests {
    /// Kitsu's answer about what comes after 7442, and nothing after 8671.
    private static func kitsu(_ address: URL) -> String {
        guard address.path().contains("/7442/") else { return #"{"data": []}"# }
        return #"""
            {"data": [{"id": "1", "type": "mediaRelationships"}], "included": [
              {"id": "7999", "type": "anime", "attributes": {"subtype": "movie"}}, {"id": "8671", "type": "anime", "attributes": {"subtype": "TV"}}]}
            """#
    }

    private static func arm(_ address: URL) -> String {
        address.absoluteString.contains("source=kitsu&id=8671") || address.absoluteString.contains("source=myanimelist&id=25777")
            ? #"{"anilist": 20958, "myanimelist": 25777, "kitsu": 8671}"# : Lists.one
    }

    private func sequel() -> AnimeSequel {
        let folder = URL.temporaryDirectory.appending(path: "sequel-\(UUID().uuidString)")
        let fetch: PublicList.Fetch = { (200, Data(($0.host() == "kitsu.io" ? Self.kitsu($0) : Self.arm($0)).utf8)) }
        return AnimeSequel(file: folder.appending(path: "sequels.json"), fetch: fetch,
                           index: AnimeIndex(file: folder.appending(path: "index.json"), fetch: fetch))
    }

    @Test func findsTheNextSeasonOnTheSameSite() async {
        let sequel = sequel()
        #expect(await sequel.after("kitsu:7442") == "kitsu:8671", "not the film between them")
        #expect(await sequel.after("mal:16498") == "mal:25777")
        #expect(await sequel.after("anilist:16498") == "anilist:20958")
        #expect(await sequel.after("mal:25777") == nil)
        #expect(await sequel.after("tt2560140") == nil, "all seasons are in one series there")
    }

    @Test func oddAnswersAreNoAnswer() {
        #expect(AnimeSequel.read(Data("[]".utf8)) == nil)
        #expect(AnimeSequel.read(Data(#"{"errors": []}"#.utf8)) == nil)
        #expect(AnimeSequel.read(Data(#"{"data": [], "included": [{"id": "x", "type": "anime", "attributes": {"subtype": "TV"}}]}"#.utf8)) == 0)
    }
}

struct AnimeIndexTests {
    private let lists = Lists()
    private let file = URL.temporaryDirectory.appending(path: "anime-\(UUID().uuidString)/index.json")

    private func index() -> AnimeIndex { AnimeIndex(file: file, fetch: { [lists] in lists.answer($0) }, now: { [lists] in lists.now }) }

    @Test func idsOfSitesForAnimeSpeakForThemselves() async {
        #expect(await index().isAnime(video: "kitsu:7442:5", genres: []))
        #expect(await index().isAnime(video: "mal:16498:5", genres: ["Drama"]))
        #expect(await !index().isAnime(video: "home:3:1", genres: ["Animation"]))
        #expect(lists.asked.isEmpty)
    }

    @Test func onlyDrawnTitlesAreAskedAbout() async {
        let index = index()
        #expect(await !index.isAnime(video: "tt2560140:1:1", genres: ["Drama"]))
        #expect(await !index.isAnime(video: "tt2560140:1:1", genres: []))
        #expect(lists.asked.isEmpty)
        #expect(await index.isAnime(video: "tt2560140:1:1", genres: ["Action", "Animation"]))
        #expect(await index.isAnime(video: "tt2560140:4:9", genres: ["animation"]))
        #expect(lists.asked == ["https://arm.haglund.dev/api/v2/imdb?id=tt2560140&include=anilist,myanimelist,kitsu,imdb,media,thetvdb-season"])
        // A cartoon that isn't anime.
        #expect(await !index.isAnime(video: "tt0114709", genres: ["Animation"]))
        #expect(await index.entries(for: "tt0114709", genres: ["Animation"]) == [])
        #expect(lists.asked.count == 2)
    }

    @Test func answersStayForAWeekAndOffline() async {
        #expect(await index().isAnime(video: "tt2560140:1:1", genres: ["Animation"]))
        lists.status = 503
        // From the device, also without the genres.
        #expect(await index().isAnime(video: "tt2560140:1:2", genres: []))
        #expect(lists.asked.count == 1)
        lists.now += 8 * 24 * 3600
        let index = index()
        #expect(await index.isAnime(video: "tt2560140:1:2", genres: ["Animation"]))
        #expect(await index.isAnime(video: "tt2560140:1:3", genres: ["Animation"]))
        #expect(lists.asked.count == 2)        // it had trouble, so it is left alone for a while
        #expect(await index.entries(for: "tt1:1:1", genres: ["Animation"]) == nil)
        #expect(lists.asked.count == 2)
        lists.now += 3600
        lists.status = 200
        #expect(await index.entries(for: "tt1:1:1", genres: ["Animation"]) == [])
    }

    @Test func readsEverySeasonAndOneEntry() {
        let seasons = AnimeIndex.read(Data(Lists.seasons.utf8))
        #expect(seasons?.count == 5)
        #expect(seasons?.first == AnimeEntry(anilist: 16498, mal: 16498, kitsu: 7442, imdb: "tt2560140", media: "TV", season: 1))
        #expect(seasons?.last == AnimeEntry(kitsu: 1, imdb: "tt2560140", media: "SPECIAL"))
        #expect(AnimeIndex.read(Data(Lists.one.utf8))?.count == 1)
        #expect(AnimeIndex.read(Data("null".utf8)) == [])
        #expect(AnimeIndex.read(Data("<html>".utf8)) == nil)
    }

    @Test func aSeasonInTwoPartsHasTwoEntries() throws {
        let seasons = try #require(AnimeIndex.read(Data(Lists.seasons.utf8)))
        func near(_ id: String, _ entries: [AnimeEntry]) -> Set<Int>? { AnimeNumber(id).map { ReleaseLibrary.near(entries, $0) } }
        #expect(near("tt2560140:3:15", seasons) == [99147, 104578])
        #expect(near("tt2560140:9:1", seasons) == [])
        #expect(near("tt2560140", seasons) == [])        // not one of them is a film
        #expect(near("tt2560140:9:1", [seasons[0]]) == [16498])        // one long run
        #expect(near("kitsu:7442:3", [seasons[0]]) == [16498])
    }
}

struct ReleaseTests {
    private let lists = Lists()
    private let folder = URL.temporaryDirectory.appending(path: "releases-\(UUID().uuidString)", directoryHint: .isDirectory)

    private func library() -> ReleaseLibrary {
        let fetch: PublicList.Fetch = { [lists] in lists.answer($0) }, now: @Sendable () -> Date = { [lists] in lists.now }
        return ReleaseLibrary(index: AnimeIndex(file: folder.appending(path: "index.json"), fetch: fetch, now: now),
                              file: folder.appending(path: "releases.json"), fetch: fetch, now: now)
    }

    @Test func readsWhatIsListed() throws {
        let releases = try #require(AnimeRelease.read(Data(Lists.releases.utf8)))
        #expect(releases.map(\.group) == ["Paper Lantern", "KITE", "Second"])        // the broken one is left out
        #expect(releases.map(\.isBest) == [true, false, true])
        #expect(releases[0].hash == "0123456789abcdef0123456789abcdef01234567")
        #expect(releases[1].hash == nil)
        #expect(releases[0].files == [AnimeRelease.File(name: "[Paper Lantern] Wall - 01 (BD 1080p HEVC FLAC) [1A2B3C4D].mkv", size: 4_831_838_208)])
        #expect(AnimeRelease.read(Data(#"{"items": []}"#.utf8)) == [])
        for odd in ["", "[]", "null", #"{"message": "Something went wrong."}"#] { #expect(AnimeRelease.read(Data(odd.utf8)) == nil) }
    }

    @Test func recognisesACopyByItsHashFileSizeOrMaker() async throws {
        let advice = try #require(await library().advice(for: "tt2560140:1:1", genres: ["Animation"]))
        #expect(advice.rank(of: source(hashes: ["aa", "0123456789abcdef0123456789abcdef01234567"])) == .best)
        #expect(advice.rank(of: source(hashes: ["ffffffffffffffffffffffffffffffffffffffff"])) == .best)
        #expect(advice.rank(of: source("Wall.S01E01.1080p.BluRay.x265-KITE.mkv")) == .good)
        #expect(advice.rank(of: source(nil, "Wall S1\n📄 [Paper Lantern] Wall - 01 (BD 1080p HEVC FLAC) [1A2B3C4D].mkv\n💾 4.5 GB")) == .best)
        #expect(advice.rank(of: source("01.mkv", size: 1_503_238_553)) == .good)
        // Another episode, that SeaDex's list of files doesn't have.
        #expect(advice.rank(of: source("[Paper Lantern] Wall - 02 (BD 1080p HEVC FLAC) [99999999].mkv")) == .best)
        #expect(advice.rank(of: source("Wall.S01E07.1080p.BluRay.x265-KITE.mkv")) == .good)
        // The same people, but another copy.
        #expect(advice.rank(of: source("[Paper Lantern] Wall - 02 (BD 720p).mkv")) == nil)
        #expect(advice.rank(of: source("Wall.S01E07.1080p.WEB-DL.x265-KITE.mkv")) == nil)
        // The best of the second season says nothing about this one.
        #expect(advice.rank(of: source("[Second] Wall - 02 (WEB 720p).mkv")) == nil)
        #expect(advice.rank(of: source("Wall.S01E01.1080p.BluRay.x265-KITEFLY.mkv")) == nil)
        #expect(advice.rank(of: source("Wall.S01E01.1080p.WEB.x264-Other.mkv", "Something", size: 1000)) == nil)
    }

    @Test func asksOnceForAllSeasonsOfASeries() async throws {
        let library = library()
        #expect(await library.advice(for: "tt2560140:3:1", genres: ["Animation"]) != nil)
        #expect(await library.advice(for: "tt2560140:3:2", genres: ["Animation"]) != nil)
        #expect(await library.advice(for: "tt2560140:1:1", genres: ["Animation"]) != nil)
        #expect(lists.asked.count == 2)
        let address = try #require(lists.asked.last.flatMap(URL.init(string:))), query = URLComponents(url: address, resolvingAgainstBaseURL: true)?.queryItems
        #expect(address.host() == "seadex.moe" && address.path() == "/api/collections/entries/records")
        // The season that is wanted comes first.
        #expect(query?.first { $0.name == "filter" }?.value == "alID=99147||alID=104578||alID=16498||alID=20958")
        #expect(query?.first { $0.name == "expand" }?.value == "trs")
    }

    @Test func saysNothingAboutWhatIsntAnimeOrWhenTheSiteIsDown() async {
        #expect(await library().advice(for: "tt0111161", genres: ["Drama"]) == nil)
        #expect(await library().advice(for: "home:1", genres: ["Animation"]) == nil)
        #expect(lists.asked.isEmpty)
        #expect(await library().advice(for: "tt0114709", genres: ["Animation"]) == nil)
        #expect(lists.asked.count == 1)
        lists.status = 500
        #expect(await library().advice(for: "tt2560140:1:1", genres: ["Animation"]) == nil)
    }

    @MainActor @Test func theScreensHearOfItOnce() async {
        let advice = AnimeAdvice(library: library())
        #expect(advice.known(for: "tt2560140:1:1") == nil)
        #expect(await advice.ask("tt2560140:1:1", genres: ["Animation"]))
        #expect(advice.known(for: "tt2560140:1:1") != nil)
        #expect(await !advice.ask("tt2560140:1:1", genres: ["Animation"]))
        #expect(advice.known(for: nil) == nil)
    }
}

struct AdvisedSourcesTests {
    private let screen = Screen()

    private func sources(_ items: [Source], last: String? = nil, state: LoadState = .ready) -> Sources {
        Sources(video: "tt2560140:1:1", groups: [Sources.Group(id: "a", addon: "Cloud", state: state, items: items)], last: last, lastWaits: false)
    }

    private func advice() throws -> ReleaseAdvice {
        let releases = try #require(AnimeRelease.read(Data(Lists.releases.utf8)))
        return try #require(ReleaseAdvice(releases, near: [16498]))
    }

    private let large = source("Wall.S01E01.2160p.AI.Upscaled.HDR10.HEVC-Loud.mkv", size: 20 << 30, id: "large")
    private let good = source("Wall.S01E01.1080p.BluRay.x265-KITE.mkv", size: 3 << 30, id: "good")
    private let plain = source("Wall.S01E01.1080p.WEB.x264-Other.mkv", size: 2 << 30, id: "plain")
    private let best = source("[Paper Lantern] Wall - 01 (BD 1080p HEVC FLAC) [1A2B3C4D].mkv", size: 4 << 30, id: "best")

    @Test func whatSeaDexRecommendsLeadsBestQuality() throws {
        let items = sources([large, plain, good, best])
        func order(_ taste: SourceTaste) -> [String] { SourceChooser.ranked(items, on: screen, taste: taste).map(\.id) }
        #expect(order(SourceTaste(aim: .quality)) == ["best", "good", "plain", "large"])
        #expect(order(SourceTaste(aim: .quality, advice: try advice())) == ["best", "good", "plain", "large"])
        #expect(order(SourceTaste(aim: .compatibility, advice: try advice())) == order(SourceTaste(aim: .compatibility)))
        let list = SourceChooser.listed(items, on: screen, taste: SourceTaste(aim: .quality, advice: try advice()))
        #expect(list.quality == "best")
        #expect(list.all.map { $0.advice?.name } == ["Best on SeaDex", "Listed on SeaDex", nil, nil])
    }

    @Test func theLastSourceAndWhatPlaysAtAllComeFirst() throws {
        let taste = SourceTaste(aim: .quality, keepsLast: true, advice: try advice())
        #expect(SourceChooser.ranked(sources([best, plain], last: "plain"), on: screen, taste: taste).first?.id == "plain")
        var waiting = best
        waiting.name = "[RD download] Cloud"
        #expect(SourceChooser.ranked(sources([waiting, plain]), on: screen, taste: taste).first?.id == "plain")
    }

    @Test func theBestCopyIsntWaitedPast() throws {
        let taste = SourceTaste(aim: .quality, advice: try advice()), asking = sources([best, large], state: .loading)
        let first = try #require(SourceChooser.ranked(asking, on: screen, taste: taste).first)
        #expect(SourceChooser.isSettled(asking, with: first, taste: taste))
        let other = sources([large, good], state: .loading), next = try #require(SourceChooser.ranked(other, on: screen, taste: taste).first)
        #expect(next.id == "good")
        #expect(!SourceChooser.isSettled(other, with: next, taste: taste))
    }

    @Test func anOldCopyWithoutAHardwareDecoderMayLead() throws {
        let old = source("Wall.S01E03.1080p.BluRay.Hi10P.x264-KITE.mkv", size: 3 << 30, id: "old")
        let items = sources([plain, old]), first = SourceChooser.ranked(items, on: screen, taste: SourceTaste(aim: .quality, advice: try advice())).first
        #expect(first?.facts.isHeavy == true)
        #expect(first?.id == "old")
        #expect(SourceChooser.ranked(items, on: screen, taste: SourceTaste(aim: .quality)).first?.id == "plain")
    }
}

struct AnimeCountsTests {
    private let folder = URL.temporaryDirectory.appending(path: "counts-\(UUID().uuidString)", directoryHint: .isDirectory)

    private func episodes(_ season: Int, _ numbers: ClosedRange<Int>) -> [Episode] {
        numbers.map { Episode(id: "tt2560140:\(season):\($0)", title: "Wall \($0)", season: season, episode: $0, released: Date(timeIntervalSince1970: 0),
                              watched: false, upcoming: false) }
    }

    private func title(_ videos: [Episode], genres: [String] = ["Animation"], id: String = "tt2560140") -> Title {
        Title(id: id, type: "series", state: .ready,
              details: Title.Details(name: "Wall", shape: .poster, genres: genres, cast: [], directors: [], inLibrary: false, watched: false, progress: 0,
                                     videos: videos))
    }

    private func counts(_ lists: Lists = Lists()) -> AnimeCounts {
        AnimeCounts(file: folder.appending(path: "counts.json"), index: AnimeIndex(file: folder.appending(path: "index.json"), fetch: { lists.answer($0) }))
    }

    @Test func seasonsAreCountedInOneGo() {
        #expect(AnimeCounts.before(episodes(0, 1...7) + episodes(3, 1...12) + episodes(1, 1...24) + episodes(2, 1...23)) == [2: 24, 3: 47])
        #expect(AnimeCounts.before(episodes(1, 1...24)).isEmpty)
        // The add-on goes on counting by itself, and starts again after that.
        #expect(AnimeCounts.before(episodes(1, 1...12) + episodes(2, 13...24)).isEmpty)
        #expect(AnimeCounts.before(episodes(1, 1...12) + episodes(2, 13...24) + episodes(3, 1...3)) == [3: 24])
        // Nobody knows how long the second one was.
        #expect(AnimeCounts.before(episodes(1, 1...12) + episodes(3, 1...3)).isEmpty)
    }

    @Test func animeShowsBothNumbers() async throws {
        let counts = counts(), new = title(episodes(0, 1...1) + episodes(1, 1...24) + episodes(2, 1...23))
        #expect(counts.counted(new) == new)
        #expect(await counts.learn(new))
        #expect(await !counts.learn(new))        // nothing new
        let details = try #require(counts.counted(new).details), seasons = Season.all(of: details.videos)
        #expect(seasons.map(\.fullName) == ["Season 1", "Season 2 (25 to 47)", "Specials"])
        let short = Season(number: 5, episodes: [Episode(id: "x", title: "", season: 5, episode: 1, watched: false, upcoming: false, overall: 60)])
        #expect(short.range == "60 overall" && short.fullName == "Season 5 (60 overall)")
        #expect(seasons[1].episodes[0].label == "S2 E1 (25), Wall 1" && seasons[0].episodes[0].label == "S1 E1, Wall 1")
        #expect(TitleWords.facts(details, hasEpisodes: true) == ["Animation", "2 seasons", "47 episodes"])
        #expect(EpisodesPanel.found("25", in: details.videos)?.map(\.id) == ["tt2560140:2:1"])
        // Elsewhere too, and after a restart.
        let later = self.counts()
        #expect(later.number(title: "tt2560140", season: 2, episode: 23) == "S2 E23 (47)")
        #expect(later.number(title: "tt2560140", season: 1, episode: 2) == "S1 E2")
        #expect(later.number(title: "tt2560140", season: nil, episode: 2) == nil)
    }

    @Test func otherSeriesKeepOneNumber() async {
        let counts = counts(), drama = title(episodes(1, 1...3) + episodes(2, 1...3), genres: ["Drama"])
        #expect(await !counts.learn(drama))
        // A cartoon that isn't anime.
        let cartoon = (episodes(1, 1...3) + episodes(2, 1...3)).map { Episode(id: $0.id.replacing("tt2560140", with: "tt0114709"), title: "", season: $0.season,
                                                                              episode: $0.episode, watched: false, upcoming: false) }
        #expect(await !counts.learn(title(cartoon, id: "tt0114709")))
        #expect(counts.counted(drama) == drama)
    }
}
