import Foundation

/// A name of a title, or what the viewer types, ready to be compared with others.
struct SearchName: Equatable, Sendable {
    /// Without accents, capitals, gaps and signs, without "the" at its beginning, and without "and", which some leave out.
    let plain: String

    /// How well a name fits. The best one is the last.
    enum Fit: Int, Comparable {
        /// Every word is in the name or begins one of its words. "of" and the like may be missing.
        case words
        /// The name begins like this.
        case beginning
        case whole

        static func < (one: Fit, other: Fit) -> Bool { one.rawValue < other.rawValue }
    }

    struct Match: Equatable, Sendable {
        /// From 0.5 on. A whole name has 1.5, and every word of it 1 at most.
        var score: Double
        /// `nil` when it only fits with other letters than those that were typed.
        var fit: Fit?
        /// "lotr" stands for the first letters of its words.
        var isShort = false
    }

    fileprivate struct Word: Equatable, Sendable {
        var letters: [Unicode.Scalar]
        /// Of "4", "four" and "IV".
        var number: Int?
        /// It says little, so it may be missing.
        var isSmall: Bool

        /// Long words say more.
        var weight: Double { isSmall ? 0.25 : Double(min(8, max(3, letters.count))) }
    }

    /// With the article at its beginning.
    fileprivate let words: [Word]
    private let article: String?
    /// Of `plain`, and how many of them there are after each word.
    private let letters: [Unicode.Scalar], ends: [Int]
    /// And how many before a colon, as that part is a name by itself.
    private let main: Int?
    /// The same with every number written as one, "rocky4" for "Rocky IV". `nil` where there is none.
    private let counted: [Unicode.Scalar]?
    /// "lotr", with and without the article, and of what stands before a colon. Two letters could be anything.
    private let short: [[Unicode.Scalar]]
    /// Languages without gaps between their words.
    private let hasNoGaps: Bool

    private static let articles: Set<String> = ["the", "a", "an"]
    private static let small: Set<String> = ["the", "a", "an", "of", "and", "or", "in", "to", "no", "part", "chapter", "vol", "volume", "episode"]
    private static let romans = ["ii": 2, "iii": 3, "iv": 4, "v": 5, "vi": 6, "vii": 7, "viii": 8, "ix": 9, "x": 10, "xi": 11, "xii": 12, "xiii": 13]
    private static let spelt = ["one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7, "eight": 8, "nine": 9, "ten": 10,
                                "eleven": 11, "twelve": 12, "thirteen": 13]

    init(_ name: String) {
        let all = Self.split(name).map(FilmName.plain)
        let words = all.enumerated().map { place, word in
            // "I" and "X" can be words, and a first "V" is one.
            let number = Int(word).flatMap { word.utf8.count < 5 ? $0 : nil } ?? (place > 0 || all.count == 1 ? Self.romans[word] : nil) ?? Self.spelt[word]
            return Word(letters: Array(word.unicodeScalars), number: number, isSmall: Self.small.contains(word))
        }
        let hasArticle = all.count > 1 && Self.articles.contains(all[0])
        var said = Array(zip(all, words).dropFirst(hasArticle ? 1 : 0))
        if said.contains(where: { $0.0 != "and" }) { said.removeAll { $0.0 == "and" } }
        self.words = words
        article = hasArticle ? all[0] : nil
        plain = said.map(\.0).joined()
        letters = Array(plain.unicodeScalars)
        var end = 0
        ends = said.map { end += $0.1.letters.count; return end }
        counted = said.contains { $0.1.number != nil } ? said.flatMap { word in word.1.number.map { Array(String($0).unicodeScalars) } ?? word.1.letters } : nil
        hasNoGaps = letters.contains(where: Self.hasNoGaps)

        func first(_ words: some Sequence<Word>) -> [Unicode.Scalar] { words.compactMap(\.letters.first) }
        let before = name.contains(":") ? Self.split(String(name.prefix { $0 != ":" })).count : words.count
        let parts = before > 0 && before < words.count ? [words[...], words[..<before]] : [words[...]]
        short = parts.flatMap { hasArticle ? [first($0), first($0.dropFirst())] : [first($0)] }.filter { $0.count > 2 }
        main = parts.count > 1 ? zip(all, words).prefix(before).dropFirst(hasArticle ? 1 : 0).filter { $0.0 != "and" }.reduce(0) { $0 + $1.1.letters.count } : nil
    }

