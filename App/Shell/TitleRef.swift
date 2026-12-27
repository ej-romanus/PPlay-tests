import Foundation

/// A way to a film or series: enough to open its page, and to show something there before the rest has loaded.
struct TitleRef: Hashable, Codable {
    var type: String
    var id: String
    var name: String
    var poster: URL?
    var background: URL?
    /// The episode to show first, or the film's own id when it is known.
    var video: String?
}

extension TitleRef {
    init(_ poster: Poster) { self.init(type: poster.type, id: poster.id, name: poster.name, poster: poster.poster, background: poster.background) }
    init(_ kept: KeptTitle) { self.init(type: kept.type, id: kept.id, name: kept.name, poster: kept.poster, video: kept.video) }

    var isSeries: Bool { type == "series" }
}

/// What the player says about the film it shows.
struct FilmAbout: Codable, Hashable {
    var title: String
    /// Under the title, such as "S1 E2, Night Shift".
    var detail: String?
    /// Wide artwork, for while there is no picture yet.
    var art: URL?
    var poster: URL?
    /// The title's own lettering.
    var logo: URL?
    /// What plays and where from, such as "4K Dolby Vision from Home Cloud".
    var source: String?
}
