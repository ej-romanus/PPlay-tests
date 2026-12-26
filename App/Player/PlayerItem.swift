import Foundation

/// Everything the player needs to know. It knows nothing about where the link came from.
struct PlayerItem: Identifiable, Equatable {
    struct Subtitle: Equatable {
        var url: URL
        var title: String
        var language: String
        /// The add-on that found it. `nil` if it came with the source or is a file of the viewer's.
        var addon: String?

        var label: TrackLabel { TrackLabel(language: language, title: title, isAdded: true, addon: addon) }
    }

    var url: URL
    var title: String
    /// The title says more than the name of the torrent's file would.
    var keepsTitle = false
    var headers: [String: String] = [:]
    var subtitles: [Subtitle] = []
    var start: TimeInterval = 0
    /// For a film that comes from a torrent. `url` then only names it, and the player asks the engine for the real address.
    var magnet: Magnet?

    /// Another video of the same torrent is another film.
    var id: String { "\(url) \(magnet?.file ?? -1)" }
}
