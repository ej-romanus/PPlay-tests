import Foundation

/// What the page of results shows: the titles that fit best, and below them one row of films and one of series, whichever add-on found them.
struct SearchShown: Equatable, Sendable {
    struct Group: Identifiable, Equatable, Sendable {
        var type: String
        var items: [Poster]

        var id: String { type }
        var name: String { TypeName.of(type) }
    }

    enum Lack { case nothingFound, failed }

    /// The last that the add-ons found, and for which words. It stays while they look for the next ones.
    private struct Answer: Equatable, Sendable {
        var words: String
        var groups: [Group]
    }

    /// What this belongs to.
    private(set) var words = ""
    private(set) var top: [Poster] = []
    /// What isn't among those above already, nor among the viewer's own.
    private(set) var groups: [Group] = []
    /// Nothing is there yet, and nothing from before could stand in for it.
    private(set) var isWaiting = false
    /// The rows are from the words before.
    private(set) var isHeld = false
    /// Everyone has answered, or had long enough to.
    private(set) var isDone = false
    /// Why there is nothing, once that is certain.
    private(set) var lack: Lack?
    /// An add-on didn't answer, or is still being asked although this is done.
    private(set) var hasFailed = false, isStillAsking = false
    /// An add-on has a title that is called exactly this, or one that has these words in its name.
    private(set) var isNamed = false, hasName = false
    /// All of them have answered, and none has anything.
    private(set) var hasNothing = false
    private var answer: Answer?

    static let mostOnTop = 10
    private static let mostInARow = 60
    /// With no more than this a row for each kind would stand nearly empty.
    private static let few = 6

    typealias Score = (_ poster: Poster, _ place: Int) -> (score: Double, isWhole: Bool)?

    /// What comes after this. Nothing that is there already moves for what arrives later: the rows change over once, at the first answer.
    /// - Parameters:
    ///   - held: what is shown now.
    ///   - search: the add-ons' answers for these words. `nil` while they weren't asked.
    ///   - found: what the titles on this device have.
    ///   - isLate: whoever hasn't answered by now isn't waited for.
    ///   - score: how well a title fits what was typed.
    static func next(after held: SearchShown?, _ search: Search?, _ found: SearchFound, isLate: Bool = false, score: Score) -> SearchShown {
        let rows = search?.rows ?? [], asked = rows.contains { $0.state == .loading || $0.state == .waiting }
        var all = Titles(rows)
        let hits = all.fitting(score)
        all.sort(by: hits)
        var next = SearchShown(words: found.words, top: found.top)
        next.isDone = search != nil && (isLate || !asked)
        next.isStillAsking = next.isDone && asked
        next.hasFailed = rows.contains { $0.state == .failed }
        (next.hasName, next.isNamed) = (!hits.isEmpty, hits.contains(where: \.isWhole))
        next.answer = held?.answer

        if all.isEmpty {
            next.hasNothing = search?.state == .empty && !next.hasFailed
            if !next.isDone {
                if let answer = held?.answer, SearchName(answer.words).goes(on: SearchName(found.words)) {
                    let fitting = answer.groups.compactMap { $0.filtered { score($0, 0) != nil } }, old = Titles(groups: fitting.isEmpty ? answer.groups : fitting)
                    next.begin(old, old.fitting(score), found, score)
                    next.isHeld = !next.groups.isEmpty || next.top != found.top
                }
                next.isWaiting = !next.isHeld
            } else if search?.state == .failed {
                next.lack = .failed
            } else if next.top.isEmpty {
                next.lack = .nothingFound
            }
            return next
        }
        if let held, held.answer?.words == found.words, !held.isHeld {
            (next.top, next.groups) = (held.top, held.groups)
            next.add(all, hits, found.yours)
        } else {
            next.begin(all, hits, found, score)
        }
        next.answer = Answer(words: found.words, groups: all.groups)
        return next
    }

    /// The first answer.
    private mutating func begin(_ all: Titles, _ hits: [Titles.Hit], _ found: SearchFound, _ score: Score) {
        let known = Titles.Seen(found.top + found.yours.map(Poster.init)), new = hits.filter { !known.has($0.poster) }
        // One that is called exactly this and is better known may stand before those that the device found.
        let first = found.top.first.flatMap { score($0, 0)?.score } ?? -100
        let before = new.filter { found.top.isEmpty || first < 0 || $0.isWhole && $0.score > first }, early = Set(before.map(\.poster.key))
        top = Array((before.map(\.poster) + found.top + new.filter { !early.contains($0.poster.key) }.map(\.poster)).prefix(Self.mostOnTop))
        groups = without(all.groups, found.yours)
        let rest = groups.flatMap(\.items)
        // So little that all of it has room in one row. Only at once, or it would jump away under a finger.
        if isDone, !isStillAsking, top.count + rest.count <= Self.few, !top.isEmpty && !rest.isEmpty || groups.count > 1 { (top, groups) = (top + rest, []) }
    }

    /// What came later goes to the end.
    private mutating func add(_ all: Titles, _ hits: [Titles.Hit], _ yours: [KeptTitle]) {
        let known = Titles.Seen(top + groups.flatMap(\.items) + yours.map(Poster.init))
        let new = hits.map(\.poster).filter { !known.has($0) }.prefix(max(0, Self.mostOnTop - top.count))
        top += new
        let above = Titles.Seen(Array(new))
        for group in all.groups {
            guard let group = group.filtered({ !known.has($0) && !above.has($0) }) else { continue }
            if let place = groups.firstIndex(where: { $0.type == group.type }) {
                groups[place].items = Array((groups[place].items + group.items).prefix(Self.mostInARow))
            } else { groups.append(group) }
        }
    }

