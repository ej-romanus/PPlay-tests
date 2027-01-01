import Foundation
import Network
import os
import Testing
@testable import PPlay

/// A real server on this device: an add-on that the viewer set up with a key of theirs, and the service that it gives links to. Its links
/// run out, its connections break, and it lets a film go on from any place, as such services do.
private final class FilmService: Sendable {
    struct State {
        /// Links with an earlier number don't work any more.
        var number = 1
        /// So many more requests for the film break off in the middle.
        var breaks = 0
        /// The link runs out when that happens.
        var runsOut = false
        /// So many more requests are told to come back later.
        var isBusy = 0
        /// Bytes a second, or 0 for as fast as it goes.
        var speed = 0
        var asked: [String] = []
        /// Where in the film each request began.
        var starts: [Int] = []
    }

    static let film = Data((0..<3_000_000).map { UInt8(truncatingIfNeeded: $0 &* 31 &+ $0 >> 8) })
    static let words = "1\n00:00:01,000 --> 00:00:02,000\nHello\n"
    let state = OSAllocatedUnfairLock(initialState: State())
    private let listener: NWListener
    private let queue = DispatchQueue(label: "film service")

    init() async throws {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: parameters)
        listener.newConnectionHandler = { [weak self] visitor in
            guard let self else { return visitor.cancel() }
            visitor.start(queue: queue)
            hear(visitor, Data())
        }
        await withCheckedContinuation { (ready: CheckedContinuation<Void, Never>) in
            listener.stateUpdateHandler = { if case .ready = $0 { ready.resume() } }
            listener.start(queue: queue)
        }
    }

    func stop() { listener.cancel() }

    private var base: String { "http://127.0.0.1:\(listener.port?.rawValue ?? 0)" }
    var addon: String { "\(base)/debrid=MYSECRETKEY/manifest.json" }

    private func hear(_ visitor: NWConnection, _ before: Data) {
        visitor.receive(minimumIncompleteLength: 1, maximumLength: 65536) { [self] data, _, isOver, error in
            guard let data, error == nil else { return visitor.cancel() }
            let asked = before + data
            guard asked.range(of: Data("\r\n\r\n".utf8)) != nil else { return isOver ? visitor.cancel() : hear(visitor, asked) }
            answer(visitor, String(decoding: asked, as: UTF8.self))
        }
    }

    private func answer(_ visitor: NWConnection, _ asked: String) {
        let path = String(asked.split(separator: " ").dropFirst().first ?? "")
        let number = state.withLock { state in
            state.asked.append(path)
            return state.number
        }
        switch path {
        case "/debrid=MYSECRETKEY/manifest.json":
            say(visitor, #"{"id":"example.cloud","version":"1.0.0","name":"Home Cloud","types":["movie"],"catalogs":[],"resources":["meta","stream","subtitles"]}"#)
        case "/debrid=MYSECRETKEY/meta/movie/tt1.json": say(visitor, #"{"meta":{"id":"tt1","type":"movie","name":"Kestrel Station"}}"#)
        case "/debrid=MYSECRETKEY/stream/movie/tt1.json":
            say(visitor, """
                {"streams":[{"name":"Home Cloud 1080p","description":"Kestrel.Station.2020.1080p.WEB-DL.H264","url":"\(base)/MYSECRETKEY/\(number)/film.mkv",
                "behaviorHints":{"filename":"Kestrel.Station.2020.1080p.WEB-DL.H264.mkv","videoSize":\(Self.film.count)}}]}
                """)
        case let path where path.hasPrefix("/debrid=MYSECRETKEY/subtitles/movie/tt1"):
            say(visitor, #"{"subtitles":[{"id":"1","url":"\#(base)/MYSECRETKEY/words.srt","lang":"eng"}]}"#)
        case "/MYSECRETKEY/words.srt": send(visitor, "200 OK", "text/plain", Data(Self.words.utf8))
        case "/MYSECRETKEY/\(number)/film.mkv": film(visitor, asked)
        case let path where path.hasSuffix("/film.mkv"): send(visitor, "403 Forbidden", "text/plain", Data("This link ran out".utf8))
        default: send(visitor, "404 Not Found", "text/plain", Data())
        }
    }

    private func say(_ visitor: NWConnection, _ json: String) { send(visitor, "200 OK", "application/json", Data(json.utf8)) }

    private func send(_ visitor: NWConnection, _ status: String, _ type: String, _ body: Data, more: String = "", length: Int? = nil) {
        let head = "HTTP/1.1 \(status)\r\nContent-Type: \(type)\r\nContent-Length: \(length ?? body.count)\r\nConnection: close\r\n\(more)\r\n"
        guard let length, length > body.count else {
            return visitor.send(content: Data(head.utf8) + body, contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { _ in })
        }
        visitor.send(content: Data(head.utf8) + body, completion: .contentProcessed { [queue] _ in
            // What was sent has to be there before the connection breaks.
            queue.asyncAfter(deadline: .now() + 0.5) { visitor.forceCancel() }
        })
    }

    private func film(_ visitor: NWConnection, _ asked: String) {
        let from = asked.lowercased().components(separatedBy: "range: bytes=").dropFirst().first.flatMap { Int($0.prefix { $0.isNumber }) } ?? 0
        let (isBusy, breaks, speed) = state.withLock { state in
            if state.isBusy > 0 {
                state.isBusy -= 1
                return (true, false, 0)
            }
            state.starts.append(from)
            guard state.breaks > 0 else { return (false, false, state.speed) }
            state.breaks -= 1
            if state.runsOut { state.number += 1 }
            return (false, true, 0)
        }
        if isBusy { return send(visitor, "503 Service Unavailable", "text/plain", Data()) }
        let rest = Self.film.dropFirst(from)
        let more = "Accept-Ranges: bytes\r\nETag: \"film\"\r\nLast-Modified: Wed, 01 Jan 2020 00:00:00 GMT\r\n"
            + (from > 0 ? "Content-Range: bytes \(from)-\(Self.film.count - 1)/\(Self.film.count)\r\n" : "")
        let status = from > 0 ? "206 Partial Content" : "200 OK"
        guard speed > 0 else {
            return send(visitor, status, "video/x-matroska", Data(breaks ? rest.prefix(rest.count / 2) : rest), more: more, length: rest.count)
        }
        let head = "HTTP/1.1 \(status)\r\nContent-Type: video/x-matroska\r\nContent-Length: \(rest.count)\r\n\(more)\r\n"
        visitor.send(content: Data(head.utf8), completion: .idempotent)
        drip(visitor, Data(rest), speed / 10)
    }

    private func drip(_ visitor: NWConnection, _ rest: Data, _ part: Int) {
        guard !rest.isEmpty else { return visitor.send(content: nil, contentContext: .finalMessage, isComplete: true, completion: .idempotent) }
        visitor.send(content: Data(rest.prefix(part)), completion: .contentProcessed { [self] error in
            guard error == nil else { return visitor.cancel() }
            queue.asyncAfter(deadline: .now() + 0.1) { self.drip(visitor, Data(rest.dropFirst(part)), part) }
        })
    }
}

/// Refuses whatever isn't on this device, such as the subtitles that every account gets from an add-on of its own.
private final class NothingOutside: URLProtocol {
    static let session: URLSession = {
        let settings = URLSessionConfiguration.ephemeral
        settings.urlCache = nil
        settings.protocolClasses = [NothingOutside.self]
        return URLSession(configuration: settings)
    }()

    override class func canInit(with request: URLRequest) -> Bool { request.url?.host() != "127.0.0.1" }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() { client?.urlProtocol(self, didFailWithError: URLError(.cannotFindHost)) }
    override func stopLoading() {}
}

/// Downloads from the add-on's page to the film in the player, with a real server, PPlay's own core and network, and nothing made up in
/// between. In the same suite as the other tests of the core, because there is one per process.
extension CoreTests {
    @MainActor private struct Place {
        let folder = URL.temporaryDirectory.appending(path: "Service-\(UUID().uuidString)", directoryHint: .isDirectory)
        let service: FilmService
        let core: Core
        var kept: URL { folder.appending(path: "Downloads", directoryHint: .isDirectory) }

        init() async throws {
            service = try await FilmService()
            // Nothing in these tests asks anyone outside of this device.
            let network = CoreNetwork { request, answer in
                guard request.url?.host() == "127.0.0.1", request.url?.port != 11470 else { return answer(.success((404, Data()))) }
                CoreNetwork.live.send(request, answer)
            }
            core = Core(folder: folder.appending(path: "Core", directoryHint: .isDirectory), network: network)
            core.start()
            while core.phase == .starting { try await Task.sleep(for: .milliseconds(5)) }
            await core.settle()
            try await core.run(.findAddon(url: service.addon))
            try await until(10) { core.addonFound?.state == .ready }
            try await core.run(.installAddon)
            try await until(10) { core.addons.contains { $0.name == "Home Cloud" } }
        }

        func downloads(links: ((LinkFetcher.Way) -> URLSessionConfiguration)? = { _ in .ephemeral }) -> Downloads {
            let defaults = UserDefaults(suiteName: folder.lastPathComponent)!
            defaults.set(false, forKey: "DownloadsOnlyWiFi")
            return Downloads(folder: kept, defaults: defaults, torrents: NoTorrents(), links: links, plain: NothingOutside.session,
                             room: { _ in 100_000_000_000 })
        }

        /// As the button on a title's page does.
        func get(_ store: Downloads) async throws {
            let getter = DownloadGetter(store: store)
            getter.get(TitleRef(type: "movie", id: "tt1", name: "Kestrel Station", video: "tt1"), about: FilmAbout(title: "Kestrel Station"), with: core)
            try await until(30) { !getter.isBusy }
            #expect(getter.problem == nil)
            try #require(store.items.count == 1)
        }

        func until(_ seconds: Int, _ store: Downloads? = nil, _ isTrue: () -> Bool) async throws {
            let end = ContinuousClock.now + .seconds(seconds)
            while !isTrue() {
                let isOver = ContinuousClock.now > end
                try #require(!isOver, "\(store?.items.map { "\($0.state), \($0.bytes) bytes, \($0.subtitles.count) subtitles" } ?? []), asked \(service.state.withLock { $0.asked })")
                try await Task.sleep(for: .milliseconds(20))
            }
        }

        func expectTheFilm(_ store: Downloads) throws {
            let done = try #require(store.items.first), film = try #require(store.item(for: done))
            #expect(done.bytes == Int64(FilmService.film.count) && film.url.pathExtension == "mkv")
            #expect(try Data(contentsOf: film.url) == FilmService.film)
        }

        func end() async {
            await core.stop()
            service.stop()
            try? FileManager.default.removeItem(at: folder)
        }
    }

    private func withService(_ test: (Place) async throws -> Void) async throws {
        let place = try await Place()
        do { try await test(place) } catch {
            await place.end()
            throw error
        }
        await place.end()
    }

    @Test func aFilmComesInFromTheAddonToThePlayer() async throws {
        try await withService { place in
            let store = place.downloads()
            try await place.get(store)
            #expect(store.items[0].about.source?.hasSuffix("from Home Cloud") == true)
            try await place.until(20, store) { store.items[0].state == .done && store.items[0].subtitles.count == 1 }
            try place.expectTheFilm(store)
            store.flush()

            // After a restart, and without a connection.
            place.service.stop()
            let again = place.downloads()
            try place.expectTheFilm(again)
            let film = try #require(again.item(for: again.items[0])), words = try #require(film.subtitles.first)
            #expect(try String(contentsOf: words.url, encoding: .utf8) == FilmService.words)

            #if os(iOS)
            // Nothing that PPlay keeps has the viewer's key in it.
            for file in try #require(FileManager.default.enumerator(at: place.folder, includingPropertiesForKeys: [.isRegularFileKey])?.allObjects as? [URL]) {
                guard try file.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile == true else { continue }
                #expect(try Data(contentsOf: file).range(of: Data("MYSECRETKEY".utf8)) == nil, "\(file.lastPathComponent)")
            }
            #endif
        }
    }

    @Test func aBrokenConnectionGoesOnWhereItStopped() async throws {
        try await withService { place in
            place.service.state.withLock { $0.breaks = 1 }
            let store = place.downloads()
            try await place.get(store)
            try await place.until(30, store) { store.items[0].state == .done }
            try place.expectTheFilm(store)
            let starts = place.service.state.withLock { $0.starts }
            #expect(starts.count == 2 && starts[0] == 0 && starts[1] > 0, "\(starts)")
        }
    }

    @Test func aLinkThatRunsOutHalfwayIsAskedForAgain() async throws {
        try await withService { place in
            place.service.state.withLock { ($0.breaks, $0.runsOut) = (1, true) }
            let store = place.downloads()
            try await place.get(store)
            try await place.until(40, store) { store.items[0].state == .done }
            try place.expectTheFilm(store)
            #expect(store.items[0].origin.url?.path().contains("/2/") == true)
        }
    }

    @Test func aPausedOneGoesOnAfterARestart() async throws {
        try await withService { place in
            place.service.state.withLock { $0.speed = 600_000 }
            let store = place.downloads()
            try await place.get(store)
            let id = store.items[0].id
            try await place.until(20, store) { store.items[0].bytes > 700_000 }
            store.pause(id)
            await store.settled()
            store.flush()
            #expect(store.items[0].state == .paused)
            let had = store.items[0].bytes
            #expect(had > 0 && had < Int64(FilmService.film.count))

            place.service.state.withLock { $0.speed = 0 }
            let again = place.downloads()
            #expect(again.items[0].state == .paused && again.items[0].bytes == had)
            again.resume(id)
            try await place.until(20, again) { again.items[0].state == .done }
            try place.expectTheFilm(again)
            #expect(place.service.state.withLock { $0.starts.last ?? 0 } > 0, "it didn’t begin again")
        }
    }

    /// As in the app itself, where the system fetches the film, also while PPlay is closed.
    @Test func theSystemFetchesItForPPlay() async throws {
        try await withService { place in
            let name = "tests.\(UUID().uuidString)"
            let store = place.downloads { way in
                let settings = URLSessionConfiguration.background(withIdentifier: "\(name).\(way)")
                settings.isDiscretionary = false
                return settings
            }
            try await place.get(store)
            // The service of the system that does it can take its time, above all on a computer that has just started.
            try await place.until(90, store) { store.items[0].state == .done }
            try place.expectTheFilm(store)
        }
    }
}
