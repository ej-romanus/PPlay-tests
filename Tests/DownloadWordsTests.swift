import Foundation
import Testing
@testable import PPlay

struct DownloadWordsTests {
    private func download(_ detail: String?, id: String = "kestrel", video: String? = nil, state: Download.State = .done,
                          bytes: Int64 = 0, size: Int64? = nil, speed: Double? = nil) -> Download {
        let isEpisode = EpisodeName(detail) != nil
        let title = TitleRef(type: isEpisode ? "series" : "movie", id: id, name: "Kestrel Station", video: video)
        return Download(id: UUID(), title: title, about: FilmAbout(title: title.name, detail: detail), state: state, bytes: bytes,
                        size: size, speed: speed, origin: Download.Origin(source: "1", saved: ""))
    }

    @Test func anEpisodeIsReadFromItsDetail() {
        #expect(EpisodeName("S1 E4, Line of Sight")?.line == "4. Line of Sight")
        #expect(EpisodeName("S2 E10")?.line == "Episode 10")
        #expect(EpisodeName("S1 E1, One, Two")?.name == "One, Two")
        let anime = EpisodeName("S2 E1 (25), Hidden Stock")
        #expect(anime?.episode == 1 && anime?.overall == 25 && anime?.name == "Hidden Stock")
        #expect(EpisodeName("S2 E1 (25)")?.line == "Episode 1")
        for other in [nil, "2026", "", "S1", "S99999999999999999999 E1"] { #expect(EpisodeName(other) == nil) }
    }

    @Test func episodesOfOneSeriesStandTogetherInTheirOrder() {
        let groups = DownloadGroup.all(of: [
            download("S1 E3"), download("2026", id: "floors"), download("S1 E2"), download("S2 E1", id: "moth"), download("S1 E10"),
        ])
        #expect(groups.map(\.items.count) == [3, 1, 1])
        #expect(groups[0].items.compactMap(\.episode?.episode) == [2, 3, 10])
        #expect(Set(groups.map(\.id)).count == 3)
    }

    @Test func aSeriesGoesOnWhereTheViewerWas() {
        let group = DownloadGroup(id: "a", items: [download("S1 E2", video: "2"), download("S1 E3", video: "3")])
        #expect(group.next(after: "3")?.title.video == "3")
        #expect(group.next(after: "9")?.title.video == "2")
        #expect(group.next(after: nil)?.title.video == "2")
    }

    @Test func whichEpisodesThereAre() {
        func words(_ details: String?...) -> String { DownloadWords.episodes(details.map(EpisodeName.init)) }
        #expect(words("S1 E2") == "Episode 2")
        #expect(words("S1 E2", "S1 E3") == "Episodes 2 and 3")
        #expect(words("S1 E1", "S1 E3", "S1 E4") == "Episodes 1, 3 and 4")
        #expect(words("S2 E1", "S2 E2", "S2 E3") == "Season 2, episodes 1 to 3")
        #expect(words("S1 E1", "S2 E2") == "2 episodes")
        #expect(words("S1 E1", nil) == "2 episodes")
        #expect(words("S1 E1", "S1 E3", "S1 E5", "S1 E7", "S1 E9") == "5 episodes")
    }

    @Test func sizes() {
        let gigabyte = Double(1 << 30)
        #expect(DownloadWords.size(Int64(11.5 * gigabyte)) == "11.5 GB")
        #expect(DownloadWords.size(84 << 30) == "84 GB")
        #expect(DownloadWords.size(640 << 20) == "640 MB")
        #expect(DownloadWords.size(1) == "1 MB")
        #expect(DownloadWords.size(0) == "0 MB")
        #expect(DownloadGroup(id: "a", items: [download("2026", bytes: Int64(3.1 * gigabyte))]).note == "2026, 3.1 GB")
    }

    @Test func howFarADownloadIs() {
        let size = Int64(2.3 * Double(1 << 30)), bytes = Int64(Double(size) * 0.625)
        func words(_ state: Download.State, size: Int64? = size, speed: Double? = nil) -> String {
            DownloadWords.state(download("S1 E4", state: state, bytes: bytes, size: size, speed: speed))
        }
        #expect(words(.running) == "62% of 2.3 GB")
        #expect(words(.running, speed: Double(size - bytes) / 230) == "62% of 2.3 GB, 4 min left")
        #expect(words(.running, speed: 1) == "62% of 2.3 GB")
        #expect(words(.running, size: nil) == "1.4 GB so far")
        #expect(words(.paused) == "Paused at 62% of 2.3 GB")
        #expect(words(.failed("The link is gone.")) == "The link is gone.")
    }

    @Test func whatHoldsADownloadUp() {
        let begun = download("2026", state: .running, bytes: 34, size: 100), fresh = download("2026", state: .waiting, bytes: 0)
        #expect(DownloadWords.state(begun, hold: .wifi) == "Waiting for Wi-Fi, 34% of 1 MB")
        #expect(DownloadWords.state(fresh, hold: .connection, isFull: true) == "Waiting for a connection")
        #expect(DownloadWords.state(fresh, isFull: true) == "Next in line")
        #expect(DownloadWords.state(fresh) == "Waiting")
        #expect(DownloadWords.action(begun, isAsking: false, hold: .wifi) == "Waiting for Wi-Fi")
        #expect(DownloadWords.finding(1, isOffline: false) == "Finding a source for one episode")
        #expect(DownloadWords.finding(3, isOffline: true) == "3 episodes are waiting for a connection")
        var full = download("2026", state: .failed("No room."))
        full.lacksRoom = true
        #expect(DownloadWords.state(full).hasSuffix("it goes on by itself."))
    }

    @Test func howMuchOfItWasSeen() {
        let film = download("2026", id: "floors", video: "floors"), episode = download("S1 E2", video: "2")
        func going(_ id: String, _ video: String, _ progress: Double) -> KeptTitle {
            KeptTitle(id: id, type: "movie", name: "", poster: nil, shape: .poster, video: video, progress: progress, left: 1260, watched: false, newEpisodes: 0)
        }
        #expect(film.seen(films: [], going: []) == .fresh)
        #expect(film.seen(films: ["floors"], going: []) == .watched)
        #expect(film.seen(films: [], going: [going("floors", "floors", 0.42)]).words == "42% watched")
        #expect(film.seen(films: [], going: [going("floors", "floors", 0.42)]).left == "21 min left")
        #expect(episode.seen(films: [], going: [going("kestrel", "3", 0.4)]) == .fresh, "that is another episode")
        #expect(episode.seen(films: ["kestrel"], going: []) == .fresh, "a series counts as watched before each episode is")
    }

    @Test func whatTheButtonSays() {
        #expect(DownloadWords.action(nil, isAsking: false) == "Download")
        #expect(DownloadWords.action(nil, isAsking: true) == "Finding a source")
        #expect(DownloadWords.action(download("2026", state: .running, bytes: 62, size: 100), isAsking: false) == "Downloading 62%")
        #expect(DownloadWords.action(download("2026", state: .running, bytes: 100, size: 100), isAsking: false) == "Downloading 99%")
        #expect(DownloadWords.action(download("2026", state: .running, bytes: 62), isAsking: false) == "Downloading")
        #expect(DownloadWords.action(download("2026"), isAsking: true) == "Downloaded")
    }

    @Test func playFindsWhatIsHere() {
        let film = download("2026", id: "floors", video: "floors"), episode = download("S1 E2", video: "2")
        let half = download("S1 E3", video: "3", state: .running)
        let items = [half, episode, film]
        #expect(items.finished(TitleRef(type: "movie", id: "floors", name: ""))?.id == film.id)
        #expect(items.finished(TitleRef(type: "series", id: "kestrel", name: "", video: "2"))?.id == episode.id)
        #expect(items.finished(TitleRef(type: "series", id: "kestrel", name: "", video: "3")) == nil)
        #expect(items.finished(TitleRef(type: "series", id: "kestrel", name: "")) == nil)
        #expect(items.finished(among: ["2", "3"].map { TitleRef(type: "series", id: "kestrel", name: "", video: $0) } + [TitleRef(type: "movie", id: "floors", name: "")])
            == ["kestrel", "floors"])
        #expect(items.finished(among: [TitleRef(type: "series", id: "kestrel", name: "", video: "3")]).isEmpty)
    }

    @Test func theBarNeverGoesOverItsEnd() {
        #expect(DownloadRoom(used: 10, free: 40, total: 100) == DownloadRoom(used: 10, free: 40, total: 100))
        #expect(abs(DownloadRoom(used: 10, free: 40, total: 100).others - 0.5) < 0.001)
        // The system can offer more than is free, by clearing what it doesn't need.
        #expect(DownloadRoom(used: 50, free: 80, total: 100).others < 0.001)
        #expect(DownloadRoom(used: 0, free: 0, total: nil).own == 0)
    }
}
