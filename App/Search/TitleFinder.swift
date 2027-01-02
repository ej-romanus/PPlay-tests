import Foundation

/// What was typed: a name, maybe with a year or an episode behind it.
struct SearchWords: Equatable, Sendable {
    let text: String
    let name: SearchName
    /// Without the year or the episode. `nil` where there is neither.
    let rest: SearchName?
    /// The same as it was typed.
    let restText: String?
    let year: Int?
    let isEpisode: Bool

    /// - Parameter now: this year. The next one is the last that a film can be from.
    init(_ text: String, now: Int = Calendar.viewers.component(.year, from: .now)) {
        var words = text.split(whereSeparator: \.isWhitespace).map(String.init), year: Int?
        let count = words.count
        Self.dropEpisode(&words)
        isEpisode = words.count < count
        if words.count > 1, let last = words.last.map({ $0.trimmingCharacters(in: .punctuationCharacters) }), last.count == 4, let number = Int(last), number >= 1900, number <= now + 1 {
            year = number
            words.removeLast()
        }
        (self.text, self.year, name) = (text, year, SearchName(text))
        restText = isEpisode || year != nil ? words.joined(separator: " ") : nil
        rest = restText.map { SearchName($0) }
    }

    private static let seasons: Set<String> = ["season", "episode", "staffel", "folge", "temporada", "episodio", "capitulo", "saison", "stagione", "puntata", "сезон", "серия",
                                               "эпизод", "sezon", "bolum"]

    /// "s2 e5", "2x05", "season 3", "2. Staffel" and "シーズン2", but never the first word.
    private static func dropEpisode(_ words: inout [String]) {
        var place = 1
        while place < words.count {
            let word = FilmName.plain(words[place])
            func isNumber(_ at: Int) -> Bool { at > 0 && words.indices.contains(at) && words[at].count < 5 && words[at].allSatisfy { $0.isNumber || $0 == "." } }
            if word.wholeMatch(of: #/s\d{1,2}(e\d{1,4})?|e\d{1,4}|\d{1,2}x\d{1,3}|(シーズン|시즌|第)\d{1,4}(季|話|话|集|期|화|기)?/#) != nil {
                words.remove(at: place)
            } else if seasons.contains(word), isNumber(place + 1) {
                words.removeSubrange(place...place + 1)
            } else if seasons.contains(word), isNumber(place - 1), place > 1 {
                words.removeSubrange(place - 1...place)
                place -= 1
            } else { place += 1 }
        }
    }
}

/// How well known titles are, and by which other names. SearchNames.tsv was written by hand: a line has a title's number at IMDb, how many
/// know it (0 for few, 3 for everybody, or nothing), and names that people type for it, with "|" between them. A fourth part has its names
/// in other languages, which `scripts/taste/names.py` writes.
struct SearchNames: Sendable {
    static let shared = SearchNames(Bundle.main.url(forResource: "SearchNames", withExtension: "tsv").flatMap { try? Data(contentsOf: $0) })

    private(set) var known: [String: Int] = [:]
    private(set) var others: [String: [String]] = [:]

    init(_ file: Data?) {
        for line in String(decoding: file ?? Data(), as: UTF8.self).split(separator: "\n") {
            let parts = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard parts.count > 1 else { continue }
            known[parts[0]] = Int(parts[1])
            let names = parts.dropFirst(2).flatMap { $0.split(separator: "|").map(String.init) }
            if !names.isEmpty { others[parts[0]] = names }
        }
    }
}

/// What the titles on this device have for some words, before anyone is asked.
struct SearchFound: Equatable, Sendable {
    var words = ""
    /// The ones that fit best, without the viewer's own.
    var top: [Poster] = []
    var yours: [KeptTitle] = []
    var people: [Person] = []
    /// Someone among them is meant rather than a title.
    var arePeopleFirst = false
    /// None of the others fits better than one of the viewer's own.
    var areYoursFirst = true
    /// One of them is called exactly this.
    var isNamed = false
    /// What was meant, when nothing has these words: "Harry Potter".
    var meant: [String] = []
    /// What to ask the add-ons for. They mostly know a title by its English name, and none of its episodes.
    var asks = ""

    var isEmpty: Bool { top.isEmpty && yours.isEmpty }
}

/// Finds films and series among those that PPlay knows by itself: the good ones that it ships with, the popular ones that are on the device
/// already, and the viewer's own. It answers within a few milliseconds, also without a connection.
struct TitleFinder: Sendable {
    static let most = 10

    fileprivate struct Entry: Sendable {
        var poster: Poster
        /// Its own first.
        var names: [SearchName]
        var fame: Double
        var year: Int?

        var isSeries: Bool { poster.type != "movie" }
    }

    private struct Hit {
        var place: Int
        var match: SearchName.Match
        var score: Double
        /// By another name than its own.
        var isOther: Bool
    }

