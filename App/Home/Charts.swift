import Foundation
import Observation

/// What is most popular in the viewer's country today, over all streaming services. The add-ons' popular lists are something else:
/// they are in an order of their own, are the same everywhere, and can leave out the week's biggest film.
///
/// It is JustWatch's daily chart, which counts what people there choose to watch, put on their list or mark as seen, as no service tells
/// how much each title is watched. Their address has no public description, so it can stop answering. Then Home shows the add-on's list
/// under its own name and without numbers.
@MainActor @Observable
final class Charts {
    struct Entry: Codable, Equatable, Sendable {
        var rank: Int
        var id, name: String
        var year: Int?
    }

    struct Chart: Codable, Equatable, Sendable {
        /// Such as "GB".
        var country: String
        var asked: Date
        var films, series: [Entry]
    }

    typealias Post = @Sendable (URL, Data) async throws -> (status: Int, answer: Data)

    enum Span: String { case day = "DAILY", week = "WEEKLY" }

    /// The ten of today.
    static let shared = Charts(file: folder.appending(path: "Charts.json"))
    /// More titles, and those of the whole week. They are only asked for by whoever shows them.
    static let week = Charts(file: folder.appending(path: "Charts of the week.json"), span: .week, count: 40)

    private static var folder: URL {
        #if DEBUG
        if CoreNetwork.isDemo { return CoreNetwork.demoFolder }
        #endif
        return .appCaches
    }

    nonisolated static let address = URL(string: "https://apis.justwatch.com/graphql")!
    private nonisolated static let hour: TimeInterval = 60 * 60
    /// It is new once a day, at a time that nobody promises. After two days it says nothing about today.
    nonisolated static let isFresh = 3 * hour, lasts = 48 * hour
    /// So many have to be there.
    nonisolated static let least = 8

    private(set) var chart: Chart?
    /// Nothing is known yet, and it may come in a moment.
    private(set) var isWaiting: Bool

    @ObservationIgnored private let file: URL
    @ObservationIgnored private let span: Span
    @ObservationIgnored private let count: Int
    @ObservationIgnored private let country: () -> String?
    @ObservationIgnored private let post: Post
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private let patience: Duration
    @ObservationIgnored private var asking: Task<Void, Never>?
    @ObservationIgnored private var restsUntil: Date?

    init(file: URL, span: Span = .day, count: Int = 10, country: @escaping () -> String? = { Locale.current.region?.identifier }, post: @escaping Post = PublicList.post,
         now: @escaping () -> Date = { Date() }, patience: Duration = .seconds(4)) {
        (self.file, self.span, self.count) = (file, span, count)
        (self.country, self.post, self.now, self.patience) = (country, post, now, patience)
        let saved = (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode(Chart.self, from: $0) }
        let place = country(), known = saved.flatMap { $0.country == place && Self.age($0, at: now()) < Self.lasts ? $0 : nil }
        (chart, isWaiting) = (known, known == nil && place != nil)
    }

    /// `nil` as long as there is no chart.
    func top(_ kind: HomeKind) -> [Entry]? { chart.map { kind == .films ? $0.films : $0.series }.flatMap { $0.isEmpty ? nil : $0 } }

    func rank(of id: String, type: String) -> Int? { HomeKind(rawValue: type).flatMap(top)?.first { $0.id == id }?.rank }

    /// The country's name in the viewer's language.
    var place: String? { chart.flatMap { Locale.current.localizedString(forRegionCode: $0.country) } }

    /// Asks for the newest chart if this one isn't new any more.
    /// - Parameter again: the viewer wants everything new.
    func look(again: Bool = false) async {
        guard let country = country() else {
            (chart, isWaiting) = (nil, false)
            return
        }
        if let chart, chart.country != country || Self.age(chart, at: now()) > Self.lasts { self.chart = nil }
        if let chart, Self.age(chart, at: now()) < (again ? 60 : Self.isFresh) { return }
        if let asking { return await asking.value }
        if let restsUntil, restsUntil.timeIntervalSince(now()) > 0 { return isWaiting = false }
        let task = Task { await ask(country) }
        asking = task
        // Home doesn't keep a place free for it for long.
        let waiting = Task { [patience] in
            do { try await Task.sleep(for: patience) } catch { return }
            isWaiting = false
        }
        await task.value
        waiting.cancel()
        (asking, isWaiting) = (nil, false)
    }

