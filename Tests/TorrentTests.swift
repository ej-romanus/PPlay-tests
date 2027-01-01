import Foundation
import Testing
@testable import PPlay

private let hash = "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c"

private func stats(_ names: [String], length: Int64 = 1000, guess: Int? = 0) -> TorrentStats {
    TorrentStats(files: names.map { .init(name: $0, path: "Folder/\($0)", length: length) }, guessedFileIdx: guess)
}

@Suite struct MagnetTests {
    @Test func readsEverything() throws {
        let magnet = try Magnet("  magnet:?xt=urn:btih:\(hash.uppercased())&dn=Big+Buck%20Bunny&tr=udp%3A%2F%2Fa.example%3A80&tr=https%3A%2F%2Fb.example%2Fx&so=2-4,7\n")
        #expect(magnet.hash == hash)
        #expect(magnet.title == "Big Buck Bunny")
        #expect(magnet.trackers == ["udp://a.example:80", "https://b.example/x"])
        #expect(magnet.file == 2)
    }

    @Test func readsPartlyEncodedLinks() throws {
        let magnet = try Magnet("magnet:?xt.1=urn%3Abtih%3A\(hash)&dn=100% [Big Buck]&tr.1=udp%3A%2F%2Fa.example%3A80&tr=")
        #expect(magnet.hash == hash)
        #expect(magnet.title == "100% [Big Buck]")
        #expect(magnet.trackers == ["udp://a.example:80"])
    }

    @Test func readsTheOlderKind() throws {
        #expect(try Magnet("magnet:?xt=urn:btih:3WBFL3G4PSSV7MF37AJSHWDQMLNR63I4").hash == hash)
        #expect(try Magnet("magnet:?xt=urn:btih:3wbfl3g4pssv7mf37ajshwdqmlnr63i4").hash == hash)
    }

    @Test func readsAFingerprintAlone() throws {
        #expect(try Magnet(hash) == Magnet("magnet:?xt=urn:btih:\(hash)"))
        #expect(LinkParser.url(from: hash) == nil)
    }

    @Test func sameFilesGiveTheSameAddress() throws {
        #expect(try Magnet("magnet:?dn=A&xt=urn:btih:\(hash)").url == Magnet("magnet:?xt=urn:btih:\(hash.uppercased())&tr=udp://a.example").url)
    }

    @Test(arguments: ["", "hello", "https://example.com/a.mkv", "magnet:", "magnet:?dn=A", "magnet:?xt=urn:btih:abc", "magnet:?xt=urn:sha1:\(hash)"])
    func refuses(_ text: String) { #expect(throws: Magnet.Problem.invalid) { try Magnet(text) } }

    @Test func saysWhenALinkIsTooNew() throws {
        #expect(throws: Magnet.Problem.tooNew) { try Magnet("magnet:?xt=urn:btmh:1220caf1e1") }
        #expect(try Magnet("magnet:?xt=urn:btmh:1220caf1e1&xt=urn:btih:\(hash)").hash == hash)
    }
}

@Suite struct TorrentServerTests {
    private let server = TorrentServer(port: 4321, token: "secret")

    private func sources(_ magnet: Magnet) throws -> [String]? {
        let sent = try #require(server.create(magnet).httpBody)
        let body = try JSONSerialization.jsonObject(with: sent) as? [String: Any]
        #expect(body?["guessFileIdx"] is [String: Any])
        return (body?["peerSearch"] as? [String: Any])?["sources"] as? [String]
    }

    @Test func addresses() throws {
        var magnet = try Magnet(hash)
        let root = "http://127.0.0.1:4321/secret"
        #expect(server.create(magnet).url?.absoluteString == "\(root)/\(hash)/create")
        #expect(server.create(magnet).httpMethod == "POST")
        #expect(server.create(magnet).timeoutInterval > TorrentServer.patience)
        #expect(server.heartbeat.url?.absoluteString == "\(root)/heartbeat")
        #expect(server.heartbeat.timeoutInterval == 1)
        magnet.file = 3
        #expect(server.stats(magnet).url?.absoluteString == "\(root)/\(hash)/3/stats.json")
    }

    @Test func asksTheLinksTrackersOrTheUsualOnes() throws {
        #expect(try sources(Magnet("magnet:?xt=urn:btih:\(hash)&tr=udp://a.example")) == ["tracker:udp://a.example"])
        #expect(try sources(Magnet(hash)) == TorrentServer.trackers.map { "tracker:" + $0 })
    }

