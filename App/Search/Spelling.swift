import Foundation

/// What people get wrong when they type.
enum Spelling {
    typealias Letters = ArraySlice<Unicode.Scalar>

    /// So many letters may be wrong in a word, or in a whole name. Short ones are all like each other.
    static func limit(_ count: Int, isName: Bool = false) -> Int {
        if isName { return count < 5 ? 0 : count < 8 ? 1 : count < 13 ? 2 : 3 }
        return count < 4 ? 0 : count < 7 ? 1 : count < 11 ? 2 : 3
    }

    /// How well a mistyped word stands for another, up to 0.7. 0 when it doesn't.
    /// - Parameter isLast: it may not be typed to its end.
    static func likeness(_ typed: [Unicode.Scalar], _ word: [Unicode.Scalar], isLast: Bool) -> Double {
        let limit = limit(typed.count)
        guard limit > 0 else { return 0 }
        if let wrong = distance(typed[...], word[...], limit: limit) { return 0.8 - 0.12 * Double(wrong) - (typed.first == word.first ? 0 : 0.1) }
        guard isLast, typed.count > 4, word.count > typed.count, typed.first == word.first else { return 0 }
        for count in [typed.count, typed.count + 1, typed.count - 1] where count < word.count {
            if distance(typed[...], word.prefix(count), limit: 1) != nil { return 0.56 }
        }
        return 0
    }

    /// How many letters are missing, too many, wrong or in each other's place. `nil` for more than the limit.
    static func distance(_ one: Letters, _ other: Letters, limit: Int) -> Int? {
        guard abs(one.count - other.count) <= limit else { return nil }
        guard !one.isEmpty, !other.isEmpty else { return max(one.count, other.count) }
        let one = Array(one), other = Array(other)
        var before = [Int](), last = Array(0...other.count)
        for row in 1...one.count {
            var line = [row], least = row
            line.reserveCapacity(other.count + 1)
            for column in 1...other.count {
                var next = min(last[column] + 1, line[column - 1] + 1, last[column - 1] + (one[row - 1] == other[column - 1] ? 0 : 1))
                if row > 1, column > 1, one[row - 1] == other[column - 2], one[row - 2] == other[column - 1] { next = min(next, before[column - 2] + 1) }
                line.append(next)
                least = min(least, next)
            }
            if least > limit { return nil }
            (before, last) = (last, line)
        }
        return last[other.count] <= limit ? last[other.count] : nil
    }
}

/// Picks one title for someone who can't decide.
enum Surprise {
    /// A good one that goes with what the viewer likes, and another one each time.
    static func pick(_ titles: [AlikeTitle], taste: TasteOrder, seen: SeenTitles, day: String, using dice: inout some RandomNumberGenerator) -> AlikeTitle? {
        let new = titles.filter { $0.poster != nil && AlikeOrder.isOut($0, day) && !seen.contains($0) }
        return taste.sorted(new).filter { $0.entry.quality >= 62 }.prefix(most).randomElement(using: &dice)?.title
    }

    /// Everything among these is something they will probably like.
    private static let most = 60
}
