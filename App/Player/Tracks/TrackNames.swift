import Foundation

extension TrackName {
    /// Those with the same name get a number behind it.
    /// - Parameter keys: what else tells some of them apart, so that those stay as they are.
    static func numbered(_ names: [String], by keys: [String]? = nil) -> [String] {
        let keys = keys ?? names, counts = Dictionary(grouping: keys, by: { $0 }).mapValues(\.count)
        var seen: [String: Int] = [:]
        return zip(names, keys).map { name, key in
            guard counts[key] ?? 0 > 1 else { return name }
            let number = seen[key, default: 0] + 1
            seen[key] = number
            return name + (name.contains(", ") ? " \(number)" : ", \(number)")
        }
    }
}

/// A track as its lists show it.
struct ToldTrack: Equatable {
    var name: String
    /// Below the name, and mostly empty.
    var note = ""

    /// In one sentence, for someone who doesn't see the list.
    var words: String { note.isEmpty ? name : "\(name), \(note)" }

    /// Many files say nothing but the language, so that three of them have the same name. By their numbers.
    static func all(_ tracks: [PlayerTrack]) -> [Int: ToldTrack] {
        var told = tracks.map { ToldTrack(name: $0.name, note: $0.label.note) }
        // What they are made of stands beside those of the sound.
        func keys() -> [String] { zip(told, tracks).map { "\($0.name)\n\($0.note)\n\($1.sound.badge == nil ? "" : $1.sound.words)" } }
        let first = keys(), drawn = Set(zip(first, tracks).filter { $0.1.kind == .pictures }.map(\.0)), written = Set(zip(first, tracks).filter { $0.1.kind != .pictures }.map(\.0))
        for place in told.indices where tracks[place].kind == .pictures && drawn.contains(first[place]) && written.contains(first[place]) {
            told[place].note = [told[place].note, tr("As pictures")].filter { !$0.isEmpty }.joined(separator: " · ")
        }
        let names = TrackName.numbered(told.map(\.name), by: keys())
        for place in told.indices { told[place].name = names[place] }
        return Dictionary(zip(tracks.map(\.id), told)) { first, _ in first }
    }
}
