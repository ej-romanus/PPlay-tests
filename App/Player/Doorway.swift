import Foundation
import Network

/// Lets a television fetch what a server in this app only gives to this device. It opens for one server, never on
/// mobile data, and passes bytes on as they are. The path in those links can't be guessed.
final class Doorway {
    /// What came in from other devices. That is all this app ever learns from a television about a film.
    struct Heard: Equatable {
        /// How many connections, and how many of this device's own player.
        var visits = 0, own = 0
        /// What the last one calls itself, such as "AppleCoreMedia/1.0.0 (Apple TV; …)".
        var agent: String?
        /// The last three things it asked for, without the part of the address that keeps the film private.
        var paths: [String] = []
        /// When it last asked, on the clock that never jumps.
        var askedAt: TimeInterval = -.infinity
        /// It asked for a part of the picture, and not only for lists.
        var askedForPicture = false

        /// - Parameter isList: the link leads to a list of pieces, and not to one file.
        mutating func hear(_ request: String, isList: Bool, at now: TimeInterval) {
            let lines = request.split(whereSeparator: \.isNewline), words = lines.first?.split(separator: " ") ?? []
            guard words.count > 1 else { return }
            askedAt = now
            let name = words[1].prefix { $0 != "?" }.split(separator: "/").last.map(String.init) ?? "/"
            // Another film's name can be in the address of a file.
            paths = (paths + [isList ? name : "film"]).suffix(3)
            // The converter calls sound a… and subtitles s….
            if !isList || name.hasSuffix(".m4s") && !name.hasPrefix("a") && !name.hasPrefix("s") { askedForPicture = true }
            if let line = lines.first(where: { $0.lowercased().hasPrefix("user-agent:") }) {
                agent = String(line.dropFirst("user-agent:".count).trimmingCharacters(in: .whitespaces).prefix(160))
            }
        }

        /// It changes to another sound without stopping. Other makes are reported to freeze.
        var isAppleTV: Bool { agent.map(Self.isAppleTV) ?? false }
        static func isAppleTV(_ agent: String) -> Bool { agent.contains("Apple TV") || agent.contains("AppleTV") }

        /// For PlayerLog.
        var words: String {
            guard visits > 0 else { return own > 0 ? "no other device came to the door" : "nobody came to the door" }
            return "\(visits) visits by \(agent ?? "someone without a name"), last asked for \(paths.isEmpty ? "nothing" : paths.joined(separator: " "))"
        }
    }

    /// One connection from outside, and the one to the server that belongs to it.
    private final class Visit {
        let visitor: NWConnection, inside: NWConnection, isOwn: Bool
        /// Ways on which everything has been said: 2 when nothing is left to do.
        var ended = 0
        /// The server has said something.
        var isAnswered = false
        /// What came of the request that is still on its way.
        var request = Data()

        init(_ visitor: NWConnection, _ inside: NWConnection, isOwn: Bool) { (self.visitor, self.inside, self.isOwn) = (visitor, inside, isOwn) }
    }

    private let listener: NWListener
    private let server: NWEndpoint
    private let host: String
    private let isList: Bool
    /// This device's own addresses.
    private let own: Set<String>
    private let queue = DispatchQueue(label: "com.pplay.doorway", qos: .userInitiated)
    // Only touched on that queue.
    private var visits: [ObjectIdentifier: Visit] = [:]
    private var notes = Heard()
    private var told = false
    /// Called once, on that queue, before the server gets the first request of an Apple TV. Set it before `open`.
    var onAppleTV: (() -> Void)?

