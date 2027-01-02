import Foundation

/// In which order a long list of tracks is shown. A file from a streaming service has thirty subtitles from Arabic to Vietnamese, and
/// the viewer's shouldn't have to be looked for.
enum TrackOrder {
    /// So many are seen at once.
    static let few = 6

    /// The numbers of the tracks: the languages that `wanted` names first, then the rest by name. Tracks of one language stay as the file has them.
    /// - Parameter most: up to so many stay as they are.
    static func shown(_ tracks: [PlayerTrack], wanted: [String], most: Int = few) -> [Int] {
        guard tracks.count > most else { return tracks.map(\.id) }
        var ranks: [String: Int] = [:]
        for language in wanted where !language.isEmpty && ranks[language] == nil { ranks[language] = ranks.count }
        let others = Set(tracks.map(\.label.language)).filter { ranks[$0] == nil }.sorted { one, other in
            if one.isEmpty != other.isEmpty { return other.isEmpty }
            return (Spoken.name(one) ?? one).localizedStandardCompare(Spoken.name(other) ?? other) == .orderedAscending
        }
        for language in others { ranks[language] = ranks.count }
        return tracks.enumerated().sorted { (ranks[$0.element.label.language] ?? 0, $0.offset) < (ranks[$1.element.label.language] ?? 0, $1.offset) }.map(\.element.id)
    }

    /// The tracks in that order. Those that came later stand at the end.
    static func sorted(_ tracks: [PlayerTrack], by order: [Int]) -> [PlayerTrack] {
        let places = Dictionary(order.enumerated().map { ($1, $0) }) { first, _ in first }
        return tracks.enumerated().sorted { (places[$0.element.id] ?? .max, $0.offset) < (places[$1.element.id] ?? .max, $1.offset) }.map(\.element)
    }
}

extension PlayerModel {
    /// The film's own subtitles and the viewer's files, with the one that is shown. Add-ons can find hundreds, so theirs have a panel of their own.
    var listedSubtitles: [PlayerTrack] { subtitles.filter { $0.label.addon == nil || $0.selected } }

    /// - Parameter startsAtChosen: the language that is shown goes before all others. Whoever goes from one to the next needs them to stay.
    func orderOfSubtitles(startsAtChosen: Bool = true) -> [Int] {
        TrackOrder.shown(listedSubtitles, wanted: (startsAtChosen ? [subtitles.first(where: \.selected)?.label.language ?? ""] : [])
            + [wishes.now.subtitles] + Self.mine + [heard])
    }

    /// For a second language, which is another one than those that are read and heard.
    func forSecond(_ tracks: [PlayerTrack], most: Int = TrackOrder.few) -> [PlayerTrack] {
        TrackOrder.sorted(tracks, by: TrackOrder.shown(tracks, wanted: [tracks.first(where: \.isSecond)?.label.language ?? "", wishes.now.subtitles] + Self.mine, most: most))
    }

    var orderOfSounds: [Int] {
        TrackOrder.shown(audio, wanted: [heard, wishes.now.sound ?? ""] + Self.mine)
    }

    /// What this device is set to.
    private static var mine: [String] { Locale.preferredLanguages.map { Spoken.code($0) } }
}
