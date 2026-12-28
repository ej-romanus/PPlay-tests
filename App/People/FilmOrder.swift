import SwiftUI

/// The films that belong together with one, in the order they came out.
actor FilmOrder {
    static let shared = FilmOrder(folder: .appCaches, fetch: PublicList.live)

    /// One of these groups, by Wikidata's number of it.
    struct Member: Codable, Equatable, Sendable {
        var group: String
        var work: Work
    }

    private static let day: TimeInterval = 24 * 60 * 60
    /// More than that is a whole world of films rather than a series to watch in order.
    static let most = 16
    private let known: KeptAnswers<[Member]>

    init(folder: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        known = KeptAnswers(file: folder.appending(path: "FilmOrder.json"), limit: 300, fetch: fetch, now: now, read: Self.read) { _ in 21 * Self.day }
    }

    /// With the film itself. Nothing for one that stands alone.
    func films(with title: String, today: String) async -> [Work] {
        guard let address = Self.address(title), let members = await known.value(title, at: address) else { return [] }
        return Self.order(members, with: title, today: today)
    }

    /// P179 is the series that something is a part of.
    static func address(_ title: String) -> URL? {
        guard Wikidata.isTitle(title) else { return nil }
        return Wikidata.address("""
            SELECT ?group ?imdb (SAMPLE(?name) AS ?called) (MIN(?day) AS ?first) WHERE { ?this wdt:P345 "\(title)"; wdt:P179 ?group. \
            ?film wdt:P179 ?group; wdt:P31/wdt:P279* wd:Q11424; wdt:P345 ?imdb; wdt:P577 ?day; rdfs:label ?name. \
            FILTER(LANG(?name) IN ("en","mul")) } GROUP BY ?group ?imdb LIMIT 300
            """)
    }

    static func read(_ answer: Data) -> [Member]? {
        Wikidata.rows(answer)?.compactMap { row in
            guard let group = Wikidata.number(row["group"]), let work = Work(row) else { return nil }
            return Member(group: group, work: work)
        }
    }

    /// A film can be in several groups, such as three films that are part of nine. The largest that can be watched in a row counts.
    static func order(_ members: [Member], with title: String, today: String) -> [Work] {
        let out = members.filter { $0.work.day.map { $0 <= today } ?? false }
        let groups = Dictionary(grouping: out, by: \.group).sorted { $0.key < $1.key }.map { $0.value.map(\.work) }
        let fitting = groups.filter { 2...most ~= $0.count && $0.contains { $0.id == title } }
        return (fitting.max { $0.count < $1.count } ?? []).sorted { ($0.day ?? "", $0.id) < ($1.day ?? "", $1.id) }
    }
}

/// The row of them on a film's page.
struct FilmOrderRow: View {
    let title: TitleRef
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var films: [Work] = []

    private struct Wish: Equatable {
        var id: String
        var isOffline: Bool
    }

    var body: some View {
        // Also there while it is empty, or nothing would ask.
        VStack(alignment: .leading, spacing: 0) {
            if !films.isEmpty {
                HomeSection(name: tr("The films in order")) {
                    ScrollViewReader { row in
                        Strip {
                            ForEach(films, id: \.id) { film in
                                // It would open the page it is on.
                                WorkCard(poster: film.poster, note: film.id == title.id ? tr("This one") : nil).allowsHitTesting(film.id != title.id).id(film.id)
                            }
                        }
                        .onAppear { if (films.firstIndex { $0.id == title.id } ?? 0) > 1 { row.scrollTo(title.id, anchor: .center) } }
                    }
                }
                .padding(.top, 30)
            }
        }
        .task(id: Wish(id: title.id, isOffline: core.isOffline)) {
            guard title.type == "movie", films.isEmpty else { return }
            let found = await FilmOrder.shared.films(with: title.id, today: Date().formatted(.iso8601.year().month().day()))
            if !found.isEmpty, !Task.isCancelled { withAnimation(Motion.page(reduced: reducesMotion)) { films = found } }
        }
    }
}