    /// For a list by name: "The Glass Regent" stands under G.
    var forOrder: String { words.dropFirst(article == nil ? 0 : 1).map { String(String.UnicodeScalarView($0.letters)) }.joined(separator: " ") }

    /// As they are written: "Spider", "Man", "2" for "Spider-Man 2" and for "Spider Man2", but "Ocean’s".
    private static func split(_ name: String) -> [String] {
        let text = name.contains("&") ? name.replacing("&", with: " and ") : name
        return text.split { !$0.isLetter && !$0.isNumber && $0 != "'" && $0 != "’" }.filter { $0.contains { $0.isLetter || $0.isNumber } }.flatMap { word in
            // "rocky4", but not "se7en" or "s2e5".
            let digits = word.reversed().prefix { $0.isNumber }.count, letters = word.dropLast(digits)
            return 1...2 ~= digits && letters.count > 2 && letters.allSatisfy(\.isLetter) ? [String(letters), String(word.suffix(digits))] : [String(word)]
        }
    }

    private static func hasNoGaps(_ letter: Unicode.Scalar) -> Bool {
        switch letter.value {
        case 0x3040...0x30FF, 0x3400...0x9FFF, 0xAC00...0xD7AF, 0xF900...0xFAFF, 0x20000...0x3FFFF: true
        default: false
        }
    }

    /// One letter fits half of everything, but "the g" says more, and in Chinese, Japanese and Korean it is a word.
    var isEnough: Bool { letters.count > 1 || hasNoGaps || article != nil }
    var isEmpty: Bool { letters.isEmpty }
    /// How many words it has.
    var count: Int { words.count }
    /// The other one is a whole word of this.
    func hasWord(_ other: SearchName) -> Bool { words.contains { $0.letters == other.letters } }

    /// The viewer went on typing, took something back, or put a letter right.
    func goes(on other: SearchName) -> Bool {
        guard !letters.isEmpty, !other.letters.isEmpty else { return false }
        return letters.starts(with: other.letters) || other.letters.starts(with: letters) || Spelling.distance(letters[...], other.letters[...], limit: 1) != nil
    }

    // MARK: Comparing

    /// `nil` when these words aren't in the name. An add-on can have found it all the same, by an actor for example.
    func fit(_ typed: SearchName) -> Fit? { match(typed)?.fit }

    /// - Parameter corrects: takes words with a letter or two that are wrong. That takes longer.
    func match(_ typed: SearchName, corrects: Bool = false) -> Match? {
        guard !typed.letters.isEmpty else { return nil }
        // Whoever writes "the" means a name with it.
        let isOther = typed.article != nil && typed.article != article
        if letters == typed.letters || counted != nil && counted == typed.counted { return Match(score: isOther ? 1.48 : 1.5, fit: .whole) }
        if let isWhole = begins(like: typed) { return Match(score: (isWhole ? 1.18 : 1) - (isOther ? 0.25 : 0), fit: .beginning) }
        if typed.words.count == 1, typed.letters.count > 2 {
            if short.contains(typed.letters) { return Match(score: 1.12, fit: .words, isShort: true) }
            if typed.letters.count > 3, short.contains(where: { $0.starts(with: typed.letters) }) { return Match(score: 1.05, fit: .words, isShort: true) }
        }
        guard typed.isEnough else { return nil }
        if typed.hasNoGaps { return contains(typed) ? Match(score: 0.85, fit: .words) : corrects ? corrected(typed) : nil }
        if let score = inWords(typed, corrects: false) { return Match(score: score, fit: .words) }
        return corrects ? corrected(typed) : nil
    }

    /// Whether it does so up to the end of a word. `nil` when it doesn't at all.
    private func begins(like typed: SearchName) -> Bool? {
        func begins(_ all: [Unicode.Scalar], _ first: [Unicode.Scalar]) -> Bool {
            guard all.count > first.count, let last = first.last, all.starts(with: first) else { return false }
            // The 2 of "dune 2" isn't the one of "Dune 2000".
            return !(last.isDigit && all[first.count].isDigit)
        }
        if begins(letters, typed.letters) { return ends.contains(typed.letters.count) }
        guard let counted, let other = typed.counted, begins(counted, other) else { return nil }
        // Its last word is mostly the number.
        return typed.words.last?.number != nil
    }

    private func contains(_ typed: SearchName) -> Bool {
        letters.indices.contains { letters[$0...].starts(with: typed.letters) }
    }

