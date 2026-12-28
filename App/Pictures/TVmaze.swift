import Foundation

/// TVmaze's open list of series, asked for pictures of them and of their episodes. It only gets the number of a series, and what
/// it says stays on this device for some days.
actor TVmaze {
    static let shared = TVmaze(folder: .appCaches, fetch: PublicList.live)

    /// One of its episodes. It counts some series in another way than the add-ons, such as One Piece by year.
    struct Listed: Codable, Equatable, Sendable {
        var name: String
        var season: Int?
        var number: Int?
        /// In seconds since 1970.
        var aired: Double?
        var picture: URL?
    }

    /// A series as it has it.
    struct Show: Codable, Equatable, Sendable {
        /// 0 for one that it doesn't have.
        var number: Int
        var poster: URL?
    }

    struct Answer: Sendable { var picture: URL? }

    private static let day: TimeInterval = 24 * 60 * 60
    /// It answers twenty questions in ten seconds. A page of search results can have more series without a poster.
    private static let pause: TimeInterval = 0.6
    private let shows: KeptAnswers<Show>
    private let episodes: KeptAnswers<[Listed]>
    /// Says which series on IMDb the sites for anime mean.
    private let anime: AnimeIndex
    private let now: @Sendable () -> Date
    private var restsUntil: Date?
    /// When it was last asked for a poster, by the clock that nobody sets.
    private var lastPoster: TimeInterval = 0

    init(folder: URL, fetch: @escaping PublicList.Fetch, anime: AnimeIndex = .shared, now: @escaping @Sendable () -> Date = { Date() }) {
        shows = KeptAnswers(file: folder.appending(path: "TVmazeShows.json"), limit: 1000, fetch: fetch, now: now, read: Self.readShow,
                            absent: Show(number: 0)) { ($0.number == 0 ? 3 : $0.poster == nil ? 14 : 60) * Self.day }
        // A series can have a thousand episodes, so fewer of these are kept. Pictures of new ones come after some days.
        episodes = KeptAnswers(file: folder.appending(path: "TVmazeEpisodes.json"), limit: 60, fetch: fetch, now: now, read: Self.readEpisodes,
                               absent: []) { _ in 2 * Self.day }
        (self.anime, self.now) = (anime, now)
    }

    /// `nil` when it couldn't be asked. Its picture is `nil` when the list has none, or none that is surely of this episode.
    func picture(of wanted: WantedStill) async -> Answer? {
        switch await series(wanted.id) {
        case .unreached: return nil
        case .unknown: return Answer()
        case .known(let number): return await list(number).map { Answer(picture: Self.match(wanted, in: $0)?.picture) }
        }
    }

    /// `nil` when it couldn't be asked. Its picture is `nil` when the list has none.
    /// - Parameter title: the id of a series.
    func poster(of title: String) async -> Answer? {
        let number: String
        switch await series(title) {
        case .unreached: return nil
        case .unknown: return Answer()
        case .known(let found): number = found
        }
        if await shows.known(number) == nil {
            // One after the other, and not for what was scrolled away meanwhile.
            while Self.clock - lastPoster < Self.pause {
                do { try await Task.sleep(for: .seconds(Self.pause - (Self.clock - lastPoster))) } catch { return nil }
            }
            lastPoster = Self.clock
        }
        return await show(number).map { Answer(picture: $0.poster) }
    }

    private static var clock: TimeInterval { ProcessInfo.processInfo.systemUptime }

    /// IMDb's number of a series, which is the one the list knows.
    private enum Series { case known(String), unknown, unreached }

    private func series(_ id: String) async -> Series {
        guard let number = AnimeNumber(id) else { return .unknown }
        if number.site == .imdb { return .known(number.number) }
        guard number.site.isForAnime else { return .unknown }
        guard let entries = await anime.entries(for: id, genres: []) else { return .unreached }
        return entries.lazy.compactMap(\.imdb).first.map(Series.known) ?? .unknown
    }

    private func show(_ series: String) async -> Show? {
        // Each episode of a series asks. While the list can't be reached, they don't all wait for it one after the other.
        if let restsUntil, restsUntil.timeIntervalSince(now()) > 0 { return nil }
        if let show = await shows.value(series, at: URL(string: "https://api.tvmaze.com/lookup/shows?imdb=\(series)")!) { return show }
        rest()
        return nil
    }

    private func list(_ series: String) async -> [Listed]? {
        guard let show = await show(series) else { return nil }
        if show.number == 0 { return [] }
        if let all = await episodes.value(String(show.number), at: URL(string: "https://api.tvmaze.com/shows/\(show.number)/episodes?specials=1")!) { return all }
        rest()
        return nil
    }

    private func rest() { if !Task.isCancelled { restsUntil = now().addingTimeInterval(20) } }

    static func readShow(_ answer: Data) -> Show? {
        guard let entry = try? JSONSerialization.jsonObject(with: answer) as? [String: Any], let number = entry["id"] as? Int else { return nil }
        return Show(number: number, poster: picture(entry))
    }

    /// The small one is 250 points wide, less than a card on an iPad.
    private static func picture(_ entry: [String: Any]) -> URL? {
        let images = entry["image"] as? [String: Any]
        return ((images?["original"] ?? images?["medium"]) as? String).flatMap(URL.init(address:))
    }

    static func readEpisodes(_ answer: Data) -> [Listed]? {
        guard let list = try? JSONSerialization.jsonObject(with: answer) as? [[String: Any]] else { return nil }
        return list.map { entry in
            Listed(name: entry["name"] as? String ?? "", season: entry["season"] as? Int, number: entry["number"] as? Int,
                   aired: (entry["airstamp"] as? String).flatMap { try? Date($0, strategy: .iso8601) }?.timeIntervalSince1970,
                   picture: picture(entry))
        }
    }

    // MARK: Which one it is

    /// A wrong picture is worse than none, so the number alone isn't enough: the name or the day has to agree too.
    static func match(_ wanted: WantedStill, in all: [Listed]) -> Listed? {
        let hasNumber = { (it: Listed) in it.season != nil && it.season == wanted.season && it.number == wanted.episode }
        let apart = { (it: Listed) -> TimeInterval? in
            guard let released = wanted.released, let aired = it.aired else { return nil }
            return abs(released.timeIntervalSince1970 - aired)
        }
        // Lists disagree by a day or so, because of time zones and showings after midnight.
        let isNear = { (it: Listed) in apart(it).map { $0 < 2.1 * day } ?? false }
        let name = plain(wanted.name)
        if !name.isEmpty, !isOnlyNumber(name) {
            let named = all.filter { plain($0.name) == name }
            if let one = named.first(where: hasNumber) { return one }
            let near = named.filter(isNear)
            if near.count == 1 { return near[0] }
            if named.count > 1 { return nil }
            // Months apart it is another season's episode of the same name. Within a season the add-on's day can be made up.
            if let one = named.first, one.season == wanted.season || apart(one).map({ $0 < 90 * day }) ?? true { return one }
        }
        // A special has no number in the list, and comes out on the day of any episode.
        guard wanted.season != 0 else { return nil }
        let near = all.filter { $0.number != nil && isNear($0) }
        // "Episode 3" isn't the second, even if the lists are a week apart.
        if near.count == 1 { return hasNumber(near[0]) || !isOnlyNumber(name) ? near[0] : nil }
        // More came out that day. With names in two languages nothing says which is which, unless neither has a name.
        return near.first { hasNumber($0) && (name.isEmpty || isOnlyNumber(name)) && isOnlyNumber(plain($0.name)) }
    }

    /// Without accents, capitals and signs. "Part 2" and "(2)" are the same.
    private static func plain(_ name: String) -> String {
        name.folding(options: [.diacriticInsensitive, .caseInsensitive, .widthInsensitive], locale: Locale(identifier: "en"))
            .split { !$0.isLetter && !$0.isNumber }.filter { $0 != "part" && $0 != "the" }.joined()
    }

    /// "Episode 5", which every season has.
    private static func isOnlyNumber(_ plain: String) -> Bool {
        let rest = plain.hasPrefix("episode") ? plain.dropFirst(7) : plain[...]
        return rest.allSatisfy(\.isNumber)
    }
}
