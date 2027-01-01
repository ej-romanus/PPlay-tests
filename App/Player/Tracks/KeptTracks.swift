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
    /// Subtitles from the same place are mostly as much too soon or too late in every episode.
    var delay: Delay?

    struct Delay: Codable, Equatable {
        /// How much later they are shown.
        var seconds: Double
        /// The subtitles that it was set for.
        var subtitles: TrackLabel

        func fits(_ other: TrackLabel) -> Bool {
            subtitles.isAdded == other.isAdded && subtitles.addon == other.addon && subtitles.fit(other) > 0
        }
    }

    private struct Entry: Codable {
        var title: String
        var tracks: KeptTracks
    }

    private static let key = "KeptTracks"
    private static let most = 300
    private static let example = KeptTracks(sound: TrackLabel(), subtitles: TrackLabel(), second: TrackLabel(), picture: PictureLook())

    static func of(_ title: String, in store: UserDefaults = .standard) -> KeptTracks { of([title], in: store) ?? KeptTracks() }

    /// - Parameter titles: the numbers of one series at different sites. What was chosen last counts.
    static func of(_ titles: [String], in store: UserDefaults) -> KeptTracks? { entries(in: store).last { titles.contains($0.title) }?.tracks }

    /// The titles that were chosen in longest ago make room.
    static func keep(_ tracks: KeptTracks, for title: String, in store: UserDefaults = .standard) { keep(tracks, for: [title], in: store) }

    static func keep(_ tracks: KeptTracks, for titles: [String], in store: UserDefaults) {
        let others = entries(in: store).filter { !titles.contains($0.title) }
        store.set(try? JSONEncoder().encode(others.suffix(most - titles.count) + titles.map { Entry(title: $0, tracks: tracks) }), forKey: key)
    }

    /// The whole list as it is stored, to see whether it is still the same.
    static func data(in store: UserDefaults) -> Data? { store.data(forKey: key) }

    private static func entries(in store: UserDefaults) -> [Entry] {
        Saved.list(data(in: store), like: Entry(title: "", tracks: example), needed: ["title", "tracks"]).values
    }
}
