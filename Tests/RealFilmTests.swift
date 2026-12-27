import Foundation
import Network
import os
import Testing
@testable import PPlay

private let films = ProcessInfo.processInfo.environment["PPLAY_FILMS"].map { URL(filePath: $0, directoryHint: .isDirectory) }

/// Hands out one file, any part of it, and counts what it sent.
private final class FilmServer {
    let sent = OSAllocatedUnfairLock(initialState: 0)
    private let listener: NWListener
    private let data: Data
    private(set) var link = URL(string: "http://127.0.0.1")!

    init(_ file: URL) async throws {
        data = try Data(contentsOf: file)
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: parameters)
        let queue = DispatchQueue(label: "film server")
        listener.newConnectionHandler = { [weak self] visitor in
            visitor.start(queue: queue)
            self?.welcome(visitor)
        }
        await withCheckedContinuation { (ready: CheckedContinuation<Void, Never>) in
            listener.stateUpdateHandler = { if case .ready = $0 { ready.resume() } }
            listener.start(queue: queue)
        }
        // Not 127.0.0.1, which stands for a torrent.
        link = URL(string: "http://localhost:\(listener.port!.rawValue)/\(file.lastPathComponent)")!
    }

    private func welcome(_ visitor: NWConnection) {
        visitor.receive(minimumIncompleteLength: 1, maximumLength: 65536) { [weak self] head, _, _, _ in
            guard let self, let head, let text = String(data: head, encoding: .utf8) else { return visitor.cancel() }
            let from = text.firstMatch(of: /(?i)range: bytes=(\d+)-/).flatMap { Int($0.1) } ?? 0
            let answer = "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes \(from)-\(self.data.count - 1)/\(self.data.count)\r\n"
                + "Accept-Ranges: bytes\r\nContent-Length: \(self.data.count - from)\r\nConnection: close\r\n\r\n"
            visitor.send(content: Data(answer.utf8), completion: .contentProcessed { _ in self.send(from: from, to: visitor) })
        }
    }

    private func send(from: Int, to visitor: NWConnection) {
        let part = data[min(from, data.count)..<min(from + 16384, data.count)]
        guard !part.isEmpty else { return visitor.send(content: nil, isComplete: true, completion: .idempotent) }
        visitor.send(content: part, completion: .contentProcessed { [weak self] failed in
            guard failed == nil, let self else { return visitor.cancel() }
            self.sent.withLock { $0 += part.count }
            self.send(from: from + part.count, to: visitor)
        })
    }

    func stop() { listener.cancel() }
}

