import Foundation
import os
import Testing
@testable import PPlay

/// Answers every address by its last part, without a connection.
private final class FakeServer: URLProtocol {
    static let film = Data(repeating: 7, count: 300_000)

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}

    override func startLoading() {
        guard let url = request.url else { return }
        func answer(_ status: Int, _ type: String, _ body: Data) {
            let headers = ["Content-Type": type, "Content-Length": "\(body.count)"]
            client?.urlProtocol(self, didReceive: HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: headers)!,
                                cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: body)
            client?.urlProtocolDidFinishLoading(self)
        }
        switch url.lastPathComponent {
        case "film.mp4": answer(request.value(forHTTPHeaderField: "Referer") == "here" ? 200 : 403, "video/mp4", Self.film)
        // An add-on whose first link ran out.
        case "tt9.json": answer(200, "application/json", Data("""
            {"streams":[
            {"url":"https://cdn.example/gone.mkv","name":"A","title":"1080p","behaviorHints":{"filename":"Film.1080p.mkv","videoSize":300000}},
            {"url":"https://cdn.example/list.m3u8","name":"C","title":"720p"},
            {"url":"https://cdn.example/film.mp4?new","name":"\(url.host() == "same.example" ? "A" : "B")","title":"1080p WEB",
             "behaviorHints":{"filename":"\(url.host() == "same.example" ? "Film.1080p.mkv" : "Other.1080p.mp4")","videoSize":300000,
             "proxyHeaders":{"request":{"Referer":"here"}}}}]}
            """.utf8))
        // It has the second episode, and says that it has no third.
        case "tt9:1:2.json": answer(200, "application/json", Data("""
            {"streams":[{"url":"https://cdn.example/film.mp4?second","name":"A","title":"1080p WEB",
             "behaviorHints":{"filename":"Series.S01E02.1080p.mp4","videoSize":300000,"proxyHeaders":{"request":{"Referer":"here"}}}}]}
            """.utf8))
        case "tt9:1:3.json": answer(200, "application/json", Data(#"{"streams":[]}"#.utf8))
        // A service that hasn't fetched the film yet.
        case "clip.mp4": answer(200, "video/mp4", Data(repeating: 1, count: 300_000))
        case "busy.mkv": answer(503, "text/plain", Data())
        case "page": answer(200, "text/html", Data("<html>".utf8))
        case "never.mkv": break
        default: answer(404, "text/plain", Data())
        }
    }
}

struct NoTorrents: TorrentSource {
    func open(_ magnet: Magnet, for player: UUID) async throws -> Torrent { throw TorrentProblem.nobody }
    func close(_ player: UUID) async {}
    func answers() async -> Bool { true }
    func activity(of magnet: Magnet) async -> TorrentStats? { nil }
}

@Suite(.serialized) @MainActor struct DownloadTests {
    private let folder = URL.temporaryDirectory.appending(path: "Downloads-\(UUID().uuidString)", directoryHint: .isDirectory)
    private let defaults = UserDefaults(suiteName: "DownloadTests-\(UUID().uuidString)")!

    private func item(_ file: String, state: Download.State = .waiting, headers: [String: String] = ["Referer": "here"],
                      magnet: Magnet? = nil) -> Download {
        Download(id: UUID(), title: TitleRef(type: "movie", id: file, name: file), about: FilmAbout(title: file), state: state,
                 origin: Download.Origin(source: "1", saved: "", url: magnet == nil ? URL(string: "https://cdn.example/\(file)") : nil,
                                         headers: headers, magnet: magnet))
    }

    /// Starts with these on the list, as after a restart.
    private func downloads(_ items: [Download]) throws -> Downloads {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try JSONEncoder().encode(items).write(to: folder.appending(path: "List.json"))
        defaults.set(false, forKey: "DownloadsOnlyWiFi")
        let settings = URLSessionConfiguration.ephemeral
        settings.protocolClasses = [FakeServer.self]
        return Downloads(folder: folder, defaults: defaults, torrents: NoTorrents(), links: { _ in settings },
                         plain: URLSession(configuration: settings), room: { _ in 100_000_000_000 })
    }

