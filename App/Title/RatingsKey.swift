import Foundation
import Security

/// The viewer's own key for MDBList. It stays in this device's Keychain, and is never logged.
enum RatingsKey {
    private static let place: [CFString: Any] = [
        kSecClass: kSecClassGenericPassword,
        kSecAttrService: "\(Bundle.main.bundleIdentifier ?? "PPlay").ratings",
        kSecAttrAccount: "mdblist",
    ]

    static var saved: String? {
        var found: CFTypeRef?
        let wanted = place.merging([kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]) { $1 }
        guard SecItemCopyMatching(wanted as CFDictionary, &found) == errSecSuccess, let data = found as? Data else { return nil }
        return String(data: data, encoding: .utf8).flatMap { $0.isEmpty ? nil : $0 }
    }

    /// False if the Keychain didn't take it.
    static func save(_ key: String) -> Bool {
        remove()
        let item = place.merging([kSecValueData: Data(key.utf8), kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]) { $1 }
        return SecItemAdd(item as CFDictionary, nil) == errSecSuccess
    }

    @discardableResult static func remove() -> Bool {
        let result = SecItemDelete(place as CFDictionary)
        return result == errSecSuccess || result == errSecItemNotFound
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
