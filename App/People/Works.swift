import Foundation

/// A film or series as Wikidata knows it.
struct Work: Codable, Hashable, Sendable {
    enum Job: String, Codable { case played, directed, created }

    /// IMDb's number.
    var id: String
    /// "movie" or "series", as the add-ons say.
    var type: String
    var name: String
    /// When it first came out, as "1999-03-31".
    var day: String?
    /// `nil` where nobody in particular is meant.
    var job: Job?
    /// In how many languages Wikipedia writes about it. Nothing else there says how well known it is.
    var fame = 0

    var year: String? { day.map { String($0.prefix(4)) } }

    var poster: Poster {
        // Where Cinemeta, which every account has, keeps the posters of whatever IMDb numbers.
        Poster(id: id, type: type, name: name, poster: URL(string: "https://images.metahub.space/poster/medium/\(id)/img"), shape: .poster, release: year)
    }

    static func read(_ answer: Data) -> [Work]? { Wikidata.rows(answer)?.compactMap(Work.init) }

    init?(_ row: [String: String]) {
        guard let id = row["imdb"], Wikidata.isTitle(id), let name = row["called"] else { return nil }
        self.init(id: id, type: row["type"] ?? "movie", name: name, day: Wikidata.day(row["first"]), job: row["job"].flatMap(Job.init),
                  fame: row["fame"].flatMap { Int($0) } ?? 0)
    }

    init(id: String, type: String = "movie", name: String, day: String? = nil, job: Job? = nil, fame: Int = 0) {
        (self.id, self.type, self.name, self.day, self.job, self.fame) = (id, type, name, day, job, fame)
    }
}

/// What someone played in, directed and created.
actor Works {
    static let shared = Works(folder: .appCaches, fetch: PublicList.live)

    private static let day: TimeInterval = 24 * 60 * 60
    private let known: KeptAnswers<[Work]>

    init(folder: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        known = KeptAnswers(file: folder.appending(path: "Works.json"), limit: 80, fetch: fetch, now: now, read: Work.read) { ($0.isEmpty ? 2 : 14) * Self.day }
    }

    /// `nil` when nobody answered.
    func of(_ person: String) async -> [Work]? {
        guard let address = Self.address(person) else { return nil }
        return await known.value(person, at: address)
    }

    /// Of everything that is a film (Q11424) or a series (Q5398426) or a kind of one, which leaves out single episodes and games.
    /// P577 is when a film came out, P580 when a series began.
    static func address(_ person: String) -> URL? {
        guard let person = Wikidata.number(person) else { return nil }
        return Wikidata.address("""
            SELECT ?imdb ?type ?job (SAMPLE(?name) AS ?called) (MIN(?day) AS ?first) (MAX(?links) AS ?fame) WHERE { \
            { ?title wdt:P161|wdt:P725 wd:\(person). BIND("played" AS ?job) } UNION { ?title wdt:P57 wd:\(person). BIND("directed" AS ?job) } \
            UNION { ?title wdt:P170 wd:\(person). BIND("created" AS ?job) } \
            VALUES (?class ?type) { (wd:Q11424 "movie") (wd:Q5398426 "series") } \
            ?title wdt:P31/wdt:P279* ?class; wdt:P345 ?imdb; wikibase:sitelinks ?links; rdfs:label ?name. FILTER(LANG(?name) IN ("en","mul")) \
            OPTIONAL { ?title wdt:P577|wdt:P580 ?day } } GROUP BY ?imdb ?type ?job ORDER BY DESC(?fame) LIMIT 300
            """)
    }
}

/// The rows of a person's page.
struct WorkRows: Equatable {
    struct Row: Identifiable, Equatable {
        var name: String
        var posters: [Poster]

        var id: String { name }
    }

    private(set) var rows: [Row] = []

    private static let mostKnown = 12
    /// With fewer in all, the best known ones would be the same again.
    private static let worthChoosing = 8

    /// - Parameter today: as "2026-12-26". Nobody can watch what isn't out by then.
    init(_ works: [Work], today: String) {
        let works = works.filter { $0.day.map { $0 <= today } ?? true }
        func add(_ name: String, _ works: [Work]) {
            var seen: Set<String> = []
            let posters = works.filter { seen.insert($0.id).inserted }.map(\.poster)
            if !posters.isEmpty { rows.append(Row(name: name, posters: posters)) }
        }
        func newest(_ job: Work.Job, _ type: String? = nil) -> [Work] {
            works.filter { $0.job == job && (type == nil || $0.type == type) }.sorted { ($0.day ?? "", $0.fame) > ($1.day ?? "", $1.fame) }
        }
        let known = works.sorted { ($0.fame, $1.id) > ($1.fame, $0.id) }
        if Set(works.map(\.id)).count >= Self.worthChoosing {
            var ids: Set<String> = []
            add("Best known for", Array(known.filter { ids.insert($0.id).inserted }.prefix(Self.mostKnown)))
        }
        add("Films", newest(.played, "movie"))
        add("Series", newest(.played, "series"))
        add("Directed", newest(.directed))
        add("Created", newest(.created))
    }
}