    /// With as much room on the device as `room` says.
    private func downloads(_ items: [Download], room: OSAllocatedUnfairLock<Int64>) throws -> Downloads {
        _ = try downloads(items)
        let settings = URLSessionConfiguration.ephemeral
        settings.protocolClasses = [FakeServer.self]
        return Downloads(folder: folder, defaults: defaults, torrents: NoTorrents(), links: { _ in settings },
                         plain: URLSession(configuration: settings), room: { _ in room.withLock { $0 } })
    }

    private func until(_ isTrue: () -> Bool) async throws {
        let end = ContinuousClock.now + .seconds(10)
        while !isTrue() {
            try #require(.now < end)
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    @Test func aLinkComesInWithItsHeadersAndIsThereAfterARestart() async throws {
        let downloads = try downloads([item("film.mp4")])
        var told: [UUID] = []
        downloads.onDone = { told.append($0.id) }
        downloads.wake()
        try await until { downloads.items[0].state == .done }
        try await until { !told.isEmpty }
        let done = downloads.items[0]
        #expect(done.bytes == 300_000)
        #expect(done.share == 1)
        let film = try #require(downloads.item(for: done))
        #expect(film.url.pathExtension == "mp4")
        #expect(try Data(contentsOf: film.url) == FakeServer.film)
        downloads.flush()

        let again = Downloads(folder: folder, defaults: defaults, torrents: NoTorrents())
        #expect(again.items == [done])
        #expect(again.used == 300_000)
        again.remove(done.id)
        #expect(again.items.isEmpty)
        try await until { !FileManager.default.fileExists(atPath: film.url.path) }
    }

    @Test func aPageAndADeadLinkSaySo() async throws {
        let downloads = try downloads([item("page"), item("gone.mkv")])
        downloads.wake()
        try await until { downloads.items.allSatisfy { !$0.isMoving } }
        #expect(downloads.items[0].state == .failed(DownloadProblem.notAFile.localizedDescription))
        #expect(downloads.items[1].state == .failed(DownloadProblem.refused(404).localizedDescription))
        #expect(downloads.item(for: downloads.items[0]) == nil)
    }

    @Test func onlyTwoRunAndPausingMakesRoom() async throws {
        let downloads = try downloads([item("film.mp4"), item("never.mkv"), item("never.mkv")])
        downloads.wake()
        try await until { downloads.items[1].state == .running && downloads.items[2].state == .running }
        #expect(downloads.items[0].state == .waiting)
        downloads.pause(downloads.items[2].id)
        #expect(downloads.items[2].state == .paused)
        try await until { downloads.items[0].state == .done }
        downloads.resume(downloads.items[2].id)
        try await until { downloads.items[2].state == .running }
        downloads.removeAll()
        #expect(downloads.items.isEmpty)
    }

    @Test func aSeasonIsOfferedInParts() {
        func episode(_ number: Int, watched: Bool = false, upcoming: Bool = false) -> Episode {
            Episode(id: "\(number)", title: "", season: 2, episode: number, watched: watched, upcoming: upcoming)
        }
        func offers(_ episodes: [Episode], next: String?, here: Set<String> = []) -> [String: [String]] {
            let all = SeasonOffer.all(of: Season(number: 2, episodes: episodes), next: next) { here.contains($0.id) }
            return Dictionary(uniqueKeysWithValues: all.map { ($0.name, $0.episodes.map(\.id)) })
        }
        let all = [episode(1, watched: true), episode(2, watched: true)] + (3...8).map { episode($0) } + [episode(9, upcoming: true)]
        #expect(offers(all, next: "4") == ["The next 3": ["4", "5", "6"], "The 6 you haven’t watched": ["3", "4", "5", "6", "7", "8"],
                                           "8 episodes": ["1", "2", "3", "4", "5", "6", "7", "8"]])
        #expect(offers(all, next: "4", here: ["5", "6"])["The next 3"] == nil, "only three are left")
        #expect(offers(all, next: "in another season", here: ["3"])["The next 3"] == ["4", "5", "6"])
        #expect(offers([episode(1), episode(2)], next: "1") == ["All 2 episodes": ["1", "2"]])
        #expect(offers([episode(1), episode(2)], next: "1", here: ["1", "2"]).isEmpty)
        #expect(offers([episode(1, watched: true), episode(2)], next: "2") == ["The one you haven’t watched": ["2"], "All 2 episodes": ["1", "2"]])
        #expect(DownloadGetter.problem(missed: ["S1 E2", "S1 E5"], of: "Kestrel Station").text.hasSuffix("for S1 E2 and S1 E5 of Kestrel Station."))
    }

