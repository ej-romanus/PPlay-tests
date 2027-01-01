import Foundation

/// What the viewer likes, as far as they have shown it: by thumbs, by stars on Letterboxd, and by what they watched to its end.
struct Taste: Equatable, Sendable {
    struct Sign: Equatable, Sendable {
        var title: AlikeTitle
        /// How much it says. 1 is for what they said they love.
        var weight: Double
    }

    /// More say hardly more, and each one is compared with every title.
    static let most = 80
    /// One title that they love is enough to go by, and one film that they watched isn't.
    static let enough = 1.0

    var liked: [Sign] = []
    var unwanted: [Sign] = []

    var isKnown: Bool { liked.reduce(0) { $0 + $1.weight } >= Self.enough }

    /// - Parameters:
    ///   - signs: a title can come more than once. Then the strongest counts.
    init(liked: [Sign] = [], unwanted: [Sign] = []) {
        func best(_ signs: [Sign]) -> [Sign] {
            let strongest = Dictionary(signs.filter { $0.weight > 0 }.map { ($0.title.id, $0) }, uniquingKeysWith: { $0.weight >= $1.weight ? $0 : $1 })
            return Array(strongest.values.sorted { ($1.weight, $0.title.id) < ($0.weight, $1.title.id) }.prefix(Self.most))
        }
        let no = Set(unwanted.map(\.title.id))
        (self.liked, self.unwanted) = (best(liked.filter { !no.contains($0.title.id) }), best(unwanted))
    }
}

/// Puts titles in the order in which the viewer will probably like them.
///
/// Each number in here was measured on people of whom the ratings are public: from ten films that someone likes, it had to find others
/// they like, and none that they dislike. `scripts/taste` does that again.
struct TasteOrder: Sendable {
    struct Scored: Sendable {
        var title: AlikeTitle
        var entry: TasteTable.Entry
        var score: Double
    }

    /// So many of what they don't want say if a title is like those.
    private static let closest = 3
    private static let againstUnwanted = 0.2, forQuality = 0.08 / 15, forFame = 0.03

    let table: TasteTable
    let isKnown: Bool
    /// How much of what they like are series, from 0.3 to 0.7, so that both always have a place.
    let seriesShare: Double
    private let middle: TastePlace
    private let unwanted: [TastePlace]

    init(_ taste: Taste = Taste(), table: TasteTable = .shared) {
        self.table = table
        isKnown = taste.isKnown
        // Without genres a title that the table doesn't have says nothing.
        func place(_ title: AlikeTitle) -> TastePlace? { table.entry(title.id)?.place ?? (title.genres.isEmpty ? nil : table.entry(title).place) }
        let liked = taste.liked.compactMap { sign in place(sign.title).map { ($0, Float(sign.weight)) } }
        let sum = taste.liked.reduce(0) { $0 + $1.weight }, series = taste.liked.filter { $0.title.type == "series" }.reduce(0) { $0 + $1.weight }
        seriesShare = sum > 0 ? min(0.7, max(0.3, series / sum)) : 0.5
        let all = max(liked.reduce(0) { $0 + $1.1 }, 0.001)
        middle = liked.reduce(TastePlace()) { $0 + $1.0 * ($1.1 / all) }
        unwanted = taste.unwanted.compactMap { place($0.title) }
    }

    /// What is like one title.
    init(like place: TastePlace, table: TasteTable) {
        (self.table, isKnown, seriesShare, middle, unwanted) = (table, true, 0.5, place, [])
    }

    /// How well it goes with what the viewer likes, whatever it is worth. About 0 when nothing is known of them.
    func fit(_ place: TastePlace) -> Double {
        var fit = middle.likeness(place)
        if !unwanted.isEmpty { fit -= Self.againstUnwanted * max(0, unwanted.map { $0.likeness(place) }.max(Self.closest)) }
        return fit
    }

    func scored(_ title: AlikeTitle) -> Scored {
        let entry = table.entry(title)
        return Scored(title: title, entry: entry, score: fit(entry.place) + Self.forQuality * (entry.quality - 61) + Self.forFame * entry.fame)
    }