    /// Nil when the link isn't one of this app's own, or without a network that others are on.
    /// - Parameters:
    ///   - onlyHere: for tests it can open to this device only.
    ///   - own: this device's addresses, for tests that play a television.
    init?(to link: URL, onlyHere: Bool = false, own: Set<String>? = nil) {
        let parameters = NWParameters.tcp
        parameters.prohibitedInterfaceTypes = [.cellular]
        if onlyHere { parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any) }
        let places = Self.places()
        guard link.host() == "127.0.0.1", let port = link.port.flatMap({ NWEndpoint.Port(rawValue: UInt16(clamping: $0)) }),
              let host = onlyHere ? "127.0.0.1" : Self.best(of: places), let listener = try? NWListener(using: parameters) else { return nil }
        self.listener = listener
        self.host = host
        self.own = own ?? Set(places.map(\.address)).union(["127.0.0.1", "::1"])
        isList = link.pathExtension == "m3u8"
        server = .hostPort(host: "127.0.0.1", port: port)
    }

    /// Answers once, on the main thread, with the same link as the television has to ask for it. Nil without a network.
    func open(_ link: URL, answer: @escaping (URL?) -> Void) {
        var answer: ((URL?) -> Void)? = answer
        func say(_ found: URL?) {
            let once = answer
            answer = nil
            DispatchQueue.main.async { once?(found) }
        }
        listener.newConnectionHandler = { [weak self] in self?.welcome($0) }
        listener.stateUpdateHandler = { [weak self] state in
            switch state {
            case .ready:
                var parts = URLComponents(url: link, resolvingAgainstBaseURL: false)
                parts?.host = self?.host
                parts?.port = self?.listener.port.map { Int($0.rawValue) }
                say(self == nil ? nil : parts?.url)
            case .waiting:
                // For a moment that is nothing. The film doesn't wait for a network that may never come.
                self?.queue.asyncAfter(deadline: .now() + 3) { say(nil) }
            case .failed(let error):
                PlayerLog.note("The door for a television closed by itself: \(PlayerLog.words(error))")
                say(nil)
            case .cancelled: say(nil)
            default: break
            }
        }
        listener.start(queue: queue)
    }

    func close() {
        listener.cancel()
        queue.async {
            self.visits.values.forEach(Self.end)
            self.visits = [:]
        }
    }

    /// What was heard so far. On the main thread, where it doesn't have to wait: nothing on that queue takes long.
    var heard: Heard { queue.sync { notes } }

    /// The device still has the address that this door was opened at.
    var isWhereItWas: Bool { host == "127.0.0.1" || Self.places().contains { $0.address == host } }

    private func welcome(_ visitor: NWConnection) {
        let inside = NWConnection(to: server, using: .tcp)
        let id = ObjectIdentifier(visitor)
        let visit = Visit(visitor, inside, isOwn: own.contains(Self.address(of: visitor.endpoint)))
        visits[id] = visit
        if visit.isOwn { notes.own += 1 } else { notes.visits += 1 }
        let leave = { [weak self] in
            Self.end(visit)
            self?.visits[id] = nil
        }
        // The server is gone for a moment, as after the app was asleep. A television that waits for an answer asks nobody else, and one whose
        // connection ends asks again.
        inside.stateUpdateHandler = { state in
            switch state {
            case .waiting: leave()
            // Once it has begun to answer, `carry` finds out by itself, after it has passed on what is still here.
            case .failed: if !visit.isAnswered { leave() }
            default: break
            }
        }
        visitor.stateUpdateHandler = { if case .failed = $0 { leave() } }
        visitor.start(queue: queue)
        inside.start(queue: queue)
        carry(visit, from: visitor, to: inside, end: leave)
        carry(visit, from: inside, to: visitor, end: leave)
    }

    private static func end(_ visit: Visit) {
        for one in [visit.visitor, visit.inside] {
            one.stateUpdateHandler = nil
            one.cancel()
        }
    }

    /// Reads on once the other side has taken what came before, so nothing piles up here. A side that has said everything can still get its
    /// answer, so the other way stays open until that ends too.
    private func carry(_ visit: Visit, from: NWConnection, to: NWConnection, end: @escaping () -> Void) {
        from.receive(minimumIncompleteLength: 1, maximumLength: 256 << 10) { [weak self] data, _, done, error in
            // A server that breaks off has still said what came before, and that may not have arrived yet.
            let isOver = done || (error != nil && from === visit.inside)
            guard let self, isOver || (error == nil && data?.isEmpty == false) else { return end() }
            if from === visit.inside, data != nil { visit.isAnswered = true }
            if from === visit.visitor, !visit.isOwn, let data { self.listen(visit, data) }
            // A server that takes nothing more can still have an answer on its way out.
            let broke = { if from === visit.inside || !visit.isAnswered { end() } }
            guard isOver else {
                return to.send(content: data, completion: .contentProcessed { [weak self] failed in
                    guard let self, failed == nil else { return broke() }
                    self.carry(visit, from: from, to: to, end: end)
                })
            }
            visit.ended += 1
            to.send(content: data, contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { [weak self] failed in
                guard let self, failed == nil else { return broke() }
                // "Processed" only means that the system has it. What a slow television hasn't taken yet would be lost with the connection, also
                // when it has closed its own side, so it has a while.
                if from === visit.inside || visit.ended == 2 { self.queue.asyncAfter(deadline: .now() + 20, execute: end) }
            })
        }
    }

    /// Requests have nothing after their head, so what a visitor says is one head after another.
    private func listen(_ visit: Visit, _ data: Data) {
        visit.request.append(data)
        while let end = visit.request.range(of: Data("\r\n\r\n".utf8)) {
            notes.hear(String(decoding: visit.request[..<end.lowerBound], as: UTF8.self), isList: isList, at: ProcessInfo.processInfo.systemUptime)
            visit.request = Data(visit.request[end.upperBound...])
            if !told, notes.isAppleTV {
                told = true
                onAppleTV?()
            }
        }
        if visit.request.count > 16 << 10 { visit.request = Data() }
    }

    /// An address as it is compared here: IPv4 can come inside of IPv6, and with the name of a network behind it.
    static func plain(_ address: String) -> String {
        let bare = address.prefix { $0 != "%" }.lowercased()
        return bare.hasPrefix("::ffff:") && bare.contains(".") ? String(bare.dropFirst(7)) : bare
    }

    private static func address(of endpoint: NWEndpoint) -> String {
        guard case .hostPort(let host, _) = endpoint else { return "" }
        return plain("\(host)")
    }

    struct Place: Equatable {
        /// The network's name in the system, such as "en0".
        var network: String
        var address: String
    }

    /// This device's own on Wi-Fi or a cable, or else on the network it makes itself for others. Two kinds lead nowhere: a cable to a computer
    /// gives itself one that begins with 169.254, and a network that only knows IPv6 a made-up one that begins with 192.0.0.
    static func best(of places: [Place]) -> String? {
        let known = places.filter { !$0.address.hasPrefix("169.254.") && !$0.address.hasPrefix("192.0.0.") }
        return (known.first { $0.network.hasPrefix("en") } ?? known.first { $0.network.hasPrefix("bridge") })?.address
    }

    /// Every IPv4 address that this device has now.
    private static func places() -> [Place] {
        var first: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&first) == 0 else { return [] }
        defer { freeifaddrs(first) }
        var next = first, found: [Place] = []
        while let one = next?.pointee {
            next = one.ifa_next
            guard let address = one.ifa_addr, address.pointee.sa_family == sa_family_t(AF_INET),
                  one.ifa_flags & UInt32(IFF_UP) != 0, one.ifa_flags & UInt32(IFF_RUNNING) != 0 else { continue }
            var text = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            guard getnameinfo(address, socklen_t(address.pointee.sa_len), &text, socklen_t(text.count), nil, 0, NI_NUMERICHOST) == 0 else { continue }
            found.append(Place(network: String(cString: one.ifa_name), address: String(cString: text)))
        }
        return found
    }
}
