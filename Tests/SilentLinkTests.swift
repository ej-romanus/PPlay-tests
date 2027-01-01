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

/// A server with a real film, which can stop answering for a while. What was asked meanwhile never gets an answer.
private final class HangingServer {
    let hangs = OSAllocatedUnfairLock(initialState: false)
    /// Says no to whoever asks for the missing part, instead of nothing.
    let refuses = OSAllocatedUnfairLock(initialState: false)
    let heals = OSAllocatedUnfairLock(initialState: false)
    private let listener: NWListener
    private(set) var link = URL(string: "http://127.0.0.1")!

    /// What lies in the missing part is never sent. Only a server at 127.0.0.1 isn't asked again, as PPlay's own for torrents.
    init(_ film: URL, missing: Range<Int>? = nil, host: String = "localhost") async throws {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: parameters)
        let queue = DispatchQueue(label: "hanging server"), serves = Serves(all: try Data(contentsOf: film), missing: missing, hangs: hangs, refuses: refuses, heals: heals)
        listener.newConnectionHandler = { visitor in
            visitor.start(queue: queue)
            Self.serve(visitor, serves, Data())
        }
        await withCheckedContinuation { (ready: CheckedContinuation<Void, Never>) in
            listener.stateUpdateHandler = { if case .ready = $0 { ready.resume() } }
            listener.start(queue: queue)
        }
        link = URL(string: "http://\(host):\(listener.port!.rawValue)/film.mkv")!
    }

    private struct Serves: Sendable {
        let all: Data, missing: Range<Int>?
        let hangs, refuses, heals: OSAllocatedUnfairLock<Bool>
    }

    private static func serve(_ visitor: NWConnection, _ serves: Serves, _ before: Data) {
        let all = serves.all, missing = serves.missing
        visitor.receive(minimumIncompleteLength: 1, maximumLength: 65536) { data, _, isOver, error in
            guard let data, error == nil else { return }
            let asked = before + data
            guard let words = String(data: asked, encoding: .utf8), words.hasSuffix("\r\n\r\n") else {
                return isOver ? () : serve(visitor, serves, asked)
            }
            if serves.hangs.withLock({ $0 }) { return }
            let range = words.lowercased().components(separatedBy: "range: bytes=").dropFirst().first?.prefix { $0 != "\r" }.split(separator: "-") ?? []
            let from = min(all.count - 1, range.first.flatMap { Int($0) } ?? 0), to = min(all.count - 1, range.dropFirst().first.flatMap { Int($0) } ?? all.count - 1)
            let part = all.subdata(in: from..<max(from, to) + 1)
            let head = "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes \(from)-\(max(from, to))/\(all.count)\r\nContent-Length: \(part.count)\r\n\r\n"
            if let missing, missing.overlaps(from..<max(from, to) + 1), !words.hasPrefix("HEAD"), !serves.heals.withLock({ $0 }) {
                let refuses = serves.refuses.withLock { $0 }
                if refuses, missing.contains(from) {
                    let no = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    return visitor.send(content: Data(no.utf8), completion: .contentProcessed { _ in visitor.cancel() })
                }
                return visitor.send(content: Data(head.utf8) + part.prefix(max(0, missing.lowerBound - from)), completion: .contentProcessed { _ in
                    if refuses { visitor.cancel() }
                })
            }
            visitor.send(content: Data(head.utf8) + (words.hasPrefix("HEAD") ? Data() : part), completion: .contentProcessed { _ in
                if !isOver { serve(visitor, serves, Data()) }
            })
        }
    }

    func stop() { listener.cancel() }
}