    /// Those worth watching, the best for the viewer first. Those that come out even stay in their order.
    /// - Parameter extra: what else counts for a title at its place in the list.
    func sorted(_ titles: [AlikeTitle], extra: (Int, AlikeTitle) -> Double = { _, _ in 0 }) -> [Scored] {
        titles.enumerated().compactMap { place, title in
            var scored = scored(title)
            guard scored.entry.quality >= TasteTable.worthIt else { return nil }
            scored.score += extra(place, title)
            return scored
        }.enumerated().sorted { ($1.element.score, $0.offset) < ($0.element.score, $1.offset) }.map(\.element)
    }

    /// The first ones of these, but not five of the same: what is much like one that is already there waits, and so do more than two
    /// parts of one story.
    static func varied(_ sorted: [Scored], _ count: Int, storiesApart: Bool = true) -> [Scored] {
        var left = Array(sorted.prefix(count * 5)), taken: [Scored] = [], stories: [Substring: Int] = [:], names: Set<String> = [], closeness = left.map { _ in 0.0 }
        while taken.count < count, !left.isEmpty {
            var best = 0, bestScore = -Double.infinity
            for at in left.indices {
                let score = left[at].score - 0.2 * max(0, closeness[at] - 0.55) - (storiesApart ? 0.15 * Double(max(0, stories[story(left[at].title.name), default: 0] - 1)) : 0)
                if score > bestScore { (best, bestScore) = (at, score) }
            }
            let next = left.remove(at: best)
            closeness.remove(at: best)
            for at in left.indices { closeness[at] = max(closeness[at], left[at].entry.place.likeness(next.entry.place)) }
            stories[story(next.title.name), default: 0] += 1
            // The new "Shogun" beside the old one looks like a mistake.
            if names.insert(next.title.name).inserted { taken.append(next) }
        }
        return taken
    }

    /// "The Dark Knight" for that and for "The Dark Knight Rises", more or less: the first two words that say something.
    static func story(_ name: String) -> Substring {
        let start = name.prefix { $0 != ":" }, words = start.split(separator: " ")
        let first = words.first.map { ["the", "a", "an"].contains($0.lowercased()) } == true ? 3 : 2
        return words.count > first ? start[..<words[first - 1].endIndex] : start
    }
}

extension TasteOrder {
    /// The same for all parts of a story, however they are numbered: "john wick" for "John Wick: Chapter 4", "godfather" for "The Godfather
    /// Part II". It takes two words that say something, or "How to Train Your Dragon" would go on with "How to Lose a Guy in 10 Days".
    static func saga(_ name: String) -> String {
        var words = name.prefix { $0 != ":" }.lowercased().split(separator: " ")
        if words.count > 1, let first = words.first, ["the", "a", "an"].contains(first) { words.removeFirst() }
        if words.count > 1, let last = words.last {
            let isPart = words.count > 2 && parts.contains(words[words.count - 2])
            if last.allSatisfy(\.isNumber) || numerals.contains(last) || isPart && counted.contains(last) { words.removeLast(isPart ? 2 : 1) }
        }
        let strong = words.indices.filter { !weak.contains(words[$0]) }
        return words.prefix(strong.count > 1 ? strong[1] + 1 : words.count).joined(separator: " ")
    }

    private static let parts: Set<Substring> = ["part", "chapter", "vol.", "vol", "volume", "episode"]
    private static let numerals: Set<Substring> = ["ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"], counted: Set<Substring> = ["one", "two", "three", "four", "five"]
    private static let weak: Set<Substring> = [
        "the", "a", "an", "of", "to", "in", "on", "at", "for", "from", "with", "and", "is", "it", "no", "my", "i", "you", "your", "we", "me", "how", "what", "who", "all", "one",
    ]
}

private extension [Double] {
    /// The mean of the highest few.
    func max(_ count: Int) -> Double {
        var highest = [Double](repeating: -.infinity, count: Swift.min(count, self.count))
        guard !highest.isEmpty else { return 0 }
        for number in self where number > highest[highest.count - 1] {
            var at = highest.count - 1
            while at > 0, highest[at - 1] < number { highest[at] = highest[at - 1]; at -= 1 }
            highest[at] = number
        }
        return highest.reduce(0, +) / Double(highest.count)
    }
}