    @Test func readsTheAnswer() throws {
        let answer = Data("""
        {"infoHash":"\(hash)","name":"A","error":null,"peers":12,"unique":40,"downloadSpeed":4200000.5,"opts":{"dht":true},"guessedFileIdx":1,
         "files":[{"name":"a.nfo","path":"A/a.nfo","length":10,"offset":0},{"name":"A.Film.mkv","path":"A/A.Film.mkv","length":900,"offset":10}]}
        """.utf8)
        let torrent = try server.torrent(Magnet(hash), from: answer, status: 200)
        let film = try #require(torrent.chosen)
        #expect(film.title == "A Film")
        #expect(torrent.link(to: film).absoluteString == "http://127.0.0.1:4321/secret/\(hash)/1")
    }

    @Test func saysWhatWentWrong() throws {
        let magnet = try Magnet(hash)
        #expect(throws: TorrentProblem.nobody) { try server.torrent(magnet, from: Data(), status: 504) }
        #expect(throws: TorrentProblem.failed("no room")) { try server.torrent(magnet, from: Data(#"{"error":"no room"}"#.utf8), status: 500) }
        #expect(throws: TorrentProblem.failed("")) { try server.torrent(magnet, from: Data(), status: 500) }
        #expect(throws: TorrentProblem.failed("This torrent is damaged.")) { try server.torrent(magnet, from: Data(#"{"error":"This torrent is damaged."}"#.utf8), status: 504) }
        for reason in ["", "no room", "The video engine has stopped.", "listen tcp: too many open files"] {
            let words = try #require(TorrentProblem.failed(reason).errorDescription)
            #expect(words.hasSuffix(".") && !words.hasSuffix("..") && !words.contains("tcp"))
        }
    }

    @Test func leavesRoomOnTheDevice() {
        #expect(TorrentConfig.cacheBytes(free: 100 << 30) == 2 << 30)
        #expect(TorrentConfig.cacheBytes(free: 4 << 30) == 1 << 30)
        #expect(TorrentConfig.cacheBytes(free: 0) > 0)
    }

    @Test func startsQuietlyOnMobileData() throws {
        #expect(try TorrentConfig(token: "secret", port: 0, savesData: true).uploadBytesPerS < 0)
        #expect(try TorrentConfig(token: "secret", port: 0, savesData: false).uploadBytesPerS == 262_144)
    }

    @Test func loadsLessAheadOnMobileData() throws {
        #expect(try TorrentConfig(token: "secret", port: 0, savesData: true).text.contains("\"readaheadBytes\":67108864"))
        #expect(try TorrentConfig(token: "secret", port: 0, savesData: false).text.contains("\"readaheadBytes\":268435456"))
    }
}

@Suite struct TorrentChoiceTests {
    private let folder = URL(string: "http://127.0.0.1:1/x")!

    @Test func asksWhichEpisode() throws {
        let torrent = try Torrent(stats(["E10.mkv", "E2.mkv", "E1.mkv"]), wanted: nil, folder: folder)
        #expect(torrent.chosen == nil)
        #expect(torrent.videos.map(\.index) == [2, 1, 0])
        #expect(try Torrent(stats(["E1.mkv", "E2.mkv"]), wanted: 1, folder: folder).chosen?.index == 1)
    }

    @Test func leavesOutSamples() throws {
        var found = stats(["Sample.mkv", "Film.mkv", "Film.srt"], guess: 1)
        found.files[0] = .init(name: "Sample.mkv", path: "Sample.mkv", length: 50)
        let torrent = try Torrent(found, wanted: nil, folder: folder)
        #expect(torrent.videos.map(\.index) == [1])
        #expect(torrent.chosen?.index == 1)
        #expect(try Torrent(found, wanted: 0, folder: folder).chosen?.index == 0)
    }

    @Test func saysWhenThereIsNoVideo() {
        #expect(throws: TorrentProblem.noVideo) { try Torrent(stats(["a.txt"]), wanted: nil, folder: folder) }
        #expect(throws: TorrentProblem.noVideo) { try Torrent(stats([], guess: -1), wanted: nil, folder: folder) }
    }

    @Test func saysHowItGoes() {
        #expect(TorrentStats().words == TorrentStats.looking)
        #expect(TorrentStats(peers: 1).words.hasPrefix("1 person, "))
        #expect(TorrentStats(peers: 12, downloadSpeed: 4_200_000).words.hasPrefix("12 people, 4"))
        #expect(TorrentStats(peers: 12, downloadSpeed: 4_200_000).words.hasSuffix("/s"))
    }
}

@Suite struct RecentMagnetTests {
    private let recents = RecentLinks(defaults: UserDefaults(suiteName: "PPlayTests." + UUID().uuidString)!)
    private let first = TorrentFile(index: 0, name: "Show.E1.mkv", path: "Show.E1.mkv", length: 1)
    private let second = TorrentFile(index: 1, name: "Show.E2.mkv", path: "Show.E2.mkv", length: 1)

