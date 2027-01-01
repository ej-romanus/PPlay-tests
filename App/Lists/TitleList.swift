import Foundation

/// A public list of films and series on MDBList, such as "Letterboxd’s Top 500".
struct TitleList: Codable, Hashable, Identifiable, Sendable {
    /// Where MDBList has it: "lists/2236", or "lists/snoak/a24" for one whose address was pasted.
    var path: String
    var name: String
    /// Who keeps it there.
    var owner: String?
    var about: String?
    /// How many of each, once MDBList has counted them.
    var films: Int?
    var series: Int?
    /// Of everything in it.
    var count: Int?
    var likes: Int?
    /// Of the first titles in it.
    var posters: [URL]?

    var id: String { path }

    enum Kind: String, CaseIterable, Sendable {
        case films, series

        /// What MDBList calls it.
        var word: String { self == .films ? "movie" : "show" }
        /// What the add-ons call it.
        var type: String { self == .films ? "movie" : "series" }
    }

    func count(of kind: Kind) -> Int? { kind == .films ? films : series }

    /// Those it may have, the one with the most first.
    var kinds: [Kind] {
        let kinds = Kind.allCases.filter { count(of: $0) != 0 }
        return (films ?? 0) < (series ?? 0) ? kinds.reversed() : kinds
    }

    /// Films and series. Seasons and episodes have no page of their own.
    var size: Int? {
        guard films != nil || series != nil else { return count }
        return (films ?? 0) + (series ?? 0)
    }

    /// Where its titles have an order that says which is better, their places count.
    var isRanked: Bool {
        let words = ListWords.plain(name)
        return words.contains { ["top", "best", "greatest", "ranked", "ranking", "rated"].contains($0) }
    }

    /// Ratings by the site for anime only make sense there.
    var isAnime: Bool { ListWords.plain([name, about ?? ""].joined(separator: " ")).contains("anime") }
}

extension TitleList {
    /// - Parameter address: of its page there.
    init(owner: String, slug: String) {
        let name = slug.split(separator: "-").joined(separator: " ")
        self.init(path: "lists/\(owner)/\(slug)", name: name.prefix(1).uppercased() + name.dropFirst(), owner: owner)
    }

    /// `nil` for one that nobody else can see, or that nobody could open.
    init?(_ entry: [String: Any]) {
        guard let id = Loose.whole(entry["id"]), id > 0, let name = Loose.text(entry["name"]), entry["private"] as? Bool != true else { return nil }
        path = "lists/\(id)"
        self.name = name
        (owner, about) = (Loose.text(entry["user_name"]), Loose.text(entry["description"]))
        (films, series, count, likes) = (Loose.count(entry["movies"]), Loose.count(entry["shows"]), Loose.count(entry["items"]), Loose.count(entry["likes"]))
        // One that has only films isn't always counted by kind.
        switch Loose.text(entry["mediatype"])?.lowercased() {
        case "movie": (films, series) = (films ?? count, 0)
        case "show": (films, series) = (0, series ?? count)
        default: break
        }
        let found = Loose.pictures(entry["poster"])
        posters = found.isEmpty ? nil : Array(found.prefix(3))
    }

    /// `nil` when it isn't an answer with lists.
    static func read(_ answer: Data) -> [TitleList]? {
        guard let entries = try? JSONSerialization.jsonObject(with: answer) as? [Any] else { return nil }
        return entries.compactMap { ($0 as? [String: Any]).flatMap(TitleList.init) }.filter { $0.size != 0 }
    }

    static func readOne(_ answer: Data) -> TitleList? {
        let found = try? JSONSerialization.jsonObject(with: answer)
        return ((found as? [Any])?.first ?? found).flatMap { $0 as? [String: Any] }.flatMap(TitleList.init)
    }

    /// The ones whose name fits best first, and among those the ones that most people like. Of two that are the same, the one that more like.
    static func sorted(_ lists: [TitleList], for words: String) -> [TitleList] {
        let liked = lists.enumerated().sorted { ($1.element.likes ?? 0, $0.offset) < ($0.element.likes ?? 0, $1.offset) }.map(\.element)
        return once(liked).enumerated().map { (fit: ListWords.fit($1.name, words).rawValue, place: $0, list: $1) }
            .sorted { ($1.fit, $0.place) < ($0.fit, $1.place) }.map(\.list)
    }

    /// Without those that came before under the same name and with as many titles.
    static func once(_ lists: [TitleList]) -> [TitleList] {
        var seen: Set<String> = []
        return lists.filter { seen.insert($0.path).inserted && seen.insert("\(FilmName.plain($0.name))\n\($0.size ?? -1)").inserted }
    }
}

/// A film or series in a list.
struct ListedTitle: Equatable, Identifiable, Sendable {
    /// IMDb's number. Nothing here can open a title without one.
    var id: String
    var type: String
    var name: String
    var year: Int?
    var picture: URL?
    /// What it has from each site.
    var ratings: [Rater: Double] = [:]
    /// How many people or critics that comes from, where it is said.
    var votes: [Rater: Int] = [:]

    var poster: Poster {
        Poster(id: id, type: type, name: name, poster: TitlePictures.usual("poster", id) ?? picture, shape: .poster, release: year.map { String($0) })
    }
}

