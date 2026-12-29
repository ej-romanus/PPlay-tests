import Foundation
import Observation

/// What the viewer thought of titles. What they like brings similar ones to Home. Saved on this device.
///
/// "Not for me" is in `Unwanted`, which knows it from the menus too, so a title is only ever in one of the two.
@MainActor @Observable
final class Opinions {
    static let shared = Opinions(unwanted: .shared)

    enum Thumb: String, Codable, CaseIterable { case not, like, love }

    struct Liked: Codable, Equatable {
        var id: String
        var type: String
        var name: String
        var poster: URL?
        var genres: [String] = []
        var thumb = Thumb.like

        var alike: AlikeTitle { AlikeTitle(id: id, type: type, name: name, poster: poster, genres: AlikeGenres.usual(genres)) }
    }

    static let key = "Opinions"
    static let most = 500

    /// The newest first.
    private(set) var liked: [Liked]
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let unwanted: Unwanted

    init(defaults: UserDefaults = .standard, unwanted: Unwanted) {
        (self.defaults, self.unwanted) = (defaults, unwanted)
        let example = Liked(id: "", type: "movie", name: "", genres: [""])
        liked = Saved.list(defaults.data(forKey: Self.key), like: example, needed: ["id"]).values
    }

    func of(_ id: String) -> Thumb? { unwanted.ids.contains(id) ? .not : liked.first { $0.id == id }?.thumb }

    /// - Parameter thumb: `nil` takes back what was said.
    func say(_ thumb: Thumb?, of title: Poster) {
        if thumb == .not { unwanted.add(title) } else if unwanted.ids.contains(title.id) { unwanted.remove(title.id) }
        var next = liked.filter { $0.id != title.id }
        if let thumb, thumb != .not {
            next.insert(Liked(id: title.id, type: title.type, name: title.name, poster: title.poster, genres: title.genres, thumb: thumb), at: 0)
        }
        guard next != liked else { return }
        liked = Array(next.prefix(Self.most))
        if liked.isEmpty { defaults.removeObject(forKey: Self.key) } else { defaults.set(try? JSONEncoder().encode(liked), forKey: Self.key) }
    }

    /// The newest ones. Home asks each time it is drawn, and doesn't use more.
    func titles(_ thumb: Thumb) -> [AlikeTitle] { liked.lazy.filter { $0.thumb == thumb }.prefix(60).map(\.alike) }
}

extension Opinions {
    /// Says it, and has Home answer to a love at once, below what the viewer has seen of it.
    /// - Returns: once Home has such a row, or knows that it will have none.
    @discardableResult func answer(_ thumb: Thumb?, of title: Poster, with core: Core) async -> Bool {
        say(thumb, of: title)
        guard thumb == .love, let loved = liked.first(where: { $0.id == title.id }) else {
            EndlessRows.forget(title.id)
            return false
        }
        return await EndlessRows.love(loved.alike, seen: core.seenTitles) { self.of(title.id) == .love }
    }
}