    private func ask(_ country: String) async {
        guard let question = Self.question(country, span, count: count), let (status, answer) = try? await post(Self.address, question) else { return }
        guard status == 200, let (films, series) = Self.read(answer, count: count) else {
            restsUntil = now().addingTimeInterval(15 * 60)
            return
        }
        let chart = Chart(country: country, asked: now(), films: films, series: series)
        self.chart = chart
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(chart).write(to: file, options: .atomic)
    }

    /// Without end for one from the future, after the clock was put back.
    private nonisolated static func age(_ chart: Chart, at now: Date) -> TimeInterval {
        let age = now.timeIntervalSince(chart.asked)
        return age < 0 ? .infinity : age
    }

    // MARK: What is sent and what comes back

    /// Nothing but the country goes there.
    nonisolated static func question(_ country: String, _ span: Span = .day, count: Int = 10) -> Data? {
        func list(_ name: String, _ type: String) -> String {
            """
            \(name): streamingCharts(country: $country, first: \(count), filter: {objectType: \(type), category: \(span.rawValue)_POPULARITY_SAME_CONTENT_TYPE}) \
            { edges { streamingChartInfo { rank } node { content(country: $country, language: "en") { title originalReleaseYear externalIds { imdbId } } } } }
            """
        }
        struct Question: Encodable {
            var query: String
            var variables: [String: String]
        }
        let query = "query Charts($country: Country!) { \(list("films", "MOVIE")) \(list("series", "SHOW")) }"
        return try? JSONEncoder().encode(Question(query: query, variables: ["country": country]))
    }

    /// A list with too few titles comes back empty, and `nil` if both would. A title without a number from IMDb can't be opened, and
    /// leaves a gap.
    nonisolated static func read(_ answer: Data, count: Int = 10) -> (films: [Entry], series: [Entry])? {
        guard let data = (try? JSONDecoder().decode(Answer.self, from: answer))?.data else { return nil }
        let films = entries(data.films, count), series = entries(data.series, count)
        return films.isEmpty && series.isEmpty ? nil : (films, series)
    }

    private nonisolated static func entries(_ list: Answer.List?, _ count: Int) -> [Entry] {
        var seen: Set<String> = []
        let all = (list?.edges ?? []).compactMap { edge -> Entry? in
            guard let rank = edge.streamingChartInfo?.rank, 1...count ~= rank, let about = edge.node?.content, let name = about.title,
                  let id = about.externalIds?.imdbId, Wikidata.isTitle(id), seen.insert(id).inserted else { return nil }
            return Entry(rank: rank, id: id, name: name, year: about.originalReleaseYear)
        }
        return all.count < least ? [] : all.sorted { $0.rank < $1.rank }
    }

    private struct Answer: Decodable {
        struct List: Decodable { var edges: [Edge]? }
        struct Edge: Decodable {
            var streamingChartInfo: Info?
            var node: Node?
        }
        struct Info: Decodable { var rank: Int? }
        struct Node: Decodable { var content: Content? }
        struct Content: Decodable {
            var title: String?
            var originalReleaseYear: Int?
            var externalIds: Ids?
        }
        struct Ids: Decodable { var imdbId: String? }
        struct Lists: Decodable { var films, series: List? }
        var data: Lists?
    }
}

extension Poster {
    init(_ entry: Charts.Entry, _ kind: HomeKind) {
        self.init(id: entry.id, type: kind.rawValue, name: entry.name, poster: TitlePictures.usual("poster", entry.id), shape: .poster,
                  release: entry.year.map(String.init))
    }
}
