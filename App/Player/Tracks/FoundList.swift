import Foundation

/// What the internet and the add-ons have, to choose from: by language, and below that by where it is from.
struct FoundList: Equatable {
    struct Language: Equatable, Identifiable {
        /// As in `Spoken`. Empty for those that nobody can place.
        var id: String
        var name: String
        var count: Int
    }

    struct Line: Equatable, Identifiable {
        enum ID: Hashable { case track(Int), online(URL) }

        /// The player has it already, or still has to get it.
        var id: ID
        var language: String
        /// What its file is called, or else only its language.
        var name: String
        var hasFileName = false
        var isForDeaf = false
        var match = SubtitleMatch.unknown
        var isOn = false
        fileprivate var addon: String
    }

    struct Group: Equatable, Identifiable {
        var id: String { addon }
        var addon: String
        var lines: [Line]
    }

    private let lines: [Line]
    /// The viewer's own first, then by name.
    let languages: [Language]

    /// - Parameters:
    ///   - all: the player's tracks. Of these only what add-ons found counts.
    ///   - online: what OpenSubtitles has. An add-on often has the same files, but doesn't tell what they are called.
    ///   - place: where a track is from.
    ///   - isOther: `online` is of another title than what plays, so the player's tracks only count where they are from there.
    ///   - mine: the language that subtitles are wanted in.
    init(_ all: [PlayerTrack], online: [SubtitleSearch.Found] = [], at place: (PlayerTrack) -> URL? = { _ in nil }, isOther: Bool = false, mine: String) {
        var tracks: [URL: PlayerTrack] = [:], rest: [PlayerTrack] = []
        let wanted = Set(online.map(\.id))
        for track in all where track.label.addon != nil {
            if let url = place(track), wanted.contains(url), tracks[url] == nil { tracks[url] = track } else if !isOther { rest.append(track) }
        }
        lines = online.map { found in
            let track = tracks[found.id], one = found.subtitle
            let language = track?.label.language ?? Spoken.code(one.language)
            return Line(id: track.map { .track($0.id) } ?? .online(found.id), language: language,
                        name: one.name.isEmpty ? track?.name ?? Spoken.name(language) ?? tr("Other") : LinkParser.tidy(one.name), hasFileName: !one.name.isEmpty,
                        isForDeaf: one.isForDeaf, match: found.match, isOn: track?.selected ?? false, addon: track?.label.addon ?? OnlineSubtitle.site)
        } + rest.map { Line(id: .track($0.id), language: $0.label.language, name: $0.name, isOn: $0.selected, addon: $0.label.addon ?? "") }
        let counts = Dictionary(grouping: lines, by: \.language).mapValues(\.count)
        languages = counts.map { Language(id: $0, name: Spoken.name($0) ?? tr("Other"), count: $1) }.sorted { one, other in
            if (one.id == mine) != (other.id == mine) { return one.id == mine }
            if one.id.isEmpty != other.id.isEmpty { return other.id.isEmpty }
            return one.name.localizedStandardCompare(other.name) == .orderedAscending
        }
    }

    var count: Int { lines.count }

    /// - Parameter language: `nil` for every language.
    func groups(in language: String?) -> [Group] {
        var groups: [Group] = []
        for line in lines where language == nil || line.language == language {
            if let place = groups.firstIndex(where: { $0.addon == line.addon }) { groups[place].lines.append(line) }
            else { groups.append(Group(addon: line.addon, lines: [line])) }
        }
        return groups.map { Group(addon: $0.addon, lines: Self.told(apart: $0.lines)) }
    }

    /// Those of most add-ons only have a language, so they get a number.
    private static func told(apart lines: [Line]) -> [Line] {
        let counts = Dictionary(grouping: lines, by: \.name).mapValues(\.count)
        var seen: [String: Int] = [:]
        return lines.map { line in
            guard counts[line.name] ?? 0 > 1 else { return line }
            let number = seen[line.name, default: 0] + 1
            seen[line.name] = number
            var line = line
            line.name += line.name.contains(", ") ? " \(number)" : ", \(number)"
            return line
        }
    }
}
