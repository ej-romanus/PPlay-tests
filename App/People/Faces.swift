import Foundation

/// Someone who plays in a title or made it, as Wikidata knows them.
struct Person: Codable, Hashable, Sendable {
    /// Wikidata's number, "Q43416".
    var id: String
    var name: String
    var picture: URL?
    /// "Canadian actor (born 1964)"
    var about: String?
}

/// Who plays in a title and who made it, from Wikidata. What it says stays on this device for some weeks.
actor Faces {
    static let shared = Faces(folder: .appCaches, fetch: PublicList.live)

    private static let day: TimeInterval = 24 * 60 * 60
    /// By their names, written plainly.
    private let known: KeptAnswers<[String: Person]>

    init(folder: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        // Those of a new title come after some days.
        known = KeptAnswers(file: folder.appending(path: "People.json"), limit: 400, fetch: fetch, now: now, read: Self.read) { ($0.isEmpty ? 5 : 45) * Self.day }
    }

    /// Those it knows among these names. A list of its own has none for a title that IMDb doesn't number.
    func people(_ names: [String], in title: String) async -> [String: Person] {
        guard !names.isEmpty, let address = Self.address(title), let all = await known.value(title, at: address) else { return [:] }
        return Dictionary(names.compactMap { name in all[Self.plain(name)].map { (name, $0) } }, uniquingKeysWith: { first, _ in first })
    }

    /// Everyone of the titles that were asked about, those in the most of them first.
    func everyone() async -> [Person] {
        var counts: [String: Int] = [:], people: [Person] = []
        for person in await known.all().flatMap(\.values) {
            if counts[person.id] == nil { people.append(person) }
            counts[person.id, default: 0] += 1
        }
        // Equal ones would stand in another order each time.
        return people.sorted { (-(counts[$0.id] ?? 0), $0.id) < (-(counts[$1.id] ?? 0), $1.id) }
    }

    /// P345 is the number on IMDb, P161 who plays, P725 who lends their voice, P57 who directed, P170 who created, P18 a picture.
    /// `nil` for a title without a number of IMDb's.
    static func address(_ title: String) -> URL? {
        guard Wikidata.isTitle(title) else { return nil }
        return Wikidata.address("""
            SELECT ?person ?name ?picture ?about WHERE { ?title wdt:P345 "\(title)"; (wdt:P161|wdt:P725|wdt:P57|wdt:P170) ?person. \
            ?person rdfs:label ?name. FILTER(LANG(?name) IN ("en","mul")) OPTIONAL { ?person wdt:P18 ?picture } \
            OPTIONAL { ?person schema:description ?about. FILTER(LANG(?about) = "en") } } LIMIT 600
            """)
    }

    static func read(_ answer: Data) -> [String: Person]? {
        guard let rows = Wikidata.rows(answer) else { return nil }
        var found: [String: Person] = [:]
        for row in rows {
            guard let id = Wikidata.number(row["person"]), let name = row["name"] else { continue }
            let key = plain(name), picture = row["picture"].flatMap(small)
            // Someone with several pictures comes once for each of them.
            if found[key] == nil { found[key] = Person(id: id, name: name, picture: picture, about: row["about"]) }
            else if found[key]?.id == id, found[key]?.picture == nil { found[key]?.picture = picture }
        }
        return found
    }

    /// The originals can be of any size. This one is made there already, because it is one of the usual widths.
    static func small(_ picture: String) -> URL? {
        guard var parts = URL(address: picture).flatMap({ URLComponents(url: $0, resolvingAgainstBaseURL: false) }),
              parts.host == "commons.wikimedia.org" else { return nil }
        (parts.scheme, parts.queryItems) = ("https", [URLQueryItem(name: "width", value: "250")])
        return parts.url
    }

    /// Lists disagree about accents, capitals and dots.
    static func plain(_ name: String) -> String {
        name.folding(options: [.diacriticInsensitive, .caseInsensitive, .widthInsensitive], locale: Locale(identifier: "en")).filter { $0.isLetter || $0.isNumber }
    }

    /// "KR" for Keanu Reeves.
    static func initials(_ name: String) -> String {
        let words = name.split(separator: " ")
        return [words.first, words.count > 1 ? words.last : nil].compactMap { $0?.first.map(String.init) }.joined().uppercased()
    }
}