extension ListedTitle {
    init?(_ entry: [String: Any]) {
        let ids = entry["ids"] as? [String: Any]
        guard let id = Loose.text(entry["imdb_id"]) ?? Loose.text(ids?["imdb"]), Wikidata.isTitle(id), let name = Loose.text(entry["title"]) else { return nil }
        switch Loose.text(entry["mediatype"])?.lowercased() {
        case nil, "movie": type = "movie"
        case "show": type = "series"
        default: return nil
        }
        (self.id, self.name, year) = (id, name, Loose.whole(entry["release_year"]).flatMap { $0 > 1800 ? $0 : nil })
        picture = Loose.pictures(entry["poster"]).first
        let all = Self.ratings(entry)
        (ratings, votes) = (all.mapValues(\.value), all.compactMapValues(\.votes))
    }

    static func ratings(_ entry: [String: Any]) -> [Rater: (value: Double, votes: Int?)] {
        var all: [Rater: (value: Double, votes: Int?)] = [:]
        for case let rating as [String: Any] in entry["ratings"] as? [Any] ?? [] {
            guard let source = Loose.text(rating["source"])?.lowercased(), let rater = source == "mdblist" ? .together : Rater.allCases.first(where: { $0.source == source }) else { continue }
            if let value = Loose.number(rating["value"]), value > 0, value <= rater.top { all[rater] = (value, Loose.count(rating["votes"])) }
        }
        if all[.together] == nil, let score = Loose.number(entry["score"]), 1...100 ~= score { all[.together] = (score, nil) }
        return all
    }

    struct Page: Equatable, Sendable {
        var titles: [ListedTitle]
        /// Leads to the next ones. `nil` at the end.
        var next: String?
    }

    /// `nil` when it isn't an answer with titles.
    static func read(_ answer: Data) -> Page? {
        let found = try? JSONSerialization.jsonObject(with: answer)
        if let entries = found as? [Any] { return Page(titles: read(entries)) }
        guard let parts = found as? [String: Any], parts["movies"] is [Any] || parts["shows"] is [Any] else { return nil }
        let pages = parts["pagination"] as? [String: Any]
        let next = pages?["has_more"] as? Bool == false ? nil : Loose.text(pages?["next_cursor"]) ?? Loose.text(parts["next_cursor"])
        return Page(titles: ["movies", "shows"].flatMap { read(parts[$0] as? [Any] ?? []) }, next: next)
    }

    private static func read(_ entries: [Any]) -> [ListedTitle] { entries.compactMap { ($0 as? [String: Any]).flatMap(ListedTitle.init) } }
}

/// How the titles of a list are put into order.
enum ListOrder: Hashable, Sendable {
    /// As whoever made it has them.
    case own
    case rated(Rater)
    case newest, longest, name

    static func all(isAnime: Bool) -> [ListOrder] {
        let raters: [Rater] = [.imdb, .metacritic, .tomatoes, .audience, .letterboxd, .ebert] + (isAnime ? [.anime] : [])
        return [.own] + raters.map(ListOrder.rated) + [.newest, .longest, .name]
    }

    /// MDBList's word for it. There "asc" brings the highest, the newest and the longest first.
    var sort: String? {
        switch self {
        case .own: nil
        case .rated(let rater): rater.listOrder
        case .newest: "released"
        case .longest: "runtime"
        case .name: "title"
        }
    }

    var label: String {
        switch self {
        case .own: tr("The list’s order")
        case .rated(let rater): rater.name
        case .newest: tr("Newest first")
        case .longest: tr("Longest first")
        case .name: tr("By name")
        }
    }

    /// What stands under a poster in this order.
    func note(_ title: ListedTitle) -> String? {
        switch self {
        case .rated(let rater): title.ratings[rater].map(rater.text)
        case .newest: title.year.map { String($0) }
        case .own, .longest, .name: nil
        }
    }
}

/// Reads what others wrote as they like: a number can be a text there, and anything can be missing.
private enum Loose {
    static func number(_ value: Any?) -> Double? {
        let number = (value as? NSNumber)?.doubleValue ?? (value as? String).flatMap { Double($0.trimmingCharacters(in: .whitespaces)) }
        return number.flatMap { $0.isFinite ? $0 : nil }
    }

    static func whole(_ value: Any?) -> Int? { number(value).flatMap { Int(exactly: $0.rounded()) } }
    static func count(_ value: Any?) -> Int? { whole(value).flatMap { $0 >= 0 ? $0 : nil } }

    static func text(_ value: Any?) -> String? {
        let text = (value as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        return text?.isEmpty == false ? text : nil
    }

    /// One address or several, by themselves or each inside something.
    static func pictures(_ value: Any?) -> [URL] {
        if let list = value as? [Any] { return list.flatMap(pictures) }
        if let entry = value as? [String: Any] { return pictures(entry["poster"] ?? entry["url"]) }
        return text(value).flatMap { $0.hasPrefix("/") ? URL(string: "https://image.tmdb.org/t/p/w342\($0)") : URL(string: $0) }
            .flatMap { $0.scheme == "https" ? [$0] : nil } ?? []
    }
}
