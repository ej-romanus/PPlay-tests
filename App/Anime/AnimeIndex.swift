import Foundation

/// What the id of a film or episode says by itself: which site counts this way, and the title's number there.
struct AnimeNumber: Hashable, Sendable {
    enum Site: String, Sendable {
        case imdb, tmdb, kitsu, mal, anilist, anidb

        /// It lists hardly anything else.
        var isForAnime: Bool { self != .imdb && self != .tmdb }
    }

    var site: Site
    var number: String
    /// Sites for anime have a number for each season, so their ids don't tell it.
    var season: Int?

    /// Takes "tt2560140:3:5", "tt5311514", "kitsu:7442:5" and "tmdb:1429:3:5". Other ids can say more about the viewer than
    /// about the title, so they are nothing here.
    init?(_ id: String) {
        var parts = id.split(separator: ":", omittingEmptySubsequences: false)
        if let first = parts.first, first.hasPrefix("tt") {
            (site, number) = (.imdb, String(first))
            guard Self.isNumber(first.dropFirst(2)) else { return nil }
            parts.removeFirst()
        } else {
            guard parts.count > 1, let site = Site(rawValue: String(parts[0])), site != .imdb, Self.isNumber(parts[1]) else { return nil }
            (self.site, number) = (site, String(parts[1]))
            parts.removeFirst(2)
        }
        if !site.isForAnime, parts.count == 2 { season = Int(parts[0]) }
    }

    private static func isNumber(_ text: Substring) -> Bool { 1...12 ~= text.count && text.allSatisfy { $0.isASCII && $0.isNumber } }

    /// The same for every episode of a title.
    var key: String { "\(site.rawValue):\(number)" }
}

/// One season or film, as sites for anime count them.
struct AnimeEntry: Codable, Equatable, Sendable {
    var anilist: Int?
    var mal: Int?
    var kitsu: Int?
    var imdb: String?
    /// "TV", "MOVIE", "OVA", "ONA" or "SPECIAL".
    var media: String?
    /// Its season on TheTVDB, which IMDb mostly counts like. `nil` for a film, and for a series in one long run.
    var season: Int?
}

/// Tells whether a title is anime, and what the sites for anime call it. The numbers come from arm.haglund.dev, an open list,
/// and stay on this device for a week.
actor AnimeIndex {
    static let shared = AnimeIndex(file: .appCaches.appending(path: "AnimeIndex.json"), fetch: PublicList.live)

    private static let week: TimeInterval = 7 * 24 * 60 * 60
    private let answers: KeptAnswers<[AnimeEntry]>

    init(file: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        answers = KeptAnswers(file: file, limit: 1000, fetch: fetch, now: now, read: Self.read) { _ in Self.week }
    }

    /// Also without a connection, once the title was asked about.
    /// - Parameters:
    ///   - video: the id of a film or episode.
    ///   - genres: the title's own. Without them, nothing is asked about ids that say nothing by themselves, and "no" can also
    ///     mean that it isn't known.
    func isAnime(video: String, genres: [String]) async -> Bool {
        guard let number = AnimeNumber(video) else { return false }
        if number.site.isForAnime { return true }
        return await entries(for: video, genres: genres).map { !$0.isEmpty } ?? false
    }

    /// Every season and film that shares the title's number. Empty for what isn't anime, `nil` when that isn't known.
    func entries(for video: String, genres: [String]) async -> [AnimeEntry]? {
        guard let number = AnimeNumber(video) else { return [] }
        // The list needn't hear of every film that someone opens.
        if !number.site.isForAnime {
            if genres.isEmpty { return await answers.known(number.key) }
            if !Self.isDrawn(genres) { return [] }
        }
        guard let address = Self.address(number) else { return nil }
        return await answers.value(number.key, at: address)
    }

    private static func isDrawn(_ genres: [String]) -> Bool {
        genres.contains { ["animation", "anime", "animated"].contains($0.lowercased()) }
    }

    private static func address(_ number: AnimeNumber) -> URL? {
        let query = switch number.site {
        case .imdb: "imdb?id=\(number.number)"
        case .tmdb: "themoviedb?id=\(number.number)"
        case .mal: "ids?source=myanimelist&id=\(number.number)"
        case .kitsu, .anilist, .anidb: "ids?source=\(number.site.rawValue)&id=\(number.number)"
        }
        return URL(string: "https://arm.haglund.dev/api/v2/\(query)&include=anilist,myanimelist,kitsu,imdb,media,thetvdb-season")
    }

    /// A list, one entry, or `null` for a title that isn't there.
    static func read(_ answer: Data) -> [AnimeEntry]? {
        guard let json = try? JSONSerialization.jsonObject(with: answer, options: .fragmentsAllowed) else { return nil }
        if json is NSNull { return [] }
        guard let list = json as? [Any] ?? (json as? [String: Any]).map({ [$0] }) else { return nil }
        return list.compactMap { $0 as? [String: Any] }.map { entry in
            AnimeEntry(anilist: entry["anilist"] as? Int, mal: entry["myanimelist"] as? Int, kitsu: entry["kitsu"] as? Int,
                       imdb: entry["imdb"] as? String, media: (entry["media"] as? String)?.uppercased(),
                       season: (entry["thetvdb-season"] as? Int).flatMap { $0 > 0 ? $0 : nil })
        }
    }
}