/// Plays small films in the real mpv, in a window of the app that runs the tests. Only runs when asked:
///     TEST_RUNNER_PPLAY_FILMS=<folder> xcodebuild test … -only-testing:PPlayTests/RealFilmTests
/// The folder needs film.mkv (a minute, with sound and two subtitles), silent.mkv (without sound), nolength.mkv (which
/// doesn't say how long it is) and dut.srt, eng.srt and fre.srt.
@Suite(.serialized, .enabled(if: films != nil)) @MainActor final class RealFilmTests: @MainActor PlayerBackendDelegate {
    private let player = MPVBackend()
    private var events: [String] = []
    private var time = 0.0, duration = 0.0, buffered = 0.0
    private var lengths: Set<Double> = []
    private var subtitles: [PlayerTrack] = []
    private var ends = 0, pictures = 0, ready = 0

    init() throws {
        player.delegate = self
        #if os(iOS)
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        let window = try #require(windows.first)
        player.view.frame = CGRect(x: 0, y: 0, width: 320, height: 180)
        window.addSubview(player.view)
        #endif
    }

    func backend(_ backend: PlayerBackend, _ event: PlayerEvent) {
        switch event {
        case .time(let time, let duration, let buffered):
            (self.time, self.duration, self.buffered) = (time, duration, buffered)
            lengths.insert(duration)
        case .tracks(_, let subtitles): self.subtitles = subtitles
        case .ended: ends += 1
        case .picture: pictures += 1
        case .ready: ready += 1
        case .failed(let message, _): Issue.record("Failed: \(message)")
        default: break
        }
    }

    private func close() {
        player.close()
        player.view.removeFromSuperview()
    }

    private func film(_ name: String) throws -> URL { try #require(films).appending(path: name) }

    private func wait(_ seconds: Double, _ what: Comment, until done: () -> Bool) async throws {
        let start = ContinuousClock.now
        while !done() {
            try #require(ContinuousClock.now - start < .seconds(seconds), what)
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    private func open(_ link: URL, at start: TimeInterval = 0, _ choices: PlayerChoices = PlayerChoices(), files: [String] = []) async throws {
        let (before, first) = (pictures, ready)
        let files = try files.map { PlayerItem.Subtitle(url: try film($0 + ".srt"), title: $0, language: $0) }
        player.open(PlayerItem(url: link, title: "A", subtitles: files, start: start), at: start, with: choices)
        try await wait(20, "the film to open") { pictures > before && ready > first }
    }

    @Test func aSkipToTheVeryEndWhilePausedStillEnds() async throws {
        defer { close() }
        try await open(film("film.mkv"))
        player.pause()
        try await Task.sleep(for: .seconds(1))
        let before = pictures
        player.seek(to: duration, exact: true)
        try await wait(5, "the last picture") { pictures > before }
        #expect(ends == 0)
        player.play()
        try await wait(5, "the end") { ends > 0 }
    }

    /// As when headphones come or go.
    @Test func aNewSoundOutputLeavesTheFilmWhereItWas() async throws {
        defer { close() }
        try await open(film("film.mkv"))
        try await wait(10, "time to pass") { time > 4 }
        let (place, start) = (time, ContinuousClock.now)
        player.soundMoved()
        try await Task.sleep(for: .seconds(3))
        let passed = Double((ContinuousClock.now - start).components.seconds)
        #expect(abs(time - place - passed) < 1.5)
        player.pause()
        try await Task.sleep(for: .milliseconds(500))
        let paused = time
        player.soundMoved()
        try await Task.sleep(for: .seconds(2))
        #expect(abs(time - paused) < 0.2)
        player.play()
        try await wait(5, "the film to go on") { time > paused + 1 }
    }

    private var shown: Int? { subtitles.first(where: \.selected)?.id }

    /// Two of the film's own, then the files.
    @Test func subtitleFilesKeepTheirPlaceWhenAFilmOpensAgain() async throws {
        defer { close() }
        let files = ["dut", "eng", "fre"]
        try await open(film("film.mkv"), PlayerChoices(subtitles: 0), files: files)
        try await wait(5, "the subtitles") { subtitles.count == 5 }
        #expect(shown == nil)
        for number in [4, 1, 5, 3] {
            player.selectSubtitles(number)
            try await wait(5, "number \(number)") { shown == number }
            try await Task.sleep(for: .milliseconds(500))
            #expect(shown == number)
            #expect(subtitles.map(\.id) == Array(1...5))
        }
        for number in [4, 2] {
            try await open(film("film.mkv"), at: 10, PlayerChoices(subtitles: number), files: files)
            try await wait(5, "number \(number) again") { shown == number }
            try await Task.sleep(for: .milliseconds(500))
            #expect(shown == number)
            #expect(subtitles.count == 5)
        }
    }

    @Test func aMissingSubtitleFileLeavesNone() async throws {
        defer { close() }
        try await open(film("film.mkv"), PlayerChoices(subtitles: 3), files: ["gone", "eng"])
        try await wait(5, "the player to notice") { subtitles.count == 4 && shown == nil }
        player.selectSubtitles(4)
        try await wait(5, "the other file") { shown == 4 }
        player.addSubtitles([PlayerItem.Subtitle(url: try film("dut.srt"), title: "Mine", language: "")])
        try await wait(5, "a fifth") { subtitles.count == 5 }
        #expect(shown == 4)
        player.selectSubtitles(5)
        try await wait(5, "the added file") { shown == 5 }
    }

    @Test func aFilmWithoutALengthHasNone() async throws {
        defer { close() }
        try await open(film("nolength.mkv"))
        try await wait(10, "time to pass") { time > 3 }
        #expect(lengths == [0])
        try await open(film("film.mkv"))        // and the next one has its own
        try await wait(10, "the length") { duration > 59 }
    }

    #if os(iOS)
    /// The app doesn't really leave, so the player hears of it from here.
    private func leave() async throws {
        player.pause()
        try await Task.sleep(for: .seconds(1))
        NotificationCenter.default.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
        try await Task.sleep(for: .seconds(2))
    }

    private func comeBack() { NotificationCenter.default.post(name: UIApplication.didBecomeActiveNotification, object: nil) }

    @Test func leavingAFilmKeepsWhatWasDownloaded() async throws {
        let server = try await FilmServer(film("film.mkv"))
        defer { close(); server.stop() }
        try await open(server.link)
        try await wait(20, "all of it") { buffered > 59 }
        try await Task.sleep(for: .seconds(1))
        let sent = server.sent.withLock { $0 }
        try await leave()
        comeBack()
        try await Task.sleep(for: .seconds(1))
        let (place, before) = (time, pictures)
        player.play()
        try await wait(10, "the film to go on") { time > place + 2 }
        #expect(server.sent.withLock { $0 } == sent)
        player.seek(to: 40, exact: true)
        try await wait(10, "a picture") { pictures > before && time > 40 }
        #expect(server.sent.withLock { $0 } == sent)
    }

    @Test func leavingAFilmWithoutSoundIsNotItsEnd() async throws {
        defer { close() }
        try await open(film("silent.mkv"))
        try await wait(10, "time to pass") { time > 2 }
        try await leave()
        #expect(ends == 0)
        comeBack()
        try await Task.sleep(for: .seconds(1))
        let place = time
        player.play()
        try await wait(10, "the film to go on") { time > place + 1 }
        #expect(time < place + 5)
        player.seek(to: 59, exact: true)
        try await wait(10, "the end") { ends == 1 }
    }
    #endif

    @Test func picturesForTheTimelineComeFromAnywhere() async throws {
        let server = try await FilmServer(film("film.mkv"))
        defer { server.stop() }
        let taker = try #require(FilmPictures.of(PlayerItem(url: server.link, title: "Film"), trustsServer: false))
        defer { taker.stop() }
        for place in [40, 5, 30] {
            let picture = try #require(await taker.picture(at: place))
            #expect(picture.width == 480 && picture.height > 200)
        }
    }
}