    /// What it always knows. That takes the longest to read, so it stays.
    struct Shelf: Sendable {
        static let shared = Shelf(table: .shared, names: .shared)
        fileprivate let entries: [Entry]
        /// Their names with their years, for titles that an add-on numbers in a way of its own.
        fileprivate let had: Set<String>
        fileprivate let table: TasteTable, names: SearchNames

        init(table: TasteTable, names: SearchNames) {
            (self.table, self.names) = (table, names)
            let posters = table.titles.map(\.asPoster)
            entries = posters.map { Self.entry($0, table, names, place: nil) }
            had = Set(posters.compactMap(\.nameAndYear))
        }

        fileprivate static func entry(_ poster: Poster, _ table: TasteTable, _ names: SearchNames, place: Int?) -> Entry {
            Entry(poster: poster, names: TitleFinder.names(of: poster.id, poster.name, names), fame: TitleFinder.fame(of: poster.id, table, names, place: place) ?? 0,
                  year: FilmYears.year(poster.release))
        }
    }

    private let shelf: Shelf
    /// How far up they are in a list of popular titles.
    private let places: [String: Int]
    private let entries: [Entry]
    private let kept: [(title: KeptTitle, names: [SearchName])]

    /// - Parameters:
    ///   - popular: titles with their places in a list, the best known ones first.
    ///   - kept: the viewer's own, the last one they did something with first.
    init(shelf: Shelf = .shared, popular: [(poster: Poster, place: Int)] = [], kept: [KeptTitle] = []) {
        self.shelf = shelf
        let places = Dictionary(popular.map { ($0.poster.id, $0.place) }, uniquingKeysWith: min)
        var entries = shelf.entries, had: Set<String> = []
        for (place, entry) in entries.enumerated() {
            had.insert(entry.poster.id)
            if let first = places[entry.poster.id] { entries[place].fame = max(entry.fame, Self.fame(at: first)) }
        }
        for one in popular where ["movie", "series"].contains(one.poster.type) && had.insert(one.poster.id).inserted {
            if !one.poster.id.hasPrefix("tt"), one.poster.nameAndYear.map(shelf.had.contains) == true { continue }
            entries.append(Shelf.entry(one.poster, shelf.table, shelf.names, place: places[one.poster.id]))
        }
        (self.places, self.entries) = (places, entries)
        self.kept = kept.map { ($0, Self.names(of: $0.id, $0.name, shelf.names)) }
    }

    private static func names(of id: String, _ name: String, _ names: SearchNames) -> [SearchName] { [SearchName(name)] + (names.others[id] ?? []).map { SearchName($0) } }

    private static func fame(at place: Int) -> Double { max(0.4, 2.2 - 0.03 * Double(place)) }

    /// From about -3 to 4. `nil` for a title that nobody has said anything about.
    private static func fame(of id: String, _ table: TasteTable, _ names: SearchNames, place: Int?) -> Double? {
        let entry = table.entry(id), known = [entry?.fame, names.known[id].map { -0.5 + 0.9 * Double($0) }, place.map(fame)].compactMap { $0 }
        return known.max().map { $0 + ((entry?.quality ?? 60) - 60) / 30 }
    }

    // MARK: Finding

    /// Titles whose names have these words. Only where there are none, those that have nearly the same.
    func find(_ text: String) -> SearchFound {
        let words = SearchWords(text)
        var found = SearchFound(words: text, asks: text)
        guard !words.name.isEmpty else { return found }
        var (hits, isByRest) = hits(words, corrects: false), mine = yours(words, corrects: false)
        // Films with the same letters at the beginning of their words, that hardly anyone calls by those.
        hits.removeAll { $0.match.isShort && entries[$0.place].fame < 1.2 }
        let isCorrected = hits.isEmpty && mine.isEmpty && words.name.isEnough
        if isCorrected { ((hits, isByRest), mine) = (self.hits(words, corrects: true), yours(words, corrects: true)) }
        found.yours = mine.map(\.title)
        let best = hits.map(\.score).max() ?? 0, own = Set(found.yours.map(\.id))
        // What fits much worse than the first one wasn't meant.
        hits = hits.filter { $0.score > best - 7 }.sorted { ($1.score, $0.place) < ($0.score, $1.place) }
        let first = hits.first { !own.contains(entries[$0.place].poster.id) }
        if let first, let mine = mine.first { found.areYoursFirst = mine.match.score >= first.match.score }
        found.isNamed = !isCorrected && (hits.contains { $0.match.fit == .whole } || mine.contains { $0.match.fit == .whole })
        if isCorrected {
            let names = mine.map(\.title.name) + hits.filter { $0.match.score >= 0.6 }.map { entries[$0.place].poster.name }
            var seen: Set<String> = []
            found.meant = Array(names.prefix(Self.most).map { SearchName.corrected(words.restText ?? text, by: $0) }.filter { seen.insert(SearchName($0).plain).inserted }.prefix(3))
        } else if let one = hits.first, one.isOther, one.match.fit == .whole, hits.dropFirst().allSatisfy({ $0.match.fit == .words }) {
            // Only when nothing else begins like this: "star wars" means more than the first of them.
            found.asks = entries[one.place].poster.name
        } else if isByRest, let rest = words.restText, !hits.isEmpty || !mine.isEmpty {
            found.asks = rest
        }
        found.top = hits.lazy.map { entries[$0.place].poster }.filter { !own.contains($0.id) }.prefix(Self.most).map { $0 }
        return found
    }