    @Test func aTorrentNobodyHasSaysSo() async throws {
        let magnet = try Magnet("dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c")
        let downloads = try downloads([item("t", magnet: magnet)])
        downloads.wake()
        try await until { !downloads.items[0].isMoving }
        #expect(downloads.items[0].state == .failed(TorrentProblem.nobody.localizedDescription))
    }

    @Test func endingsAndSubtitlesAreChosen() {
        #expect(Download.ending([nil, "Film.2020.MKV"], type: "video/mp4") == "mkv")
        #expect(Download.ending(["Unknown", "watch"], type: "video/mp4") == "mp4")
        #expect(Download.ending([], type: nil) == "mkv")
        func offer(_ number: Int, _ language: String) -> Download.Offered {
            Download.Offered(url: URL(string: "https://subs.example/\(number)")!, title: "", language: language)
        }
        let more = [offer(1, "eng"), offer(2, "eng"), offer(3, "eng"), offer(4, "eng"), offer(5, "fre"), offer(6, "nl"), offer(9, "ger")]
        let wanted = Download.wanted([offer(9, "ger")], more, languages: ["nl-NL"])
        #expect(wanted.map(\.url.lastPathComponent) == ["9", "1", "2", "3", "6"])
    }

    @Test func aCopyGoesOnWhereItStopped() async throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appending(path: "part"), film = Data((0..<1000).map { UInt8($0 % 250) })
        try film.write(to: file)
        let copy = FileCopy(to: file)
        try await copy.run(from: URL(string: "http://127.0.0.1:1/none")!, length: 1000)     // complete, so it isn't asked for
        #expect(copy.written == 1000)
        await #expect(throws: (any Error).self) { try await copy.run(from: URL(string: "http://127.0.0.1:1/none")!, length: 2000) }
        #expect(try Data(contentsOf: file) == film)
    }

    /// As the core tells it about a source.
    private func saved(_ host: String) -> String {
        """
        {"stream":{"url":"https://cdn.example/gone.mkv","name":"A","description":"1080p","behaviorHints":{"filename":"Film.1080p.mkv","videoSize":300000}},
        "streamRequest":{"base":"https://\(host)/key=a%2Fb/manifest.json","path":{"resource":"stream","type":"movie","id":"tt9","extra":[]}},
        "metaRequest":null,"subtitlesPath":null}
        """
    }

    @Test func anAddonIsAskedWhereItWas() throws {
        #expect(FreshSource(saved: saved("addon.example"))?.address.absoluteString == "https://addon.example/key=a%2Fb/stream/movie/tt9.json")
        #expect(FreshSource(saved: saved("addon.example").replacing("tt9", with: "kitsu:1:2/3"))?.address.absoluteString
            == "https://addon.example/key=a%2Fb/stream/movie/kitsu:1:2%2F3.json")
        #expect(FreshSource(saved: "") == nil && FreshSource(saved: "{}") == nil)
    }

    @Test func aLinkThatRanOutIsReplaced() async throws {
        var old = item("gone.mkv")
        old.origin.saved = saved("same.example")
        let downloads = try downloads([old])
        downloads.wake()
        try await until { downloads.items[0].state == .done }
        #expect(downloads.items[0].origin.url?.query() == "new")
        #expect(downloads.items[0].origin.saved == old.origin.saved)
        #expect(downloads.items[0].isRenewing == nil)
    }

    @Test func anotherSourceIsOnlyTakenWhereNobodyPickedOne() async throws {
        var mine = item("gone.mkv"), found = item("gone.mkv")
        (mine.origin.saved, mine.origin.isPicked) = (saved("other.example"), true)
        (found.origin.saved, found.origin.isPicked, found.origin.addon) = (saved("other.example"), false, "Cloud")
        let downloads = try downloads([mine, found])
        downloads.wake()
        try await until { downloads.items.allSatisfy { !$0.isMoving } }
        #expect(downloads.items[0].state == .failed(DownloadProblem.refused(404).localizedDescription))
        #expect(downloads.items[0].again == nil, "time doesn't help a dead link")
        #expect(downloads.items[1].state == .done)
        #expect(downloads.items[1].about.source?.hasSuffix("from Cloud") == true)
        let saved = try #require(JSONSerialization.jsonObject(with: Data(downloads.items[1].origin.saved.utf8)) as? [String: Any])
        #expect((saved["stream"] as? [String: Any])?["name"] as? String == "B", "the core plays what was fetched")
        #expect(saved["streamRequest"] != nil)
    }

    private func firstEpisode() -> Download {
        var first = item("film.mp4")
        first.title = TitleRef(type: "series", id: "tt9", name: "Kestrel Station", video: "tt9:1:1")
        first.about = FilmAbout(title: "Kestrel Station", detail: "S1 E1, Arrival")
        first.origin.saved = saved("addon.example").replacing("\"movie\",\"id\":\"tt9\"", with: "\"series\",\"id\":\"tt9:1:1\"")
        first.origin.addon = "Cloud"
        first.origin.subtitlesFrom = [URL(string: "https://subs.example/key/subtitles/series/tt9%3A1%3A1.json")!]
        return first
    }

    @Test func theNextEpisodeIsAskedOfTheSameAddon() throws {
        let second = Episode(id: "tt9:1:2", title: "Airlock", season: 1, episode: 2, watched: false, upcoming: false)
        let next = try #require(firstEpisode().next(second))
        #expect(next.title.video == "tt9:1:2" && next.about.detail == "S1 E2, Airlock" && next.state == .waiting)
        #expect(FreshSource(saved: next.origin.saved)?.address.absoluteString == "https://addon.example/key=a%2Fb/stream/series/tt9:1:2.json")
        #expect(next.origin.asksSubtitles.map(\.absoluteString) == ["https://subs.example/key/subtitles/series/tt9%3A1%3A2.json"])
        #expect(next.origin.url == nil && next.origin.isPicked == false && next.origin.addon == "Cloud")
        var torrent = firstEpisode()
        torrent.origin.magnet = try Magnet("dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c")
        #expect(torrent.next(second) == nil)
        #expect(item("film.mp4").next(second) == nil)
    }

    @Test func theNextEpisodesComeAndTheWatchedOnesGo() async throws {
        let episodes = [2, 3].map { (number: Int) in
            Episode(id: "tt9:1:\(number)", title: "", season: 1, episode: number, watched: false, upcoming: false)
        }
        let downloads = try downloads([firstEpisode()])
        downloads.wake()
        try await until { downloads.items[0].state == .done && downloads.free > 0 }
        let first = downloads.items[0].id
        downloads.learn(countries: ["Japan"], genres: ["Animation"], of: firstEpisode().title)
        // Only for who wants it.
        downloads.watches(first, before: episodes)
        downloads.watched(first)
        #expect(downloads.items.count == 1)

        downloads.keepsAhead = true
        downloads.watches(first, before: episodes)
        #expect(downloads.items.count == 3)
        #expect(downloads.items.allSatisfy { $0.countries == ["Japan"] && $0.genres == ["Animation"] }, "they start in the original, too")
        downloads.watches(first, before: episodes)
        #expect(downloads.items.count == 3, "they are on their way already")
        // The add-on has no third one, which nobody has to hear.
        try await until { downloads.items.count == 2 && downloads.items.allSatisfy { $0.state == .done } }
        #expect(downloads.items[0].title.video == "tt9:1:2" && downloads.items[0].bytes == 300_000)
        #expect(downloads.items[0].origin.url?.query() == "second")
        downloads.watched(first)
        #expect(downloads.items.map(\.title.video) == ["tt9:1:2"])
    }

    @Test func whatWasWatchedCanGoInOneGo() throws {
        var kept = ["seen.mkv", "account.mkv", "new.mkv"].map { item($0, state: .done) }
        for index in kept.indices { kept[index].file = kept[index].title.id }
        var episode = firstEpisode()
        (episode.state, episode.file) = (.done, "episode.mkv")
        let downloads = try downloads(kept + [episode, item("account2.mkv", state: .paused)])
        downloads.watched(kept[0].id)
        // A series counts as watched for the account long before each of its episodes is.
        let films: Set<String> = ["account.mkv", "account2.mkv", episode.title.id]
        #expect(downloads.items.watched(films: films).map(\.id) == [kept[0].id, kept[1].id])
        downloads.watched(episode.id)
        #expect(downloads.items.watched(films: films).map(\.id) == [kept[0].id, kept[1].id, episode.id])
    }

    @Test func whatPassesIsTriedAgain() async throws {
        let downloads = try downloads([item("busy.mkv")])
        downloads.wake()
        try await until { !downloads.items[0].isMoving }
        #expect(downloads.items[0].state == .failed(DownloadProblem.refused(503).localizedDescription))
        #expect(try #require(downloads.items[0].again).timeIntervalSinceNow > 30)
        downloads.flush()

        // Opened again after that time.
        var later = item("film.mp4", state: downloads.items[0].state)
        later.again = Date(timeIntervalSinceNow: -5)
        let again = try self.downloads([later])
        again.wake()
        try await until { again.items[0].state == .done }
        #expect(again.items[0].again == nil)
    }

    @Test func aClipThatSaysNotYetIsNoFilm() async throws {
        var clip = item("clip.mp4"), film = item("film.mp4")
        (clip.origin.promised, clip.size, film.origin.promised) = (4 << 30, 4 << 30, 300_000)
        let downloads = try downloads([clip, film])
        downloads.wake()
        try await until { downloads.items.allSatisfy { !$0.isMoving } }
        #expect(downloads.items[0].state == .failed(DownloadProblem.notReady.localizedDescription))
        #expect(downloads.items[0].again != nil, "the service will have it later")
        #expect(downloads.items[0].bytes == 0 && downloads.items[0].size == 4 << 30, "the clip's size isn't shown")
        #expect(downloads.items[1].state == .done, "a short film that was promised as one")
        #expect(try !FileManager.default.contentsOfDirectory(atPath: folder.path).contains { $0.hasPrefix(clip.id.uuidString) })
    }

    @Test func thoseStoppedForRoomGoOnOnceThereIsSome() async throws {
        var large = item("film.mp4"), small = item("film.mp4")
        (large.size, small.size) = (9 << 30, 2 << 30)
        let room = OSAllocatedUnfairLock(initialState: Int64(4 << 30)), downloads = try downloads([large, small], room: room)
        await downloads.measureAndGoOn()
        downloads.wake()
        try await until { downloads.items.allSatisfy { $0.lacksRoom == true } }
        #expect(downloads.items.allSatisfy { $0.state.isFailed && $0.again == nil })
        // Enough for one, with the 5 GB that stay free and a little more.
        room.withLock { $0 = 9 << 30 }
        await downloads.measureAndGoOn()
        try await until { downloads.items[1].state == .done }
        #expect(downloads.items[0].lacksRoom == true && downloads.items[1].lacksRoom == nil)
        room.withLock { $0 = 40 << 30 }
        await downloads.measureAndGoOn()
        try await until { downloads.items[0].state == .done }
    }

    @Test func whatHoldsThemUpIsSaid() async throws {
        let downloads = try downloads([item("never.mkv")])
        downloads.asksTheSystem = false
        downloads.onlyWiFi = true
        downloads.wake()
        try await until { downloads.items[0].state == .running }
        #expect(downloads.hold == nil, "nobody knows yet")
        downloads.connect(isThere: true, isDear: true)
        #expect(downloads.hold == .wifi)
        downloads.useMobileOnce()
        #expect(downloads.hold == nil && downloads.onlyWiFi, "the setting stays")
        downloads.connect(isThere: false, isDear: false)
        #expect(downloads.hold == .connection)
        downloads.connect(isThere: true, isDear: true)
        downloads.removeAll()
        #expect(!downloads.usesMobileOnce, "only for what was on its way")
    }

    @Test func theyStandInTheOrderInWhichTheyStart() throws {
        let failed = item("failed", state: .failed("")), paused = item("paused", state: .paused)
        let running = [item("r1", state: .running), item("r2", state: .running)], waiting = (1...4).map { item("w\($0)") }
        // The newest is the first in the list, and the last to start.
        let all = [paused] + waiting.reversed() + [failed] + running.reversed() + [item("done", state: .done)]
        #expect(all.onTheirWay.map(\.title.id) == ["r1", "r2", "failed", "w1", "w2", "w3", "w4", "paused"])

        let downloads = try downloads(Array(waiting.reversed()))
        #expect(downloads.waitsBehind(waiting[2].id) && !downloads.waitsBehind(waiting[0].id))
        downloads.putFirst(waiting[2].id)
        #expect(downloads.items.onTheirWay.map(\.title.id) == ["w3", "w1", "w2", "w4"])
    }

    @Test func allThatFailedAreTriedAgain() throws {
        let downloads = try downloads([item("a", state: .failed("")), item("b", state: .paused), item("c", state: .failed(""))])
        downloads.retryAll()
        #expect(downloads.items.map { $0.state.isFailed } == [false, false, false])
        #expect(downloads.items[1].state == .paused)
    }

    @Test func theMarkOutsideChangesRarely() {
        var one = item("a", state: .running), signs: [Downloads.Sign] = []
        one.size = 300
        for bytes in 0...300 {
            one.bytes = Int64(bytes)
            let sign = Downloads.Sign([one], seen: [])
            if signs.last != sign { signs.append(sign) }
        }
        #expect(signs.count == 11)
        var failed = item("b", state: .failed(""))
        #expect(Downloads.Sign([one, failed], seen: []) == .failed(1))
        #expect(Downloads.Sign([one, failed], seen: [failed.id.uuidString]) == .moving(1, tenths: 10))
        failed.again = .now
        #expect(Downloads.Sign([failed], seen: []) == .none, "PPlay tries that again itself")
    }

    /// Bursts of several seconds, 12 MB a second on average.
    @Test func theTimeLeftStaysCalm() {
        var pace = DownloadPace(), download = item("a", state: .running), bytes: Int64 = 0, said: [String] = [], now = ContinuousClock.now
        download.size = 12_000_000 * 3600
        for second in 0..<600 {
            bytes += second % 6 < 2 ? 30_000_000 : 3_000_000
            now += .seconds(1)
            download.bytes = bytes
            download.speed = pace.speed(at: bytes, now)
            download.minutesLeft = pace.minutes(for: download.missing)
            let words = DownloadWords.state(download).split(separator: ", ").dropFirst().joined()
            if second < 7 { #expect(words.isEmpty) }
            if second > 30, said.last != words { said.append(words) }
        }
        // From an hour to 50 minutes, in steps of five.
        #expect(said.count <= 4, "\(said)")
        for _ in 0..<20 { now += .seconds(1); download.speed = pace.speed(at: bytes, now) }
        #expect(download.speed == nil, "nothing comes any more")
    }

    @Test func aCopyThatIsStoppedAtOnceEnds() async throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try await withThrowingTaskGroup(of: Void.self) { group in
            for number in 0..<200 {
                let copy = FileCopy(to: folder.appending(path: "copy\(number)"))
                group.addTask {
                    let work = Task { try await copy.run(from: URL(string: "http://127.0.0.1:1/none")!, length: 1000) }
                    try await Task.sleep(for: .microseconds(number * 10))
                    work.cancel()
                    _ = await work.result
                }
            }
            group.addTask {
                try await Task.sleep(for: .seconds(20))
                throw TorrentProblem.nobody
            }
            for _ in 0..<200 { try await group.next() }
            group.cancelAll()
        }
    }

    /// Writes the list as another version of PPlay would have, and starts with it.
    private func downloads(_ items: [Download], _ change: (inout [[String: Any]]) -> Void) throws -> Downloads {
        _ = try downloads(items)
        let list = folder.appending(path: "List.json")
        var stored = try #require(JSONSerialization.jsonObject(with: Data(contentsOf: list)) as? [[String: Any]])
        change(&stored)
        try JSONSerialization.data(withJSONObject: stored).write(to: list)
        return Downloads(folder: folder, defaults: defaults, torrents: NoTorrents(), room: { _ in 100_000_000_000 })
    }

    @Test func theListSurvivesAnUpdateThatAddsToIt() throws {
        var kept = item("a.mkv", state: .done)
        kept.file = "a.mkv"
        kept.subtitles = [.init(file: "a.srt", title: "English", language: "en")]
        let downloads = try downloads([kept, item("b.mkv", state: .paused)]) { stored in
            for index in stored.indices {
                stored[index]["place"] = nil
                var origin = stored[index]["origin"] as? [String: Any]
                origin?["asksSubtitles"] = nil
                stored[index]["origin"] = origin
            }
        }
        #expect(downloads.items.map(\.id).count == 2)
        #expect(downloads.items.first == kept)
    }

    @Test func aDamagedOneCostsOnlyItself() throws {
        let kept = [item("a.mkv", state: .done), item("b.mkv", state: .paused), item("c.mkv", state: .done)]
        let downloads = try downloads(kept) { stored in
            stored[0]["state"] = ["onTheMoon": [String: Any]()]
            stored[1]["id"] = "nonsense"
        }
        #expect(downloads.items.map(\.id) == [kept[0].id, kept[2].id])
        #expect(downloads.items.last?.state == .done)
        // What couldn't be read isn't written over.
        downloads.keep(place: 5, for: kept[2].id)
        downloads.flush()
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).contains("List-unread.json"))
    }

    @Test func aListThatIsNoListIsKeptAside() throws {
        _ = try downloads([item("a.mkv", state: .done)])
        let list = folder.appending(path: "List.json")
        try Data("[{\"id\"".utf8).write(to: list)
        #expect(Downloads(folder: folder, defaults: defaults, torrents: NoTorrents(), seal: { Seal(nil) }).items.isEmpty)
        #expect(try Data(contentsOf: folder.appending(path: "List-unread.json")) == Data("[{\"id\"".utf8))
    }

    // MARK: After PPlay was left

    private func magnet() throws -> Magnet { try Magnet("magnet:?xt=urn:btih:\(String(repeating: "a", count: 40))") }

    @Test func theSystemHearsHowFarTorrentsAre() throws {
        var one = item("one", state: .running, magnet: try magnet()), two = item("two", magnet: try magnet()), old = item("old", state: .done, magnet: try magnet())
        (one.bytes, one.size, one.speed, two.size, old.bytes, old.size) = (1 << 30, 4 << 30, 5_000_000, 2 << 30, 9 << 30, 9 << 30)
        let progress = try #require(AwayProgress([one, two, old], batch: [one.id, two.id]))
        #expect(progress.title == "2 downloads")
        #expect([progress.bytes, progress.size] == [1 << 30, 6 << 30])
        #expect(progress.detail.hasSuffix("/s"))
        // One that is complete still counts, or the bar would jump back.
        (one.state, one.bytes, one.speed) = (.done, 4 << 30, nil)
        let later = try #require(AwayProgress([one, two, old], batch: [one.id, two.id]))
        #expect(later.title == "two")
        #expect([later.bytes, later.size] == [4 << 30, 6 << 30])
        two.size = nil
        #expect(AwayProgress([one, two], batch: [one.id, two.id])?.size == nil)
        two.state = .paused
        #expect(AwayProgress([one, two], batch: [one.id, two.id]) == nil)
    }

    @Test func torrentsWaitWhenTheirTimeIsOver() async throws {
        let one = item("one", magnet: try magnet()), link = item("never.mkv")
        let downloads = try downloads([one, link])
        downloads.leaveTorrents(paused: false)
        #expect(downloads.items.map(\.state) == [.waiting, .waiting])
        downloads.leaveTorrents(paused: true)
        #expect(downloads.items.map(\.state) == [.paused, .waiting])
        await downloads.settled()
    }

    #if os(iOS)
    @Test func thisAppMayAskForTimeAfterItIsLeft() {
        let allowed = Bundle.main.object(forInfoDictionaryKey: "BGTaskSchedulerPermittedIdentifiers") as? [String]
        #expect(allowed == Bundle.main.bundleIdentifier.map { ["\($0).downloads"] })
    }
    #endif
}
