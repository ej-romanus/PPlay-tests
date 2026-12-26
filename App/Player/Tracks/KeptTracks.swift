import Foundation

/// What the viewer chose by hand in one film or series, and how they want to see it. It stays with that title, whatever the settings say.
struct KeptTracks: Codable, Equatable {
    var sound: TrackLabel?
    var subtitles: TrackLabel?
    /// They turned the subtitles off.
    var hidesSubtitles = false
    /// A second language below the first.
    var second: TrackLabel?
    var picture: PictureLook?

    private struct Entry: Codable {
        var title: String
        var tracks: KeptTracks
    }

    private static let key = "KeptTracks"
    private static let most = 300
    private static let example = KeptTracks(sound: TrackLabel(), subtitles: TrackLabel(), second: TrackLabel(), picture: PictureLook())

    static func of(_ title: String, in store: UserDefaults = .standard) -> KeptTracks {
        entries(in: store).first { $0.title == title }?.tracks ?? KeptTracks()
    }

    /// The titles that were chosen in longest ago make room.
    static func keep(_ tracks: KeptTracks, for title: String, in store: UserDefaults = .standard) {
        let others = entries(in: store).filter { $0.title != title }
        store.set(try? JSONEncoder().encode(others.suffix(most - 1) + [Entry(title: title, tracks: tracks)]), forKey: key)
    }

    private static func entries(in store: UserDefaults) -> [Entry] {
        Saved.list(store.data(forKey: key), like: Entry(title: "", tracks: example), needed: ["title", "tracks"]).values
    }
}