    /// Each typed word at the word of the name that it fits best. From 0 to 1, or `nil` when one is missing.
    private func inWords(_ typed: SearchName, corrects: Bool) -> Double? {
        var used = 0, sum = 0.0, weight = 0.0, isInOrder = true, last = -1, isPart = false
        for (place, word) in typed.words.enumerated() {
            let isLast = place == typed.words.count - 1
            var best = 0.0, at = -1
            for (other, mine) in words.enumerated() {
                // Of two that fit as well, the one after the last is meant.
                let one = Self.like(word, mine, isLast: isLast, corrects: corrects) + (other == last + 1 ? 0.001 : 0)
                if one > best + 0.0001, one > 0.01 { (best, at) = (one, other) }
            }
            // "Spiderman" is two words of "Spider-Man: No Way Home".
            if at < 0, let first = words.indices.dropLast().first(where: { word.letters == words[$0].letters + words[$0 + 1].letters }) { (best, at, used) = (1, first + 1, used + 1) }
            if at < 0 { if word.isSmall { weight += word.weight; continue } else { return nil } }
            if word.number != nil, best < 0.8 { isPart = true }
            used += 1
            if at < last { isInOrder = false }
            last = at
            sum += min(1, best) * word.weight
            weight += word.weight
        }
        guard used > 0 else { return nil }
        let share = Double(used) / Double(max(1, words.filter { !$0.isSmall }.count))
        let score = sum / weight * (0.9 + 0.1 * min(1, share)) - (isInOrder ? 0 : 0.04)
        return isPart ? min(score, 0.6) : score > 0.5 ? score : nil
    }

    /// How well a typed word stands for one of the name, from 0 to 1.
    private static func like(_ typed: Word, _ word: Word, isLast: Bool, corrects: Bool) -> Double {
        if typed.letters == word.letters { return 1 }
        if let one = typed.number, let other = word.number {
            if one == other { return 0.95 }
            // The viewer may be on their way to 1917.
            return isLast && word.letters.count > typed.letters.count && word.letters.starts(with: typed.letters) && word.letters[0].isDigit ? 0.6 : 0
        }
        if typed.letters.count > 1 || isLast, word.letters.starts(with: typed.letters) { return isLast ? typed.letters.count == 1 && word.isSmall ? 0.3 : 0.93 : 0.8 }
        guard corrects, typed.number == nil, word.number == nil || word.letters.count > 3 else { return 0 }
        return Spelling.likeness(typed.letters, word.letters, isLast: isLast)
    }

    /// With letters that are wrong, and with gaps in other places too.
    private func corrected(_ typed: SearchName) -> Match? {
        var best = typed.hasNoGaps ? 0 : inWords(typed, corrects: true) ?? 0
        let limit = Spelling.limit(typed.letters.count, isName: true)
        if best < 0.6, limit > 0 {
            // Another number is another film, and not a slip.
            for name in [letters[...]] + (main.map { [letters.prefix($0)] } ?? []) where name.filter(\.isDigit) == typed.letters.filter(\.isDigit) {
                if let wrong = Spelling.distance(typed.letters[...], name, limit: limit) { best = max(best, 0.8 - 0.1 * Double(wrong)) }
            }
        }
        return best > 0.5 ? Match(score: best, fit: nil) : nil
    }
}

extension SearchName {
    /// What was typed with the words of a name in the place of the mistyped ones: "Harry Potter" for "harry poter", and not all of the
    /// film's name. Where only the whole fits, such as "Spider-Man" for "spidr man", it is the name up to its colon.
    static func corrected(_ typed: String, by name: String) -> String {
        let asked = SearchName(typed), known = SearchName(name), written = split(name)
        let main = name.split(separator: ":").first.map { $0.trimmingCharacters(in: .whitespaces) } ?? name
        guard known.inWords(asked, corrects: true) != nil else { return main }
        var last = -1
        let words = zip(split(typed), asked.words.enumerated()).map { text, word in
            let isLast = word.offset == asked.words.count - 1
            func like(_ place: Int) -> Double { SearchName.like(word.element, known.words[place], isLast: isLast, corrects: true) + (place == last + 1 ? 0.001 : 0) }
            guard let best = known.words.indices.max(by: { like($0) < like($1) }), like(best) > 0.01 else { return text }
            last = best
            return written[best]
        }
        return words.joined(separator: " ").capitalizedFirst
    }
}

extension String {
    fileprivate var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}

extension Unicode.Scalar {
    fileprivate var isDigit: Bool { 0x30...0x39 ~= value }
}
