import Foundation

/// TVmaze's open list of series, asked for pictures of episodes. It only gets the number of a series, and what it says stays on
/// this device for some days.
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

    struct Answer: Sendable { var picture: URL? }

    private static let day: TimeInterval = 24 * 60 * 60
    /// Its number of a series. 0 for one it doesn't have.
    private let shows: KeptAnswers<Int>
    private let episodes: KeptAnswers<[Listed]>
    private let now: @Sendable () -> Date
    private var restsUntil: Date?

    init(folder: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        shows = KeptAnswers(file: folder.appending(path: "TVmazeShows.json"), limit: 1000, fetch: fetch, now: now, read: Self.readShow,
                            absent: 0) { ($0 == 0 ? 3 : 60) * Self.day }
        // A series can have a thousand episodes, so fewer of these are kept. Pictures of new ones come after some days.
        episodes = KeptAnswers(file: folder.appending(path: "TVmazeEpisodes.json"), limit: 60, fetch: fetch, now: now, read: Self.readEpisodes,
                               absent: []) { _ in 2 * Self.day }
        self.now = now
    }

    /// `nil` when it couldn't be asked. Its picture is `nil` when the list has none, or none that is surely of this episode.
    func picture(of wanted: WantedStill) async -> Answer? {
        guard let number = AnimeNumber(wanted.id), number.site == .imdb else { return Answer() }
        guard let all = await list(number.number) else { return nil }
        return Answer(picture: Self.match(wanted, in: all)?.picture)
    }

    private func list(_ series: String) async -> [Listed]? {
        // Each episode of a series asks. While the list can't be reached, they don't all wait for it one after the other.
        if let restsUntil, restsUntil.timeIntervalSince(now()) > 0 { return nil }
        if let show = await shows.value(series, at: URL(string: "https://api.tvmaze.com/lookup/shows?imdb=\(series)")!) {
            if show == 0 { return [] }
            if let all = await episodes.value(String(show), at: URL(string: "https://api.tvmaze.com/shows/\(show)/episodes?specials=1")!) { return all }
        }
        if !Task.isCancelled { restsUntil = now().addingTimeInterval(20) }
        return nil
    }

    static func readShow(_ answer: Data) -> Int? {
        (try? JSONSerialization.jsonObject(with: answer) as? [String: Any])?["id"] as? Int
    }

    static func readEpisodes(_ answer: Data) -> [Listed]? {
        guard let list = try? JSONSerialization.jsonObject(with: answer) as? [[String: Any]] else { return nil }
        return list.map { entry in
            let images = entry["image"] as? [String: Any]
            return Listed(name: entry["name"] as? String ?? "", season: entry["season"] as? Int, number: entry["number"] as? Int,
                          aired: (entry["airstamp"] as? String).flatMap { try? Date($0, strategy: .iso8601) }?.timeIntervalSince1970,
                          // The small one is 250 points wide, less than a card on an iPad.
                          picture: ((images?["original"] ?? images?["medium"]) as? String).flatMap(URL.init(address:)))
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
