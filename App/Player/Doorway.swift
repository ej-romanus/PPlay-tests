import Foundation
import Network

/// Lets a television fetch what a server in this app only gives to this device. It opens for one server, never on
/// mobile data, and passes bytes on as they are. The path in those links can't be guessed.
final class Doorway {
    private let listener: NWListener
    private let server: NWEndpoint
    private let host: String?
    private let queue = DispatchQueue(label: "com.pplay.doorway", qos: .userInitiated)
    private var visitors: [ObjectIdentifier: (NWConnection, NWConnection)] = [:]

    /// Nil when the link isn't one of this app's own. For tests it can open to this device only.
    init?(to link: URL, onlyHere: Bool = false) {
        let parameters = NWParameters.tcp
        parameters.prohibitedInterfaceTypes = [.cellular]
        if onlyHere { parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any) }
        host = onlyHere ? "127.0.0.1" : Self.address()
        guard link.host() == "127.0.0.1", let port = link.port.flatMap({ NWEndpoint.Port(rawValue: UInt16(clamping: $0)) }),
              let listener = try? NWListener(using: parameters) else { return nil }
        self.listener = listener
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
                say(self?.host == nil ? nil : parts?.url)
            case .failed, .cancelled: say(nil)
            default: break
            }
        }
        listener.start(queue: queue)
    }

    func close() {
        listener.cancel()
        queue.async {
            self.visitors.values.forEach { $0.0.cancel(); $0.1.cancel() }
            self.visitors = [:]
        }
    }

    private func welcome(_ visitor: NWConnection) {
        let inside = NWConnection(to: server, using: .tcp)
        let id = ObjectIdentifier(visitor)
        visitors[id] = (visitor, inside)
        let leave = { [weak self] in
            visitor.cancel()
            inside.cancel()
            self?.visitors[id] = nil
        }
        visitor.start(queue: queue)
        inside.start(queue: queue)
        Self.carry(from: visitor, to: inside, end: leave)
        Self.carry(from: inside, to: visitor, end: leave)
    }

    /// Reads on once the other side has taken what came before, so nothing piles up here.
    private static func carry(from: NWConnection, to: NWConnection, end: @escaping () -> Void) {
        from.receive(minimumIncompleteLength: 1, maximumLength: 256 << 10) { data, _, done, error in
            guard let data, !data.isEmpty, error == nil else { return end() }
            to.send(content: data, completion: .contentProcessed { failed in
                if done || failed != nil { end() } else { carry(from: from, to: to, end: end) }
            })
        }
    }

    /// This device's on Wi-Fi or a cable, or else on the network it makes itself for others.
    private static func address() -> String? {
        var first: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&first) == 0 else { return nil }
        defer { freeifaddrs(first) }
        var next = first
        var own: String?
        while let one = next?.pointee {
            next = one.ifa_next
            guard let address = one.ifa_addr, address.pointee.sa_family == sa_family_t(AF_INET),
                  one.ifa_flags & UInt32(IFF_UP) != 0 else { continue }
            let name = String(cString: one.ifa_name)
            guard name.hasPrefix("en") || name.hasPrefix("bridge") && own == nil else { continue }
            var text = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            guard getnameinfo(address, socklen_t(address.pointee.sa_len), &text, socklen_t(text.count), nil, 0, NI_NUMERICHOST) == 0 else { continue }
            if name.hasPrefix("en") { return String(cString: text) }
            own = String(cString: text)
        }
        return own
    }
}
