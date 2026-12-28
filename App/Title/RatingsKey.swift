import Foundation
import Security

/// The viewer's own key for MDBList. It stays on this device, and is never logged: in the Keychain, and on a Mac in a file that
/// only its owner can read. The Mac's Keychain takes every new version of PPlay for another app, as Apple didn't sign it, and
/// would ask for the Mac's password after each update.
enum RatingsKey {
    private static let place: [CFString: Any] = [
        kSecClass: kSecClassGenericPassword,
        kSecAttrService: "\(Bundle.main.bundleIdentifier ?? "PPlay").ratings",
        kSecAttrAccount: "mdblist",
    ]

    static var saved: String? {
        #if os(macOS)
        if let kept = try? String(contentsOf: file, encoding: .utf8), !kept.isEmpty { return kept }
        // Versions before the updates had it in the Keychain. It is asked once.
        guard !UserDefaults.standard.bool(forKey: "RatingsKeyMoved") else { return nil }
        UserDefaults.standard.set(true, forKey: "RatingsKeyMoved")
        guard let old = inKeychain else { return nil }
        if write(old) { SecItemDelete(place as CFDictionary) }
        return old
        #else
        inKeychain
        #endif
    }

    #if os(macOS)
    private static let file = URL.appSupport.appending(path: "ratings-key")

    private static func write(_ key: String) -> Bool {
        let files = FileManager.default
        try? files.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? files.removeItem(at: file)
        return files.createFile(atPath: file.path, contents: Data(key.utf8), attributes: [.posixPermissions: 0o600])
    }
    #endif

    private static var inKeychain: String? {
        var found: CFTypeRef?
        let wanted = place.merging([kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]) { $1 }
        guard SecItemCopyMatching(wanted as CFDictionary, &found) == errSecSuccess, let data = found as? Data else { return nil }
        return String(data: data, encoding: .utf8).flatMap { $0.isEmpty ? nil : $0 }
    }

    /// False if it couldn't be kept.
    static func save(_ key: String) -> Bool {
        #if os(macOS)
        return write(key)
        #else
        remove()
        let item = place.merging([kSecValueData: Data(key.utf8), kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]) { $1 }
        return SecItemAdd(item as CFDictionary, nil) == errSecSuccess
        #endif
    }

    @discardableResult static func remove() -> Bool {
        #if os(macOS)
        try? FileManager.default.removeItem(at: file)
        return !FileManager.default.fileExists(atPath: file.path)
        #else
        let result = SecItemDelete(place as CFDictionary)
        return result == errSecSuccess || result == errSecItemNotFound
        #endif
    }
}

extension RatingsLibrary {
    static let shared = RatingsLibrary(file: .appCaches.appending(path: "Ratings.json"), key: { key }, fetch: live,
                                         openScore: { await OpenScores.shared.metacritic($0) })

    private static var key: String? {
        #if DEBUG
        if CoreNetwork.isDemo { return "demo" }
        #endif
        return RatingsKey.saved
    }

    /// Keeps nothing on disk, because the address holds the key.
    private static let session: URLSession = {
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
