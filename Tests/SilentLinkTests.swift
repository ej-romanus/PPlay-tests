import Foundation
import Network
import os
import Testing
#if os(iOS)
import UIKit
#endif
@testable import PPlay

/// A server that says nothing to its first visitors, and gives every later one a file that isn't a film.
private final class SlowServer {
    let visits = OSAllocatedUnfairLock(initialState: 0)
    private let listener: NWListener
    private(set) var link = URL(string: "http://127.0.0.1")!

    init(silentFor silent: Int) async throws {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: parameters)
        let queue = DispatchQueue(label: "slow server"), visits = self.visits
        listener.newConnectionHandler = { visitor in
            let number = visits.withLock { $0 += 1; return $0 }
            visitor.start(queue: queue)
            visitor.receive(minimumIncompleteLength: 1, maximumLength: 65536) { _, _, _, _ in
                guard number > silent else { return }
                let body = Data(repeating: 1, count: 262_144)
                let head = "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-262143/300000\r\nContent-Length: 262144\r\n\r\n"
                visitor.send(content: Data(head.utf8) + body, completion: .idempotent)
            }
        }
        await withCheckedContinuation { (ready: CheckedContinuation<Void, Never>) in
            listener.stateUpdateHandler = { if case .ready = $0 { ready.resume() } }
            listener.start(queue: queue)
        }
        link = URL(string: "http://127.0.0.1:\(listener.port!.rawValue)/film.mkv")!
    }

    func stop() { listener.cancel() }
}

@Suite @MainActor struct SilentLinkTests {
    private func ask(_ server: SlowServer) async -> FilmAnswer {
        let reader = AppleFilmReader(patience: 0.3, limit: 2)
        defer { reader.stop() }
        return await withCheckedContinuation { answer in
            reader.read(PlayerItem(url: server.link, title: "A"), at: 0, pick: .automatic) { answer.resume(returning: $0) }
        }
    }

    @Test func aSilentLinkGetsASecondConnection() async throws {
        let server = try await SlowServer(silentFor: 1)
        defer { server.stop() }
        guard case .unknown = await ask(server) else {
            Issue.record("It answered, but isn’t a film")
            return
        }
        #expect(server.visits.withLock { $0 } > 1)
    }

    @Test func aLinkThatAnswersIsNotSilent() async throws {
        let server = try await SlowServer(silentFor: 0)
        defer { server.stop() }
        guard case .unknown = await ask(server) else {
            Issue.record("It answered, but isn’t a film")
            return
        }
    }

    @Test func aLinkThatNeverAnswersIsSilent() async throws {
        let server = try await SlowServer(silentFor: .max)
        defer { server.stop() }
        guard case .silent = await ask(server) else {
            Issue.record("Nothing came")
            return
        }
        #expect(server.visits.withLock { $0 } == 2)
    }

    #if os(iOS)
    /// The film goes on without them, and the viewer hears why, instead of waiting for minutes.
    @Test(arguments: [PlayerPick.mpv, .apple]) func subtitlesThatNeverComeAreGivenUp(pick: PlayerPick) async throws {
        let server = try await SlowServer(silentFor: .max)
        defer { server.stop() }
        let store = try #require(UserDefaults(suiteName: "SilentLinkTests-\(UUID().uuidString)"))
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/anime.mkv")
        let lines = PlayerItem.Subtitle(url: server.link.deletingLastPathComponent().appending(path: "lines.srt"), title: "Lines", language: "fre")
        let model = PlayerModel(item: PlayerItem(url: film, title: "A", subtitles: [lines]), pick: pick, reader: { AppleFilmReader() },
                                wishes: TrackWishes(title: "tt1", store: store))
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let window = try #require(scenes.first?.windows.first)
        var placed: UIView?
        defer {
            model.close()
            placed?.removeFromSuperview()
        }
        func wait(_ seconds: Double, until done: () -> Bool) async throws -> Bool {
            let end = ContinuousClock.now + .seconds(seconds)
            while !done() {
                if ContinuousClock.now > end { return false }
                if let view = model.picture, view !== placed {
                    placed = view
                    view.frame = CGRect(x: 0, y: 0, width: 960, height: 540)
                    window.addSubview(view)
                }
                try await Task.sleep(for: .milliseconds(50))
            }
            return true
        }
        model.start(outOfSight: false)
        let isThere = try await wait(45) { model.showing && model.phase == .ready && model.subtitles.contains { $0.name.contains("Lines") } }
        try #require(isThere, "\(pick): \(model.phase), showing \(model.showing), subtitles \(model.subtitles.map(\.name))")
        model.pause()
        let place = try #require(model.subtitles.first { $0.name.contains("Lines") })
        model.selectSubtitles(place.id)
        #expect(try await wait(30) { model.notice?.contains("can’t be loaded") == true && !model.subtitles.contains(where: \.selected) }, "\(model.notice ?? "no word of it")")
    }
    #endif
}
