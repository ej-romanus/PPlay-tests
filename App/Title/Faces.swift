import Foundation

/// Who plays in a title and who made it, with their pictures, from Wikidata, which anyone may ask. It only gets the title's number
/// on IMDb, and what it says stays on this device for some weeks.
actor Faces {
    static let shared = Faces(folder: .appCaches, fetch: PublicList.live)

    private static let day: TimeInterval = 24 * 60 * 60
    /// The pictures by the names, written plainly.
    private let known: KeptAnswers<[String: URL]>

    init(folder: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        // Pictures of a new title come after some days.
        known = KeptAnswers(file: folder.appending(path: "Faces.json"), limit: 400, fetch: fetch, now: now, read: Self.read) { ($0.isEmpty ? 5 : 45) * Self.day }
    }

    /// Those that have a picture among these names. A list of its own has none for a title that IMDb doesn't number.
    func pictures(of names: [String], in title: String) async -> [String: URL] {
        guard !names.isEmpty, let address = Self.address(title), let all = await known.value(title, at: address) else { return [:] }
        return Dictionary(names.compactMap { name in all[Self.plain(name)].map { (name, $0) } }, uniquingKeysWith: { first, _ in first })
    }

    /// `nil` for a title without a number of IMDb's.
    static func address(_ title: String) -> URL? {
        guard title.wholeMatch(of: #/tt[0-9]{1,12}/#) != nil else { return nil }
        let question = """
            SELECT ?name ?picture WHERE { ?title wdt:P345 "\(title)"; (wdt:P161|wdt:P57) ?person. \
            ?person wdt:P18 ?picture; rdfs:label ?name. FILTER(LANG(?name) IN ("en","mul")) } LIMIT 200
            """
        var address = URLComponents(string: "https://query.wikidata.org/sparql")
        address?.queryItems = [URLQueryItem(name: "format", value: "json"), URLQueryItem(name: "query", value: question)]
        return address?.url
    }

    static func read(_ answer: Data) -> [String: URL]? {
        struct Answer: Decodable {
            struct Results: Decodable { var bindings: [Line] }
            struct Line: Decodable { var name, picture: Word }
            struct Word: Decodable { var value: String }

            var results: Results
        }
        guard let lines = try? JSONDecoder().decode(Answer.self, from: answer).results.bindings else { return nil }
        return Dictionary(lines.compactMap { line in small(line.picture.value).map { (plain(line.name.value), $0) } }, uniquingKeysWith: { first, _ in first })
    }

    /// The originals can be of any size. This one is made there already, because it is one of the usual widths.
    static func small(_ picture: String) -> URL? {
        guard var parts = URL(address: picture).flatMap({ URLComponents(url: $0, resolvingAgainstBaseURL: false) }), parts.host == "commons.wikimedia.org" else { return nil }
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
