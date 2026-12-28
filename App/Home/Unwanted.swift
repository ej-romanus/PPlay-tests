import Foundation
import Observation

/// The titles that the viewer isn't interested in. Nothing suggests them any more: not Home, and not "More like this". Search still
/// finds them. Saved on this device.
@MainActor @Observable
final class Unwanted {
    static let shared = Unwanted()

    static let key = "Unwanted"
    /// A list for good would only grow, so the oldest go.
    static let most = 1000

    /// The newest first.
    private(set) var titles: [Poster]
    private(set) var ids: Set<String>
    @ObservationIgnored private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        let example = Poster(id: "", type: "movie", name: "", shape: .poster)
        titles = Saved.list(defaults.data(forKey: Self.key), like: example, needed: ["id"]).values
        ids = []
        ids = Set(titles.map(\.id))
    }

    func add(_ title: Poster) {
        guard !ids.contains(title.id) else { return }
        // Only what the list in the settings shows.
        let short = Poster(id: title.id, type: title.type, name: title.name, poster: title.poster, shape: title.shape, release: title.release)
        keep(Array(([short] + titles).prefix(Self.most)))
    }

    func remove(_ id: String) { keep(titles.filter { $0.id != id }) }

    private func keep(_ next: [Poster]) {
        titles = next
        ids = Set(next.map(\.id))
        if next.isEmpty { defaults.removeObject(forKey: Self.key) } else { defaults.set(try? JSONEncoder().encode(next), forKey: Self.key) }
    }
}
