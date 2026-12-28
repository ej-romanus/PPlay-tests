import Foundation
import Network

/// Where a player gets its torrents.
protocol TorrentSource: Sendable {
    /// Finds the torrent's files, and keeps the engine running until this player closes.
    func open(_ magnet: Magnet, for player: UUID) async throws -> Torrent
    func close(_ player: UUID) async
    /// False if the engine isn't running, or iOS cut it off while the app slept.
    func answers() async -> Bool
    func activity(of magnet: Magnet) async -> TorrentStats?
}

/// Runs the torrent engine while a player needs it. Its server can only be reached from this device.
actor TorrentEngine: TorrentSource {
    static let shared = TorrentEngine()

    private(set) var server: TorrentServer?
    private var players: Set<UUID> = []
    /// Other apps on this device could reach the server too, but they can't guess this.
    private let token = UUID().uuidString
    /// Kept for the next start, so that the address stays the same.
    private var port: Int32 = 0
    /// Follows the network while the engine runs.
    private var watch: Task<Void, Never>?
    /// One start at a time: a second one would stop the engine that the first is starting.
    private var starting: Task<TorrentServer, Error>?
    private let session: URLSession = {
        let settings = URLSessionConfiguration.ephemeral
        settings.urlCache = nil
        settings.connectionProxyDictionary = [:]
        return URLSession(configuration: settings)
    }()

    func open(_ magnet: Magnet, for player: UUID) async throws -> Torrent {
        try Task.checkCancellation()
        players.insert(player)
        let server = try await running()
        let (data, response) = try await session.data(for: server.create(magnet))
        return try server.torrent(magnet, from: data, status: (response as? HTTPURLResponse)?.statusCode ?? 0)
    }

    func close(_ player: UUID) {
        players.remove(player)
        if players.isEmpty { stop() }
    }

    func answers() async -> Bool {
        guard let server else { return false }
        return (try? await session.data(for: server.heartbeat)) != nil
    }

    func activity(of magnet: Magnet) async -> TorrentStats? {
        guard let server, let (data, _) = try? await session.data(for: server.stats(magnet)) else { return nil }
        return try? JSONDecoder().decode(TorrentStats.self, from: data)
    }

    func running() async throws -> TorrentServer {
        while let starting { _ = await starting.result }
        try Task.checkCancellation()
        // It forgets itself before it is done, so whoever waited above doesn't find it again.
        let start = Task {
            defer { starting = nil }
            return try await begin()
        }
        starting = start
        return try await withTaskCancellationHandler { try await start.value } onCancel: { start.cancel() }
    }

    private func begin() async throws -> TorrentServer {
        let alive = await answers()
        try Task.checkCancellation()
        if alive, let server { return server }
        stop()
        let config = try await TorrentConfig(token: token, port: port, savesData: Self.savesData())
        // A player that closed in the meantime cancelled this before it asked to stop.
        try Task.checkCancellation()
        var error: UnsafeMutablePointer<CChar>?
        port = PPTorrentStart(try config.text, &error)
        guard port > 0 else {
            defer { PPTorrentFree(error) }
            throw TorrentProblem.failed(error.map { String(cString: $0) } ?? tr("the engine didn’t start"))
        }
        let started = TorrentServer(port: port, token: token)
        server = started
        watch = Task {
            for await path in NWPathMonitor() where !Task.isCancelled {
                PPTorrentSetUpload(Int64(TorrentConfig.upload(savesData: Self.savesData(path))))
            }
        }
        return started
    }

    private func stop() {
        watch?.cancel()
        watch = nil
        PPTorrentStop()
        server = nil
    }

    private static func savesData() async -> Bool {
        for await path in NWPathMonitor() { return savesData(path) }
        return false
    }

    /// On mobile data, on someone's hotspot, and in Low Data Mode.
    private static func savesData(_ path: NWPath) -> Bool { path.isExpensive || path.isConstrained }
}

/// What the engine is started with.
struct TorrentConfig: Encodable {
    let cacheDir: String
    let token: String
    let port: Int32
    let cacheBytes: Int64
    let readaheadBytes: Int64
    let uploadBytesPerS: Int
    let metadataSeconds = Int(TorrentServer.patience)

    init(token: String, port: Int32, savesData: Bool) throws {
        let caches = URL.appCaches
        try FileManager.default.createDirectory(at: caches, withIntermediateDirectories: true)
        let space = try caches.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        cacheDir = caches.appending(path: "Torrents").path(percentEncoded: false)
        self.token = token
        self.port = port
        cacheBytes = Self.cacheBytes(free: space.volumeAvailableCapacityForImportantUsage ?? 0)
        readaheadBytes = Self.readahead(savesData: savesData)
        uploadBytesPerS = Self.upload(savesData: savesData)
    }

    /// Below 0 nobody gets anything from this device.
    static func upload(savesData: Bool) -> Int { savesData ? -1 : 256 << 10 }

    /// How much is fetched ahead, to the disk: enough for people who come and go, and for a pause to help on a slow line.
    static func readahead(savesData: Bool) -> Int64 { savesData ? 64 << 20 : 256 << 20 }

    var text: String {
        get throws { String(decoding: try JSONEncoder().encode(self), as: UTF8.self) }
    }

    /// Up to 2 GB, and never more than a quarter of what is free. To the engine 0 would mean its own choice.
    static func cacheBytes(free: Int64) -> Int64 { max(64 << 20, min(2 << 30, free / 4)) }
}