    @Test func keepsOneEntryForTheSameFiles() throws {
        let item = try recents.open(Magnet("magnet:?xt=urn:btih:\(hash)&dn=Show&tr=udp://a.example"))
        #expect(item.title == "Show")
        recents.plays(second, from: item.url)
        recents.progress(item.url, position: 300, duration: 1000)
        let again = try recents.open(Magnet("magnet:?xt=urn:btih:\(hash.uppercased())&tr=udp://b.example"))
        #expect(recents.links.count == 1)
        #expect(again.start == 300)
        #expect(again.title == "Show E2")
        #expect(again.magnet?.file == 1)
        #expect(again.magnet?.trackers == ["udp://b.example", "udp://a.example"])
    }

    @Test func anotherFileStartsFromTheBeginning() throws {
        let url = try recents.open(Magnet(hash)).url
        recents.plays(first, from: url)
        recents.progress(url, position: 300, duration: 1000)
        recents.plays(first, from: url)
        #expect(recents.links[0].position == 300)
        recents.plays(second, from: url)
        #expect(recents.links[0].position == 0)
        recents.progress(url, position: 400, duration: 1000)
        #expect(try recents.open(Magnet("magnet:?xt=urn:btih:\(hash)&so=0")).start == 0)
    }

    @Test func survivesTheNextLaunch() throws {
        let defaults = UserDefaults(suiteName: "PPlayTests." + UUID().uuidString)!
        let magnet = try Magnet("magnet:?xt=urn:btih:\(hash)&tr=udp://a.example")
        _ = RecentLinks(defaults: defaults).open(magnet)
        let link = try #require(RecentLinks(defaults: defaults).links.first)
        #expect(link.magnet == magnet)
        #expect(link.url.scheme == "magnet")
    }
}

/// Stands in for the engine, so nothing is downloaded.
@MainActor private final class Torrents: TorrentSource {
    var answer: Result<TorrentStats, Error> = .success(stats(["Film.mkv"]))
    var alive = true
    /// Keeps `open` waiting, like a film that nobody has.
    var holds = false
    /// Keeps `close` waiting, like an engine that is slow to stop.
    var stopsSlowly = false
    private(set) var opened: [Magnet] = []
    private(set) var closed = 0

    func open(_ magnet: Magnet, for player: UUID) async throws -> Torrent {
        opened.append(magnet)
        while holds { try await Task.sleep(for: .milliseconds(1)) }
        return try Torrent(answer.get(), wanted: magnet.file, folder: URL(string: "http://127.0.0.1:1/x")!)
    }

    func close(_ player: UUID) async {
        while stopsSlowly { try? await Task.sleep(for: .milliseconds(1)) }
        closed += 1
    }

    func answers() async -> Bool { alive }
    var activity = TorrentStats(peers: 3)
    func activity(of magnet: Magnet) async -> TorrentStats? { activity }
}

@Suite @MainActor struct TorrentPlayerTests {
    private let torrents = Torrents()
    private let player = StandIn()

    private func film(start: TimeInterval = 0) throws -> PlayerModel {
        let magnet = try Magnet(hash)
        return PlayerModel(item: PlayerItem(url: magnet.url, title: "A", start: start, magnet: magnet), mpv: { [player] in player }, torrents: torrents)
    }

    /// Work in the background gets up to two seconds to finish.
    private func wait(until done: () -> Bool) async {
        for _ in 0..<2000 where !done() { try? await Task.sleep(for: .milliseconds(1)) }
        let finished = done()
        #expect(finished)
    }

    private func play(_ model: PlayerModel) async {
        model.start()
        await wait { player.opened.count == 1 }
        player.say(.ready)
        player.say(.time(60, duration: 100, buffered: 80))
    }

    @Test func opensWhatTheEngineServes() async throws {
        let model = try film(start: 60)
        defer { model.close() }
        var played: [Int] = []
        model.onVideo = { played.append($0.index) }
        await play(model)
        #expect(player.link?.absoluteString == "http://127.0.0.1:1/x/0")
        #expect(player.opened[0].place == 60)
        #expect(model.item.url.scheme == "magnet")
        #expect(model.item.title == "Film")
        #expect(played == [0])
        await model.refreshActivity()
        #expect(model.activity?.peers == 3)
    }

