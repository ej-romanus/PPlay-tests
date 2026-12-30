import CryptoKit
import Foundation

/// Seals what PPlay itself keeps on the device and what can have the viewer's own keys in it, such as the links that add-ons give. The
/// core seals its files by itself, and both keys come from the one in the Keychain.
struct Seal: Sendable {
    /// How something sealed begins. What is open is JSON or a property list, and neither starts like this.
    private static let mark = Data("PPlayS1".utf8)

    /// `nil` where there is no Keychain to keep one in, as on a Mac. Everything stays open then.
    private let key: SymmetricKey?

    /// - Parameter secret: what the Keychain has.
    init(_ secret: Data?) {
        key = secret.map { HKDF<SHA256>.deriveKey(inputKeyMaterial: SymmetricKey(data: $0), info: Data("PPlay app".utf8), outputByteCount: 32) }
    }

    /// Fails while the Keychain can't be read, such as before the first unlock. Nothing may be written then, or what is there would be lost.
    @Sendable static func current() throws -> Seal { Seal(try CoreKey.current()) }

    var isOpen: Bool { key == nil }

    static func isSealed(_ data: Data) -> Bool { data.starts(with: mark) }

    /// - Parameter name: what it is. It only opens under the same one, so nothing can stand in for something else.
    func close(_ data: Data, as name: String) throws -> Data {
        guard let key else { return data }
        return try Self.mark + ChaChaPoly.seal(data, using: key, authenticating: Data(name.utf8)).combined
    }

    /// What was never sealed comes back as it is. `nil` for what was sealed with another key, or changed since.
    func open(_ data: Data, as name: String) -> Data? {
        guard Self.isSealed(data) else { return data }
        guard let key, let box = try? ChaChaPoly.SealedBox(combined: data.dropFirst(Self.mark.count)) else { return nil }
        return try? ChaChaPoly.open(box, using: key, authenticating: Data(name.utf8))
    }
}
