import Foundation
import Observation

/// What was searched for lately, newest first. It stays on this device.
@Observable
final class RecentSearches {
    static let limit = 8
    private(set) var texts: [String]
    @ObservationIgnored private let defaults: UserDefaults
    private static let key = "RecentSearches"

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        texts = Array((defaults.stringArray(forKey: Self.key) ?? []).prefix(Self.limit))
    }

    func add(_ text: String) {
        guard !text.isEmpty else { return }
        store(Array(([text] + without(text)).prefix(Self.limit)))
    }

    func remove(_ text: String) { store(without(text)) }

    /// Capitals make no difference.
    private func without(_ text: String) -> [String] { texts.filter { $0.caseInsensitiveCompare(text) != .orderedSame } }

    private func store(_ next: [String]) {
        texts = next
        defaults.set(next, forKey: Self.key)
    }
}