    @Test func closingStopsTheSearch() async throws {
        torrents.holds = true
        let model = try film()
        model.start()
        await wait { torrents.opened.count == 1 }
        #expect(model.phase == .opening)
        model.close()
        await wait { torrents.closed == 1 }
        torrents.holds = false
        try await Task.sleep(for: .milliseconds(20))
        #expect(player.opened.isEmpty)
        #expect(model.phase == .opening)
    }

    @Test func triesAgainAfterFailing() async throws {
        torrents.answer = .failure(TorrentProblem.nobody)
        let model = try film()
        defer { model.close() }
        model.start()
        await wait { model.phase != .opening }
        #expect(model.phase == .failed(TorrentProblem.nobody.localizedDescription))
        torrents.answer = .success(stats(["Film.mkv"]))
        model.retry()
        #expect(model.phase == .opening)
        await wait { player.opened.count == 1 }
    }

    @Test func saysThatTheDeviceIsFull() async throws {
        let model = try film()
        defer { model.close() }
        await play(model)
        torrents.activity.error = "No room."
        player.say(.ended)      // long before the end, so it opens again
        await wait { player.opened.count == 2 }
        player.say(.ready)
        player.say(.ended)
        await wait { model.phase == .failed("No room.") }
    }

    @Test func letsTheViewerChooseAVideo() async throws {
        torrents.answer = .success(stats(["E1.mkv", "E2.mkv"]))
        let model = try film()
        defer { model.close() }
        model.start()
        await wait { model.choosesVideo }
        #expect(player.opened.isEmpty)
        model.choose(model.videos[1])
        await wait { player.opened.count == 1 }
        #expect(!model.choosesVideo)
        #expect(player.link?.lastPathComponent == "1")

        player.say(.ready)
        player.say(.time(60, duration: 100, buffered: 80))
        model.setSpeed(1.5)
        model.selectAudio(2)
        model.choose(model.videos[0])
        #expect(model.time == 0)
        await wait { player.opened.count == 2 }
        #expect(player.link?.lastPathComponent == "0")
        #expect(player.opened[1].place == 0)
        // The sound is the viewer's own setting, and another copy of the app may change it meanwhile.
        #expect(player.opened[1].choices == PlayerChoices(speed: 1.5, sound: player.opened[0].choices.sound))
    }

    @Test func applesPlayerGetsATorrentToo() async throws {
        torrents.answer = .success(stats(["E1.mkv", "E2.mkv"]))
        var made: [StandIn] = []
        let reader = StandInReader(), apple = StandIn()
        let magnet = try Magnet("magnet:?xt=urn:btih:\(hash)&so=0")
        let model = PlayerModel(item: PlayerItem(url: magnet.url, title: "A", magnet: magnet),
                                mpv: { made.append(StandIn()); return made.last! }, reader: { reader }, torrents: torrents)
        defer { model.close() }
        model.start()
        await wait { reader.reads == 1 }
        #expect(made[0].waits)
        #expect(made[0].link?.lastPathComponent == "0")
        reader.say(.apple(apple))
        #expect(apple.link == made[0].link)
        // Another video can need the other player.
        model.choose(model.videos[1])
        #expect(apple.closed)
        await wait { reader.reads == 2 }
        #expect(made[1].link?.lastPathComponent == "1")
        reader.say(.mpv)
        #expect(!made[1].waits)
        #expect(!made[1].closed)
    }

    @Test func leavingWhileReadingStopsIt() async throws {
        let reader = StandInReader()
        let magnet = try Magnet(hash)
        let model = PlayerModel(item: PlayerItem(url: magnet.url, title: "A", magnet: magnet), mpv: { [player] in player },
                                reader: { reader }, torrents: torrents)
        defer { model.close() }
        model.start()
        await wait { reader.reads == 1 }
        model.left()
        #expect(reader.stopped)
        model.returned()
        await wait { reader.reads == 2 }
    }

    /// The television's own remote is all there is while the iPad is locked.
    @Test func theTelevisionsRemoteWakesIt() async throws {
        let model = try film()
        defer { model.close() }
        await play(model)
        player.say(.television(true))
        model.left()
        player.say(.paused(true))
        await wait { torrents.closed == 1 }
        player.say(.paused(false))
        await wait { player.opened.count == 2 }
        #expect(player.opened[1].place == 60)
        #expect(player.opened[1].choices.playing)
    }

    @Test func aTelevisionThatIsTurnedOffIsNoticedWhileItSleeps() async throws {
        let model = try film()
        defer { model.close() }
        await play(model)
        player.say(.television(true))
        model.left()
        player.say(.paused(true))
        await wait { torrents.closed == 1 }
        player.say(.television(false))
        #expect(!model.onTelevision)
    }

