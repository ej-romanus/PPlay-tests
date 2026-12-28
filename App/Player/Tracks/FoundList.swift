import Foundation

/// What add-ons found, to choose from: by language, and below that by add-on.
struct FoundList: Equatable {
    struct Language: Equatable, Identifiable {
        /// As in `Spoken`. Empty for those that nobody can place.
        var id: String
        var name: String
        var count: Int
    }

    struct Group: Equatable, Identifiable {
        var id: String { addon }
        var addon: String
        var tracks: [PlayerTrack]
    }

    private let tracks: [PlayerTrack]
    /// The viewer's own first, then by name.
    let languages: [Language]

    /// - Parameter mine: the language that subtitles are wanted in.
    init(_ all: [PlayerTrack], mine: String) {
        tracks = all.filter { $0.label.addon != nil }
        let counts = Dictionary(grouping: tracks, by: \.label.language).mapValues(\.count)
        languages = counts.map { Language(id: $0, name: Spoken.name($0) ?? tr("Other"), count: $1) }.sorted { one, other in
            if (one.id == mine) != (other.id == mine) { return one.id == mine }
            if one.id.isEmpty != other.id.isEmpty { return other.id.isEmpty }
            return one.name.localizedStandardCompare(other.name) == .orderedAscending
        }
    }

    var count: Int { tracks.count }

    /// - Parameter language: `nil` for every language.
    func groups(in language: String?) -> [Group] {
        var groups: [Group] = []
        for track in tracks where language == nil || track.label.language == language {
            let addon = track.label.addon ?? ""
            if let place = groups.firstIndex(where: { $0.addon == addon }) { groups[place].tracks.append(track) }
            else { groups.append(Group(addon: addon, tracks: [track])) }
        }
        return groups.map { Group(addon: $0.addon, tracks: Self.told(apart: $0.tracks)) }
    }

    /// Most of them only have a language, so they get a number.
    private static func told(apart tracks: [PlayerTrack]) -> [PlayerTrack] {
        let counts = Dictionary(grouping: tracks, by: \.name).mapValues(\.count)
        var seen: [String: Int] = [:]
        return tracks.map { track in
            guard counts[track.name] ?? 0 > 1 else { return track }
            let number = seen[track.name, default: 0] + 1
            seen[track.name] = number
            var track = track
            track.name += track.name.contains(", ") ? " \(number)" : ", \(number)"
            return track
        }
    }
}
