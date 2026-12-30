import Foundation

/// A title's name, ready to be compared with what the viewer types.
struct SearchName: Equatable, Sendable {
    /// Without accents, capitals, gaps and signs, and without "the" at its beginning.
    let plain: String
    /// Its words, each of them plain.
    let words: [String]

    /// How well a name fits. The best one is the last.
    enum Fit: Int, Comparable {
        /// Every word begins a word of the name.
        case words
        /// The name begins like this.
        case beginning
        case whole

        static func < (one: Fit, other: Fit) -> Bool { one.rawValue < other.rawValue }
    }

    private static let articles: Set<String> = ["the", "a", "an"]

    init(_ name: String) {
        let joined = name.filter { $0 != "'" && $0 != "’" }
        var words = joined.split { !$0.isLetter && !$0.isNumber }.map { FilmName.plain(String($0)) }
        if words.count > 1, Self.articles.contains(words[0]) { words.removeFirst() }
        self.words = words
        plain = words.joined()
    }

    /// `nil` when these words aren't in the name. An add-on can have found it all the same, by an actor for example.
    func fit(_ typed: SearchName) -> Fit? {
        guard !typed.plain.isEmpty else { return nil }
        if plain == typed.plain { return .whole }
        if plain.hasPrefix(typed.plain) { return .beginning }
        return typed.words.allSatisfy { word in words.contains { $0.hasPrefix(word) } } ? .words : nil
    }
}

/// What the viewer has kept or begun, to search in without asking anyone.
struct KnownTitles: Sendable {
    static let most = 12
    private let titles: [(title: KeptTitle, name: SearchName)]

    init(_ titles: [KeptTitle]) { self.titles = titles.map { ($0, SearchName($0.name)) } }

    /// There can be thousands of them, so they are prepared out of the way.
    static func of(_ titles: [KeptTitle]) async -> KnownTitles {
        await Task.detached(priority: .userInitiated) { KnownTitles(titles) }.value
    }

    var names: [String] { titles.map(\.title.name) }

    /// The ones that fit best first, and among those the last one they did something with.
    func fitting(_ words: String) -> [KeptTitle] {
        let typed = SearchName(words)
        // One letter fits half a library.
        guard typed.plain.count > 1 else { return [] }
        let found = titles.enumerated().compactMap { place, one in one.name.fit(typed).map { (fit: $0, place: place, title: one.title) } }
        return found.sorted { ($1.fit, $0.place) < ($0.fit, $1.place) }.prefix(Self.most).map(\.title)
    }
}

extension SearchShown {
    static let mostOfBest = 10

    /// Films and series together, the ones whose name fits best first. Nothing where one group holds everything anyway, or
    /// where no name has these words, as with an actor's.
    func best(for words: String) -> [Poster] {
        guard groups.filter({ !$0.items.isEmpty }).count > 1 else { return [] }
        let typed = SearchName(words)
        var seen: Set<String> = []
        var found: [(fit: SearchName.Fit, place: Int, group: Int, poster: Poster)] = []
        for (number, group) in groups.enumerated() {
            for (place, poster) in group.items.enumerated() {
                guard let fit = SearchName(poster.name).fit(typed), seen.insert(poster.key).inserted else { continue }
                found.append((fit, place, number, poster))
            }
        }
        // An add-on names what most people look for first, so its order counts among those that fit as well.
        return found.sorted { ($1.fit, $0.place, $0.group) < ($0.fit, $1.place, $1.group) }.prefix(Self.mostOfBest).map(\.poster)
    }
}

extension SearchShown {
    /// One of them is called exactly this.
    func hasName(_ words: String) -> Bool {
        let typed = SearchName(words)
        return groups.contains { $0.items.contains { SearchName($0.name).fit(typed) == .whole } }
    }

    /// One of them has these words in its name.
    func hasAnyName(_ words: String) -> Bool {
        let typed = SearchName(words)
        return groups.contains { $0.items.contains { SearchName($0.name).fit(typed) != nil } }
    }
}

extension Poster {
    /// "Film, 2021" or "Series, 2008–2013".
    var kindAndYears: String {
        let kind = switch type.lowercased() {
        case "movie": tr("Film")
        case "channel": tr("Channel")
        default: TypeName.of(type)
        }
        return [kind, release].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")
    }
}
