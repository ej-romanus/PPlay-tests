import Foundation

/// Finds the name that someone meant when they mistyped it.
enum Spelling {
    static let most = 3

    /// The names closest to what was typed, the closest first. Among those that are as close, the earlier one is better known.
    /// - Returns: nothing when a name has these words already.
    static func meant(_ typed: String, among names: [String]) -> [String] {
        let typed = SearchName(typed), limit = limit(typed.plain.count)
        guard limit > 0 else { return [] }
        let letters = Array(typed.plain.utf8)
        var seen: Set<String> = [], found: [(name: String, distance: Int, place: Int)] = []
        for (place, name) in names.enumerated() {
            let known = SearchName(name)
            guard seen.insert(known.plain).inserted else { continue }
            if known.fit(typed) != nil { return [] }
            guard let distance = distance(letters, Array(known.plain.utf8), limit: limit) else { continue }
            found.append((name, distance, place))
        }
        return found.sorted { ($0.distance, $0.place) < ($1.distance, $1.place) }.prefix(most).map(\.name)
    }

    /// So many letters may be wrong. Short names are all like each other.
    private static func limit(_ count: Int) -> Int { count < 4 ? 0 : count < 7 ? 1 : count < 12 ? 2 : 3 }

    /// How many letters are missing, too many, wrong or in each other's place. `nil` for more than the limit.
    static func distance(_ one: [UInt8], _ other: [UInt8], limit: Int) -> Int? {
        guard abs(one.count - other.count) <= limit else { return nil }
        guard !one.isEmpty, !other.isEmpty else { return max(one.count, other.count) }
        var before = [Int](), last = Array(0...other.count)
        for row in 1...one.count {
            var line = [row]
            line.reserveCapacity(other.count + 1)
            for column in 1...other.count {
                var least = min(last[column] + 1, line[column - 1] + 1, last[column - 1] + (one[row - 1] == other[column - 1] ? 0 : 1))
                if row > 1, column > 1, one[row - 1] == other[column - 2], one[row - 2] == other[column - 1] { least = min(least, before[column - 2] + 1) }
                line.append(least)
            }
            if line.min()! > limit { return nil }
            (before, last) = (last, line)
        }
        return last[other.count] <= limit ? last[other.count] : nil
    }
}

/// Picks one title for someone who can't decide.
enum Surprise {
    /// Good ones that most people liked. Every second one has a genre the viewer likes, as long as there are any.
    /// - Parameter taste: genres, the most frequent first.
    static func pick(_ titles: [AlikeTitle], taste: [String], seen: SeenTitles, day: String, using dice: inout some RandomNumberGenerator) -> AlikeTitle? {
        let good = titles.filter { ($0.rating ?? 0) >= 7.2 && $0.poster != nil && AlikeOrder.isOut($0, day) && !seen.contains($0) }
        let liked = Set(taste.prefix(3)), own = good.filter { !liked.isDisjoint(with: $0.genres) }
        return (own.count >= 5 && Bool.random(using: &dice) ? own : good).randomElement(using: &dice)
    }
}
