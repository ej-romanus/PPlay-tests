import CryptoKit
import Foundation
import os

/// The key that seals what the core keeps: the account's login, the add-ons with the viewer's keys in their links, the library and
/// what was watched. It is in the Keychain, so a copy of the files says nothing.
///
/// On a Mac there is none, and only their owner can read the files. The Mac's Keychain takes every new version of PPlay for another
/// app, as Apple didn't sign it, and would ask for the Mac's password after each update.
enum CoreKey {
    #if os(macOS)
    @Sendable static func current() throws -> Data? { nil }
    #else
    /// The core and the app ask for it at the same time, on threads of their own. Two that both found none would each make one, and what
    /// was sealed with the first could never be read again.
    private static let known = OSAllocatedUnfairLock<Data?>(initialState: nil)

    @Sendable static func current() throws -> Data? {
        try known.withLock { known in
            if known == nil { known = try current(in: Keychain(service: "core", account: "key")) }
            return known
        }
    }
    #endif

    /// Makes one if there is none yet. `nil` where the Keychain is closed to PPlay for good, and the files stay open then. Whatever
    /// may be over in a moment is an error: with another key or none, what is sealed would be taken for damaged.
    static func current(in keychain: Keychain) throws -> Data? {
        do {
            if let kept = try keychain.read(), kept.count == 32 { return kept }
            let new = SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) }
            try keychain.keep(new)
            return new
        } catch let problem as Keychain.Problem where problem.isForGood { return nil }
    }
}
