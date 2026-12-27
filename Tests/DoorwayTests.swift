import Foundation
import Network
import Testing
@testable import PPlay

@Suite struct DoorwayTests {
    /// Answers every request with the same bytes, as the app's own servers do.
    private func server(_ body: Data) async throws -> (NWListener, URL) {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let listener = try NWListener(using: parameters)
        let queue = DispatchQueue(label: "server")
        listener.newConnectionHandler = { visitor in
            visitor.start(queue: queue)
            visitor.receive(minimumIncompleteLength: 1, maximumLength: 65536) { _, _, _, _ in
                let head = "HTTP/1.1 200 OK\r\nContent-Length: \(body.count)\r\n\r\n"
                visitor.send(content: Data(head.utf8) + body, completion: .idempotent)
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

    @Test func opensOnlyForThisApp() {
        #expect(Doorway(to: URL(string: "https://example.com/film.mp4")!) == nil)
    }
}
