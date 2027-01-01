import Foundation
import Network
import os
import Testing
@testable import PPlay

@Suite struct DoorwayTests {
    /// Answers every request with the same bytes, as the app's own servers do.
    /// - Parameters:
    ///   - wait: how long it thinks about the answer.
    ///   - ends: it closes the connection after that.
    private func server(_ body: Data, after wait: TimeInterval = 0, ends: Bool = false) async throws -> (NWListener, URL) {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let listener = try NWListener(using: parameters)
        let queue = DispatchQueue(label: "server")
        listener.newConnectionHandler = { visitor in
            visitor.start(queue: queue)
            visitor.receive(minimumIncompleteLength: 1, maximumLength: 65536) { _, _, _, _ in
                let head = "HTTP/1.1 200 OK\r\nContent-Length: \(body.count)\r\n\r\n"
                queue.asyncAfter(deadline: .now() + wait) {
                    visitor.send(content: Data(head.utf8) + body, contentContext: ends ? .finalMessage : .defaultMessage, isComplete: true, completion: .contentProcessed { _ in
                        // A connection that nobody holds is gone, with what the other side hasn't taken yet.
                        queue.asyncAfter(deadline: .now() + 20) { visitor.cancel() }
                    })
                }
            }
        }
        await withCheckedContinuation { (ready: CheckedContinuation<Void, Never>) in
            listener.stateUpdateHandler = { if case .ready = $0 { ready.resume() } }
            listener.start(queue: queue)
        }
        return (listener, URL(string: "http://127.0.0.1:\(listener.port!.rawValue)/secret/film.mp4")!)
    }

    @Test func passesTheFilmOn() async throws {
        let film = Data((0..<3_000_000).map { UInt8(truncatingIfNeeded: $0 &* 31) })
        let (listener, link) = try await server(film)
        defer { listener.cancel() }
        let door = try #require(Doorway(to: link, onlyHere: true))
        let opened = await withCheckedContinuation { answer in door.open(link) { answer.resume(returning: $0) } }
        let outside = try #require(opened)
        #expect(outside.path() == link.path())
        #expect(outside.port != link.port)
        let (data, _) = try await URLSession.shared.data(from: outside)
        #expect(data == film)
        door.close()
        await #expect(throws: (any Error).self) { try await URLSession(configuration: .ephemeral).data(from: outside) }
    }

    /// Asks as a television does, and reads until the other side has nothing more to say.
    private final class Television: @unchecked Sendable {
        private let connection: NWConnection, queue = DispatchQueue(label: "television")
        private var got = Data()
        private var answer: CheckedContinuation<Data, Never>?

        init(_ link: URL) { connection = NWConnection(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: UInt16(link.port ?? 0)) ?? .any, using: .tcp) }

        /// - Parameter isDone: it closes its own side after the question, and still wants the answer.
        func ask(_ path: String, isDone: Bool = false) async -> Data {
            await withCheckedContinuation { answer in
                queue.async {
                    self.answer = answer
                    self.connection.start(queue: self.queue)
                    let head = "GET \(path) HTTP/1.1\r\nHost: door\r\nUser-Agent: AppleCoreMedia/1.0 (Apple TV; U)\r\n\r\n"
                    self.connection.send(content: Data(head.utf8), contentContext: isDone ? .finalMessage : .defaultMessage, isComplete: true, completion: .idempotent)
                    self.read()
                    self.queue.asyncAfter(deadline: .now() + 20) { self.connection.cancel() }
                }
            }
        }

        private func read() {
            connection.receive(minimumIncompleteLength: 1, maximumLength: 1 << 20) { data, _, done, error in
                if let data { self.got += data }
                guard done || error != nil else { return self.read() }
                self.connection.cancel()
                self.answer?.resume(returning: self.got)
                self.answer = nil
            }
        }
    }

    private func opened(_ door: Doorway, _ link: URL) async throws -> URL {
        let found: URL? = await withCheckedContinuation { answer in door.open(link) { answer.resume(returning: $0) } }
        return try #require(found)
    }

    @Test func knowsATelevisionFromThisDevice() async throws {
        let (listener, link) = try await server(Data("film".utf8), ends: true)
        defer { listener.cancel() }
        let own = try #require(Doorway(to: link, onlyHere: true)), other = try #require(Doorway(to: link, onlyHere: true, own: []))
        defer { own.close(); other.close() }
        let told = OSAllocatedUnfairLock(initialState: 0)
        own.onAppleTV = { told.withLock { $0 += 10 } }
        other.onAppleTV = { told.withLock { $0 += 1 } }
        for door in [own, other] {
            let answer = await Television(try await opened(door, link)).ask(link.path())
            #expect(answer.suffix(4) == Data("film".utf8))
        }
        #expect(own.heard.visits == 0 && own.heard.own == 1 && own.heard.agent == nil && own.heard.paths.isEmpty)
        #expect(other.heard.visits == 1 && other.heard.isAppleTV && other.heard.paths == ["film"] && other.heard.askedForPicture)
        #expect(told.withLock { $0 } == 1)
    }

    @Test func whoeverHasAskedStillGetsTheAnswer() async throws {
        let film = Data((0..<2_000_000).map { UInt8(truncatingIfNeeded: $0 &* 17) })
        let (listener, link) = try await server(film, after: 0.5, ends: true)
        defer { listener.cancel() }
        let door = try #require(Doorway(to: link, onlyHere: true))
        defer { door.close() }
        let answer = await Television(try await opened(door, link)).ask(link.path(), isDone: true)
        #expect(answer.suffix(film.count) == film)
    }

    /// The app's own server is gone for a moment after the app was asleep. Waiting for it would keep the television from asking again.
    @Test func aServerThatIsGoneEndsTheVisit() async throws {
        let (listener, link) = try await server(Data())
        let door = try #require(Doorway(to: link, onlyHere: true))
        defer { door.close() }
        let outside = try await opened(door, link)
        listener.cancel()
        try await Task.sleep(for: .milliseconds(300))
        let began = ContinuousClock.now
        let answer = await Television(outside).ask(link.path())
        #expect(answer.isEmpty)
        #expect(began.duration(to: .now) < .seconds(8))
    }

    @Test func picksAnAddressThatATelevisionReaches() {
        func best(_ places: (String, String)...) -> String? { Doorway.best(of: places.map { .init(network: $0.0, address: $0.1) }) }
        #expect(best(("lo0", "127.0.0.1"), ("en0", "192.168.1.20")) == "192.168.1.20")
        // A cable to a computer, and a network that only knows IPv6.
        #expect(best(("en2", "169.254.10.2"), ("en0", "192.168.1.20")) == "192.168.1.20")
        #expect(best(("en0", "192.0.0.2"), ("bridge100", "172.20.10.1")) == "172.20.10.1")
        #expect(best(("en2", "169.254.10.2"), ("utun3", "10.8.0.2"), ("pdp_ip0", "10.20.30.40")) == nil)
        #expect(best(("bridge100", "172.20.10.1"), ("en0", "10.0.0.5")) == "10.0.0.5")
    }

    @Test func comparesAddressesAsTheyCome() {
        #expect(Doorway.plain("::ffff:192.168.1.20%en0") == "192.168.1.20")
        #expect(Doorway.plain("192.168.1.20%en0") == "192.168.1.20")
        #expect(Doorway.plain("fe80::1%en0") == "fe80::1")
    }

    @Test func opensOnlyForThisApp() {
        #expect(Doorway(to: URL(string: "https://example.com/film.mp4")!) == nil)
    }
}