@Suite @MainActor struct SilentLinkTests {
    init() { UserDefaults.standard.register(defaults: ["silent": true]) }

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
        #expect(server.visits.withLock { $0 } >= 2)
    }

    @Test func aSilentLinkIsLeftForANewOne() async throws {
        let old = try await SlowServer(silentFor: .max)
        let new = try await HangingServer(URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/anime.mkv"))
        defer {
            old.stop()
            new.stop()
        }
        let reader = AppleFilmReader(patience: 1, limit: 20)
        defer { reader.stop() }
        var asked = 0
        reader.onSilence = { [weak reader] in
            asked += 1
            if asked == 1 { reader?.renew(PlayerItem(url: new.link, title: "A")) }
        }
        let answer = await withCheckedContinuation { answer in
            reader.read(PlayerItem(url: old.link, title: "A"), at: 0, pick: .apple) { answer.resume(returning: $0) }
        }
        #expect(asked > 0 && reader.firstHangs)
        switch answer {
        case .apple, .mpv: break
        case .unknown, .silent: Issue.record("The new link wasn’t read: \(answer)")
        }
    }

    #if os(iOS)
    /// In mpv the rest of the film would have no grain, and its subtitles would be somewhere else.
    @Test(arguments: ["127.0.0.1", "localhost"]) func aFilmStaysInApplesPlayerWhenItsServerHangsForAWhile(host: String) async throws {
        let server = try await HangingServer(URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/anime.mkv"), host: host)
        defer { server.stop() }
        let model = PlayerModel(item: PlayerItem(url: server.link, title: "A"), pick: .apple, reader: { AppleFilmReader() }, wishes: TrackWishes())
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
        try #require(try await wait(45) { model.showing && model.phase == .ready }, "\(model.phase)")
        try #require(model.usesApple)
        let player = model.picture
        // The connection breaks, and the new one hangs.
        server.hangs.withLock { $0 = true }
        model.retry()
        #expect(!model.showing)
        try await Task.sleep(for: .seconds(5))
        #expect(!model.showing, "nothing came, so there is nothing to show")
        server.hangs.withLock { $0 = false }
        #expect(try await wait(45) { model.showing && model.phase == .ready }, "\(model.phase)")
        #expect(model.usesApple && model.picture === player)
    }

    /// The server goes quiet for good in the middle, and the add-on knows the file somewhere else. Nobody notices.
    @Test func aFilmGoesOnElsewhereWhenItsServerGoesQuiet() async throws {
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/longsound.mkv")
        let quiet = try await HangingServer(film, missing: 350_000..<577_000), other = try await HangingServer(film)
        defer {
            quiet.stop()
            other.stop()
        }
        let model = PlayerModel(item: PlayerItem(url: quiet.link, title: "A"), pick: .apple, reader: { AppleFilmReader() }, wishes: TrackWishes())
        var asked = 0
        model.onRenew = { asked += 1; return PlayerItem(url: other.link, title: "A") }
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let window = try #require(scenes.first?.windows.first)
        var placed: UIView?, opened = 0, wasOpening = false
        defer {
            model.close()
            placed?.removeFromSuperview()
        }
        let end = ContinuousClock.now + .seconds(140)
        model.start(outOfSight: false)
        while model.time < 58, ContinuousClock.now < end {
            if let view = model.picture, view !== placed {
                placed = view
                view.frame = CGRect(x: 0, y: 0, width: 960, height: 540)
                window.addSubview(view)
            }
            if model.phase == .opening, !wasOpening { opened += 1 }
            wasOpening = model.phase == .opening
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(model.time >= 58 && model.usesApple, "\(model.phase) at \(model.time)")
        #expect(asked == 1 && opened == 1, "asked \(asked) times, opened \(opened) times")
    }

    /// Seen on an iPad: Apple's player gave the film up in the middle, because pieces failed to come, and mpv had the rest.
    @Test func aFilmThatApplesPlayerGivesUpInTheMiddleIsOpenedThereAgain() async throws {
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/longsound.mkv")
        let server = try await HangingServer(film, missing: 350_000..<577_000)
        server.refuses.withLock { $0 = true }
        defer { server.stop() }
        let model = PlayerModel(item: PlayerItem(url: server.link, title: "A"), pick: .apple, reader: { AppleFilmReader() }, wishes: TrackWishes())
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let window = try #require(scenes.first?.windows.first)
        var placed: UIView?, stood = 0, last = 0.0
        defer {
            model.close()
            placed?.removeFromSuperview()
        }
        let end = ContinuousClock.now + .seconds(140)
        model.start(outOfSight: false)
        while model.time < 60, ContinuousClock.now < end {
            if let view = model.picture, view !== placed {
                placed = view
                view.frame = CGRect(x: 0, y: 0, width: 960, height: 540)
                window.addSubview(view)
            }
            // After 12 seconds of standing still the server is well again.
            stood = model.time == last ? stood + 1 : 0
            last = model.time
            if model.time > 30, stood > 240 { server.heals.withLock { $0 = true } }
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(model.time >= 60 && model.usesApple, "\(model.phase) at \(model.time), healed \(server.heals.withLock { $0 })")
    }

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
