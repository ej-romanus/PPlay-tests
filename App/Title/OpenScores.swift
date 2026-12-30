import Foundation

/// Metacritic's scores as Wikidata knows them. Anyone may ask that open list without a key. It has nearly every well-known
/// film and few series.
actor OpenScores {
    static let shared = OpenScores(file: .appCaches.appending(path: "OpenScores.json"), fetch: PublicList.live)

    private static let day: TimeInterval = 24 * 60 * 60
    private let answers: KeptAnswers<[Rating]>

    init(file: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        // One that isn't there yet can come soon after a premiere.
        answers = KeptAnswers(file: file, limit: 500, fetch: fetch, now: now, read: Self.read) { $0.isEmpty ? 2 * Self.day : 7 * Self.day }
    }

    /// - Parameter id: IMDb's, "tt0111161". Nothing else is ever asked about.
    func metacritic(_ id: String) async -> Rating? {
        guard Wikidata.isTitle(id), let address = Self.address(id) else { return nil }
        return await answers.value(id, at: address)?.first
    }

    /// P345 is the IMDb id, P444 a review's score, P447 who gave it, here Metacritic, and P585 when.
    private static func address(_ id: String) -> URL? {
        Wikidata.address("""
            SELECT ?score WHERE { ?title wdt:P345 "\(id)"; p:P444 ?review. ?review ps:P444 ?score; pq:P447 wd:Q150248. \
            MINUS { ?review wikibase:rank wikibase:DeprecatedRank } OPTIONAL { ?review pq:P585 ?date } } ORDER BY DESC(?date) LIMIT 5
            """)
    }

    /// The newest one that is written as "82/100". `nil` for what isn't an answer.
    static func read(_ answer: Data) -> [Rating]? {
        let scores = Wikidata.rows(answer)?.lazy.compactMap { row -> Rating? in
            let parts = row["score"]?.split(separator: "/").map { $0.trimmingCharacters(in: .whitespaces) } ?? []
            guard parts.count == 2, parts[1] == "100", let value = Int(parts[0]), 1...100 ~= value else { return nil }
            return Rating(site: .metacritic, value: "\(value)")
        }
        return scores.map { Array($0.prefix(1)) }
    }
}