    /// How well a title from an add-on fits, on the same scale as those above, and `nil` when its name doesn't have the words.
    /// - Parameter place: in the add-on's list. It names what most people look for first.
    func score(_ poster: Poster, _ words: SearchWords, place: Int) -> (score: Double, isWhole: Bool)? {
        let fame = Self.fame(of: poster.id, shelf.table, shelf.names, place: places[poster.id]) ?? (place < 3 ? 0.5 - 0.3 * Double(place) : -1.5)
        let names = Self.names(of: poster.id, poster.name, shelf.names), year = FilmYears.year(poster.release), isSeries = poster.type != "movie"
        let whole = Self.best(names, words.name, corrects: false), rest = words.rest.flatMap { Self.best(names, $0, corrects: false) }
        if let whole, whole.match.fit != .words || rest == nil { return (Self.score(whole.match, fame), whole.match.fit == .whole) }
        return rest.map { (Self.score($0.match, fame) + Self.extra(words, year, isSeries), $0.match.fit == .whole) }
    }

    private static func score(_ match: SearchName.Match, _ fame: Double) -> Double { 10 * match.score + 0.55 * fame }

    /// What the year and the episode say.
    private static func extra(_ words: SearchWords, _ year: Int?, _ isSeries: Bool) -> Double {
        var extra = 0.0
        if let wanted = words.year, let year {
            let apart = abs(year - wanted)
            extra = apart == 0 ? 3 : apart == 1 ? 2 : -3
        }
        if words.isEpisode { extra += isSeries ? 2 : -2 }
        return extra
    }

    private static func best(_ names: [SearchName], _ typed: SearchName, corrects: Bool) -> (match: SearchName.Match, isOther: Bool)? {
        var best: (match: SearchName.Match, isOther: Bool)?
        for (place, name) in names.enumerated() {
            // Another name says nothing by a word of it alone.
            guard let match = name.match(typed, corrects: corrects), place == 0 || match.fit != .words || match.isShort, match.score > best?.match.score ?? 0 else { continue }
            best = (match, place > 0)
        }
        return best
    }

    /// - Returns: also whether the year or the episode was taken off for them.
    private func hits(_ words: SearchWords, corrects: Bool) -> (hits: [Hit], isByRest: Bool) {
        func all(_ typed: SearchName, _ extra: (Entry) -> Double) -> [Hit] {
            entries.enumerated().compactMap { place, entry in
                Self.best(entry.names, typed, corrects: corrects).map { Hit(place: place, match: $0.match, score: Self.score($0.match, entry.fame) + extra(entry), isOther: $0.isOther) }
            }
        }
        let whole = all(words.name) { _ in 0 }.filter { words.name.isEnough || $0.match.fit == .whole }
        // "Wonder Woman 1984" is a name with its year, and "dune 2021" isn't.
        guard let rest = words.rest, !whole.contains(where: { $0.match.fit == .whole || $0.match.fit == .beginning }) else { return (whole, false) }
        var best = Dictionary(whole.map { ($0.place, $0) }, uniquingKeysWith: { first, _ in first })
        for hit in all(rest, { Self.extra(words, $0.year, $0.isSeries) }) where hit.score > best[hit.place]?.score ?? -100 {
            var hit = hit
            if let year = words.year, let other = entries[hit.place].year, abs(year - other) > 1 {
                // A word of its name and another year are too little, and with the whole name it is another film.
                guard hit.match.fit == .whole || hit.match.fit == .beginning else { continue }
                hit.match.fit = .beginning
            }
            best[hit.place] = hit
        }
        return (best.sorted { $0.key < $1.key }.map(\.value), true)
    }

    /// Among those that fit as well, the last one they did something with comes first.
    private func yours(_ words: SearchWords, corrects: Bool) -> [(title: KeptTitle, match: SearchName.Match)] {
        guard words.name.isEnough else { return [] }
        let found = kept.enumerated().compactMap { place, one -> (place: Int, title: KeptTitle, match: SearchName.Match)? in
            let match = Self.best(one.names, words.name, corrects: corrects) ?? words.rest.flatMap { Self.best(one.names, $0, corrects: corrects) }
            return match.map { found in
                var match = found.match
                // Of theirs nobody knows how many call it by its first letters.
                if match.isShort { match.score = 0.9 }
                return (place, one.title, match)
            }
        }
        return found.sorted { ($1.match.score, $0.place) < ($0.match.score, $1.place) }.prefix(Self.mostKept).map { ($0.title, $0.match) }
    }

    private static let mostKept = 12
}