    @Test func sleepsWhilePausedOutOfSight() async throws {
        let model = try film()
        defer { model.close() }
        await play(model)
        model.setSpeed(1.5)
        model.left()
        try await Task.sleep(for: .milliseconds(20))
        #expect(torrents.closed == 0)
        player.say(.paused(true))       // as mpv does by itself
        await wait { torrents.closed == 1 }
        player.say(.failed("Cut off"))
        #expect(model.phase == .ready)
        model.returned()
        await wait { player.opened.count == 2 }
        #expect(player.opened[1].place == 60)
        // The sound is the viewer's own setting, and another copy of the app may change it meanwhile.
        #expect(player.opened[1].choices == PlayerChoices(playing: false, speed: 1.5, sound: player.opened[0].choices.sound))
    }

    @Test func waitsForTheStopBeforeItOpensAgain() async throws {
        let model = try film()
        defer { model.close() }
        await play(model)
        torrents.stopsSlowly = true
        model.pause()
        model.left()
        model.returned()
        try await Task.sleep(for: .milliseconds(20))
        #expect(torrents.opened.count == 1)
        torrents.stopsSlowly = false
        await wait { torrents.opened.count == 2 }
        #expect(torrents.closed == 1)
    }

    @Test func anotherVideoOfTheTorrentIsAnotherFilm() throws {
        let first = try Magnet("magnet:?xt=urn:btih:\(hash)&so=1"), second = try Magnet("magnet:?xt=urn:btih:\(hash)&so=2")
        #expect(first.url == second.url)
        #expect(PlayerItem(url: first.url, title: "A", magnet: first).id != PlayerItem(url: second.url, title: "A", magnet: second).id)
    }

    @Test func asksWhenTheLinkNamesAFileThatIsNoVideo() async throws {
        torrents.answer = .success(stats(["a.nfo", "E1.mkv", "E2.mkv"], guess: 1))
        let magnet = try Magnet("magnet:?xt=urn:btih:\(hash)&so=0")
        let model = PlayerModel(item: PlayerItem(url: magnet.url, title: "A", magnet: magnet), mpv: { [player] in player }, torrents: torrents)
        defer { model.close() }
        model.start()
        await wait { model.choosesVideo }
        #expect(model.item.magnet?.file == nil)
    }

    @Test func keepsPlayingInTheSmallWindow() async throws {
        let model = try film()
        defer { model.close() }
        await play(model)
        player.say(.smallWindow(.open))
        model.left()
        player.say(.paused(true))
        try await Task.sleep(for: .milliseconds(20))
        #expect(torrents.closed == 0)
        player.say(.smallWindow(.ready))
        await wait { torrents.closed == 1 }
    }

    @Test func opensAgainWhenTheEngineWasCutOff() async throws {
        let model = try film()
        defer { model.close() }
        await play(model)
        model.left()
        model.returned()
        try await Task.sleep(for: .milliseconds(20))
        #expect(player.opened.count == 1)
        torrents.alive = false
        model.left()
        model.returned()
        await wait { player.opened.count == 2 }
        #expect(player.opened[1].place == 60)
    }

    @Test func playsAgainAfterEndingOutOfSight() async throws {
        let model = try film()
        defer { model.close() }
        await play(model)
        model.left()
        player.say(.time(99, duration: 100, buffered: 100))
        player.say(.ended)
        await wait { torrents.closed == 1 }
        model.returned()
        #expect(model.phase == .ended)
        model.togglePlay()
        await wait { player.opened.count == 2 }
        #expect(player.opened[1].place == 0)
        #expect(player.opened[1].choices.playing)
    }
}

/// With the real engine, which the HDR frames ask for twice at once.
@Suite(.serialized) struct TorrentEngineTests {
    @Test func twoAtOnceGetTheSameEngine() async throws {
        let engine = TorrentEngine()
        async let first = engine.running()
        async let second = engine.running()
        let (one, two) = try await (first, second)
        #expect(one == two)
        #expect(await engine.answers())
        await engine.close(UUID())
        #expect(await !engine.answers())
        _ = try await engine.running()
        #expect(await engine.answers())
        await engine.close(UUID())
    }

    @Test func oneThatIsCalledOffLeavesTheOther() async throws {
        let engine = TorrentEngine()
        let first = Task { try await engine.running() }
        let second = Task { try await engine.running() }
        first.cancel()
        _ = try await second.value
        #expect(await engine.answers())
        await engine.close(UUID())
    }
}