    private func without(_ groups: [Group], _ yours: [KeptTitle]) -> [Group] {
        let above = Titles.Seen(top + yours.map(Poster.init))
        return groups.compactMap { $0.filtered { !above.has($0) }?.cut(to: Self.mostInARow) }
    }

    /// Everything in one list.
    var lines: [Poster] { top + groups.flatMap(\.items) }

    /// For VoiceOver.
    var spoken: String { lines.isEmpty ? tr("Nothing found") : tr("\(count: lines.count) results") }
}

extension SearchShown.Group {
    /// `nil` when nothing is left.
    fileprivate func filtered(_ stays: (Poster) -> Bool) -> Self? {
        let items = items.filter(stays)
        return items.isEmpty ? nil : Self(type: type, items: items)
    }

    fileprivate func cut(to most: Int) -> Self { Self(type: type, items: Array(items.prefix(most))) }
}

/// The titles that several add-ons have found, each once.
private struct Titles {
    struct Hit {
        var poster: Poster
        var score: Double
        var isWhole: Bool
        /// Where it stood.
        var place: Int, group: Int
    }

    /// A title is the same when it has the same number, or the same name and year. Add-ons number them in ways of their own.
    struct Seen {
        private var ids: Set<String> = [], names: Set<String> = []

        init(_ posters: [Poster]) {
            for poster in posters {
                ids.insert(poster.key)
                if let name = poster.nameAndYear { names.insert(name) }
            }
        }

        func has(_ poster: Poster) -> Bool { ids.contains(poster.key) || poster.nameAndYear.map(names.contains) ?? false }
    }

    private(set) var groups: [SearchShown.Group] = []
    var isEmpty: Bool { groups.isEmpty }

    init(groups: [SearchShown.Group]) { self.groups = groups }

    init(_ rows: [BoardRow]) {
        // By kind, and there by add-on, because one can have a title in more than one of its lists.
        var kinds = ["movie", "series"], lists: [String: [(addon: String, items: [Poster])]] = [:]
        for row in rows {
            for poster in row.items {
                let kind = row.type != "anime" ? row.type : poster.type == "movie" ? "movie" : "series"
                if !kinds.contains(kind) { kinds.append(kind) }
                if let place = lists[kind]?.firstIndex(where: { $0.addon == row.addon }) { lists[kind]![place].items.append(poster) }
                else { lists[kind, default: []].append((row.addon, [poster])) }
            }
        }
        for kind in kinds {
            guard let lists = lists[kind] else { continue }
            groups.append(SearchShown.Group(type: kind, items: Self.once(Self.byTurns(lists.map(\.items)))))
        }
    }

    /// The first of each, the second of each, and so on.
    private static func byTurns(_ lists: [[Poster]]) -> [Poster] {
        (0..<(lists.map(\.count).max() ?? 0)).flatMap { place in lists.compactMap { $0.indices.contains(place) ? $0[place] : nil } }
    }

    /// Of several copies the one with IMDb's number stays, because the most add-ons know that one, and then the one that anime have.
    private static func once(_ posters: [Poster]) -> [Poster] {
        var once: [Poster] = [], places: [String: Int] = [:]
        func worth(_ poster: Poster) -> Int { poster.id.hasPrefix("tt") ? 2 : poster.id.hasPrefix("kitsu:") ? 1 : 0 }
        for poster in posters {
            let name = poster.nameAndYear
            if let place = places[poster.key] ?? name.flatMap({ places[$0] }) {
                if worth(poster) > worth(once[place]) { once[place] = poster }
                places[poster.key] = place
            } else {
                places[poster.key] = once.count
                if let name { places[name] = once.count }
                once.append(poster)
            }
        }
        return once
    }

    /// Those whose names have the words, the best first.
    func fitting(_ score: SearchShown.Score) -> [Hit] {
        groups.enumerated().flatMap { number, group in
            group.items.enumerated().compactMap { place, poster in score(poster, place).map { fit in Hit(poster: poster, score: fit.score, isWhole: fit.isWhole, place: place, group: number) } }
        }.sorted { ($1.score, $0.place, $0.group) < ($0.score, $1.place, $1.group) }
    }

    /// What fits comes first in the rows too, and the rest stays as the add-ons have it, as with an actor's films.
    mutating func sort(by hits: [Hit]) {
        for (number, group) in groups.enumerated() {
            let first = hits.filter { $0.group == number }.map(\.poster), keys = Set(first.map(\.key))
            groups[number].items = first + group.items.filter { !keys.contains($0.key) }
        }
    }
}

extension [Poster] {
    /// Without those that came before. Add-ons name some titles twice.
    var unique: [Poster] {
        var seen: Set<String> = []
        return filter { seen.insert($0.key).inserted }
    }
}

extension Poster {
    /// Two types can use the same id.
    var key: String { "\(type)\n\(id)" }

    /// The same for one title however add-ons number it. `nil` without a year: two that share a name stay apart then.
    var nameAndYear: String? { FilmYears.year(release).map { "\(type)\n\(SearchName(name).plain)\n\($0)" } }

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
