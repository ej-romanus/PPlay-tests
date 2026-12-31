import Foundation

/// The viewer's own key for MDBList. It stays on this device, and is never logged: in the Keychain, and on a Mac in a file that
/// only its owner can read. The Mac's Keychain takes every new version of PPlay for another app, as Apple didn't sign it, and
/// would ask for the Mac's password after each update.
enum RatingsKey {
    private static let keychain = Keychain(service: "ratings", account: "mdblist")
    private static var inKeychain: String? {
        (try? keychain.read()).flatMap { String(data: $0, encoding: .utf8) }.flatMap { $0.isEmpty ? nil : $0 }
    }

    #if os(macOS)
    private static let file = URL.appSupport.appending(path: "ratings-key")

    static var saved: String? {
        if let kept = try? String(contentsOf: file, encoding: .utf8), !kept.isEmpty { return kept }
        // Versions before the updates had it in the Keychain. It is asked once.
        guard !UserDefaults.standard.bool(forKey: "RatingsKeyMoved") else { return nil }
        UserDefaults.standard.set(true, forKey: "RatingsKeyMoved")
        guard let old = inKeychain else { return nil }
        if save(old) { try? keychain.remove() }
        return old
    }

    /// False if it couldn't be kept.
    static func save(_ key: String) -> Bool {
        let files = FileManager.default
        try? files.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? files.removeItem(at: file)
        return files.createFile(atPath: file.path, contents: Data(key.utf8), attributes: [.posixPermissions: 0o600])
    }

    @discardableResult static func remove() -> Bool {
        try? FileManager.default.removeItem(at: file)
        return !FileManager.default.fileExists(atPath: file.path)
    }
    #else
    static var saved: String? { inKeychain }

    /// False if it couldn't be kept.
    static func save(_ key: String) -> Bool { (try? keychain.keep(Data(key.utf8))) != nil }

    @discardableResult static func remove() -> Bool { (try? keychain.remove()) != nil }
    #endif
}

extension RatingsLibrary {
    static let shared = RatingsLibrary(file: .appCaches.appending(path: "Ratings.json"), key: { key }, fetch: live,
                                         openScore: { await OpenScores.shared.metacritic($0) })

    /// Whether scores can come for a title. It may read the keychain.
    static var hasKey: Bool { key != nil }

    fileprivate static var key: String? {
        #if DEBUG
        if CoreNetwork.isDemo { return "demo" }
        #endif
        return RatingsKey.saved
    }

    /// Keeps nothing on disk, because the address holds the key.
    fileprivate static let session: URLSession = {
        let settings = URLSessionConfiguration.ephemeral
        settings.urlCache = nil
        settings.httpCookieStorage = nil
        settings.timeoutIntervalForRequest = 15
        return URLSession(configuration: settings)
    }()

    private static let live: Fetch = { address in
        var address = address
        #if DEBUG
        if let base = CoreNetwork.demoServer, let moved = CoreNetwork.moved(address, to: base) { address = moved }
        #endif
        let (answer, response) = try await session.data(from: address)
        guard let response = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
        return (response.statusCode, answer)
    }
}

extension MDBList {
    static let shared = MDBList(folder: .appCaches.appending(path: "MDBList", directoryHint: .isDirectory), key: { RatingsLibrary.key }, fetch: live)

    private static let live: Fetch = { address in
        var address = address
        #if DEBUG
        if let base = CoreNetwork.demoServer, let moved = CoreNetwork.moved(address, to: base) { address = moved }
        #endif
        let (answer, response) = try await RatingsLibrary.session.data(from: address)
        guard let response = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
        return (response.statusCode, answer, { response.value(forHTTPHeaderField: $0) })
    }
}
