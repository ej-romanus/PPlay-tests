import Foundation

/// The engine's server on this device, and what can be asked of it.
struct TorrentServer: Equatable {
    /// How long the engine looks for someone who has the film.
    static let patience: TimeInterval = 90
    /// For links that don't say where to look.
    static let trackers = [
        "udp://tracker.opentrackr.org:1337/announce",
        "udp://open.stealth.si:80/announce",
        "udp://tracker.torrent.eu.org:451/announce",
        "udp://exodus.desync.com:6969/announce",
        "udp://open.demonii.com:1337/announce",
    ]

    let root: URL

    init(port: Int32, token: String) { root = URL(string: "http://127.0.0.1:\(port)/\(token)")! }

    func folder(_ magnet: Magnet) -> URL { root.appending(path: magnet.hash) }

    /// Answers once the torrent's files are known.
    func create(_ magnet: Magnet) -> URLRequest {
        var request = URLRequest(url: folder(magnet).appending(path: "create"), timeoutInterval: Self.patience + 10)
        let sources = (magnet.trackers.isEmpty ? Self.trackers : magnet.trackers).map { "tracker:" + $0 }
        let body: [String: Any] = ["peerSearch": ["sources": sources], "guessFileIdx": [String: Any]()]
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try? JSONSerialization.data(withJSONObject: body)
        return request
    }

    func stats(_ magnet: Magnet) -> URLRequest {
        URLRequest(url: folder(magnet).appending(path: "\(magnet.file ?? 0)/stats.json"), timeoutInterval: 5)
    }

    var heartbeat: URLRequest { URLRequest(url: root.appending(path: "heartbeat"), timeoutInterval: 1) }

    /// Reads the answer to `create`.
    func torrent(_ magnet: Magnet, from data: Data, status: Int) throws -> Torrent {
        struct Refusal: Decodable { let error: String }
        switch status {
        case 200: return try Torrent(JSONDecoder().decode(TorrentStats.self, from: data), wanted: magnet.file, folder: folder(magnet))
        default:
            let reason = (try? JSONDecoder().decode(Refusal.self, from: data).error) ?? ""
            // It also says so of one that nobody can send any more, and there it doesn't help to wait.
            if status == 504, reason != "This torrent is damaged." { throw TorrentProblem.nobody }
            PlayerLog.note("The torrent engine refused with \(status): \(reason)")
            throw TorrentProblem.failed(reason)
        }
    }
}
