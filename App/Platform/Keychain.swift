import Foundation
import Security

/// One secret of PPlay in the device's Keychain. It is there from the first unlock on, and never leaves the device, not in a backup
/// either.
struct Keychain {
    /// What the Keychain says for itself, such as that the device hasn't been unlocked since it started.
    struct Problem: LocalizedError {
        var status: OSStatus
        /// It won't have anything for PPlay later either: whoever signed PPlay left out the right to use it.
        var isForGood: Bool { [errSecMissingEntitlement, errSecNotAvailable, errSecUnimplemented].contains(status) }
        var errorDescription: String? { "The Keychain said: \(SecCopyErrorMessageString(status, nil) as String? ?? "error \(status)")" }
    }

    private let place: [CFString: Any]

    init(service: String, account: String) {
        place = [kSecClass: kSecClassGenericPassword, kSecAttrService: "\(Bundle.main.bundleIdentifier ?? "PPlay").\(service)", kSecAttrAccount: account]
    }

    /// `nil` if there is nothing.
    func read() throws -> Data? {
        var found: CFTypeRef?
        let status = SecItemCopyMatching(place.merging([kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]) { $1 } as CFDictionary, &found)
        switch status {
        case errSecSuccess: return found as? Data
        case errSecItemNotFound: return nil
        default: throw Problem(status: status)
        }
    }

    func keep(_ secret: Data) throws {
        try remove()
        let item = place.merging([kSecValueData: secret, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]) { $1 }
        let status = SecItemAdd(item as CFDictionary, nil)
        guard status == errSecSuccess else { throw Problem(status: status) }
    }

    func remove() throws {
        let status = SecItemDelete(place as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw Problem(status: status) }
    }
}
