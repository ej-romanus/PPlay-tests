import Foundation

/// What is known about a film or series for comparing it with others.
struct AlikeTitle: Codable, Equatable, Sendable {
    var id: String
    var type: String
    var name: String
    var poster: URL?
    var release: String?
    /// The day it came out, as "2025-03-08".
    var day: String?
    var genres: [String] = []
    /// Who directed and wrote it.
    var makers: [String] = []
    var cast: [String] = []
    /// Where it was made, or mostly.
    var country: String?
    var about: String?
    /// IMDb's, up to 10.
    var rating: Double?
    var minutes: Int?
    /// Such as "Won 6 Oscars. 177 wins & 299 nominations total".
    var awards: String?
    /// How many people watch it these days, as Trakt counts them.
    var trend: Int?
    /// Wide artwork, and its own lettering.
    var background: URL?
    var logo: URL?
}

extension AlikeTitle {
    /// The start of a description says what a film is about, and thousands of them are kept.
    private static let longestAbout = 200

    init(_ title: TitleRef, _ details: Title.Details) {
        self.init(id: title.id, type: title.type, name: details.name, release: details.release, genres: AlikeGenres.usual(details.genres),
                  makers: details.directors, cast: details.cast, about: details.description.map { String($0.prefix(Self.longestAbout)) })
    }

    init(_ poster: Poster) {
        self.init(id: poster.id, type: poster.type, name: poster.name, poster: poster.poster, release: poster.release, day: poster.day,
                  genres: AlikeGenres.usual(poster.genres))
    }

    /// The titles in an add-on's list, or the only one in its answer about a title. `nil` for what is neither.
    static func read(_ answer: Data) -> [AlikeTitle]? {
        guard let json = try? JSONSerialization.jsonObject(with: answer) as? [String: Any] else { return nil }
        if let list = json["metas"] as? [Any] { return list.compactMap { ($0 as? [String: Any]).flatMap(read) } }
        return (json["meta"] as? [String: Any]).map { [read($0)].compactMap { $0 } }
    }

    private static func read(_ entry: [String: Any]) -> AlikeTitle? {
        guard let id = entry["id"] as? String, let type = entry["type"] as? String, let name = entry["name"] as? String else { return nil }
        func address(_ key: String) -> URL? { (entry[key] as? String).flatMap { URL(address: $0) } }
        func names(_ key: String) -> [String] { (entry[key] as? [Any])?.compactMap { $0 as? String } ?? [] }
        return AlikeTitle(
            id: id, type: type, name: name, poster: address("poster"),
            release: entry["releaseInfo"] as? String, day: (entry["released"] as? String).map { String($0.prefix(10)) },
            genres: AlikeGenres.usual(names("genres")), makers: names("director") + names("writer").filter { !names("director").contains($0) },
            cast: names("cast"), country: (entry["country"] as? String)?.split(separator: ",").first.map { $0.trimmingCharacters(in: .whitespaces) },
            about: (entry["description"] as? String).map { String($0.prefix(longestAbout)) },
            rating: (entry["imdbRating"] as? String).flatMap(Double.init),
            minutes: (entry["runtime"] as? String).flatMap { $0.wholeMatch(of: #/(\d{1,4}) ?min.*/#) }.flatMap { Int($0.1) },
            awards: entry["awards"] as? String, trend: ((entry["popularities"] as? [String: Any])?["trakt"] as? NSNumber)?.intValue,
            background: address("background"), logo: address("logo"))
    }

    var asPoster: Poster {
        Poster(id: id, type: type, name: name, poster: poster, shape: .poster, release: release, day: day, genres: genres, background: background, logo: logo,
               hasOscar: hasWon(Callout.Prize.oscar.rawValue) ? true : nil)
    }

    var year: Int? { release.flatMap { Int($0.prefix(4)) } }
}

/// Add-ons write genres in ways of their own.
enum AlikeGenres {
    /// Those with a list of popular films, and one of series.
    static let listed: Set = ["Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy",
                              "History", "Horror", "Mystery", "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western"]

    /// Only series have these.
    static let listedForSeries: Set = ["Reality-TV", "Talk-Show", "Game-Show"]

    private static let others = [
        "science fiction": "Sci-Fi", "science-fiction": "Sci-Fi", "scifi": "Sci-Fi", "sci fi": "Sci-Fi", "sports": "Sport", "historical": "History",
        "biopic": "Biography", "animated": "Animation", "anime": "Animation", "romantic": "Romance", "kids": "Family", "children": "Family",
        "suspense": "Thriller", "musical": "Music",
    ]
    private static let byName = Dictionary(uniqueKeysWithValues: listed.map { ($0.lowercased(), $0) })

    /// "Science Fiction & Fantasy" becomes "Sci-Fi" and "Fantasy". What nobody knows stays as it is.
    static func usual(_ genres: [String]) -> [String] {
        var usual: [String] = []
        for part in genres.flatMap({ $0.split(whereSeparator: { "&/,".contains($0) }) }) {
            let name = part.trimmingCharacters(in: .whitespaces), small = name.lowercased()
            let genre = byName[small] ?? others[small] ?? name
            if !genre.isEmpty, !usual.contains(genre) { usual.append(genre) }
        }
        return usual
    }
}

/// Puts films in order of how much they are like another: what the same people love comes first, as `TasteTable` knows it, and then what
/// has the same rare genres, belongs to the same moods, or goes on with the same story.
///
/// Genres made it worse when `scripts/taste` measured what else someone likes, so `TasteOrder` does without them. But that is another
/// question: whoever loves "Knives Out" loves "Inception" too, and still wants to see a whodunit here. How good and how well known a title
/// is only decides between those that are equally close.
enum AlikeOrder {
    private static let forQuality = 0.0028, forFame = 0.01, forGenres = 0.18, forMoods = 0.18, forStory = 0.15, forYears = 0.05
    /// Two titles can begin with the same words and have nothing else to do with each other.
    private static let leastOfStory = 0.15
    /// The first ones are worth an evening, unless they go on with the same story.
    private static let front = 12, goodInFront = 55.0
    /// Below this, two titles have too little to do with each other. Where there are many that are closer, it takes more.
    private static let least = 0.25, share = 0.7
    /// So many are picked with care for some variety. Few look further.
    private static let varied = 40

    /// - Parameter today: as "2026-12-26". What isn't out by then is left out, as nobody can watch it.
    static func sorted(_ others: [AlikeTitle], like title: AlikeTitle, today: String, table: TasteTable = .shared) -> [AlikeTitle] {
        guard !title.genres.isEmpty || table.entry(title.id) != nil else { return [] }
        let order = TasteOrder(like: table.entry(title).place, table: table), saga = TasteOrder.saga(title.name), moods = table.moods[title.id] ?? []
        let all = others.filter { $0.id != title.id && $0.type == title.type && isOut($0, today) }.compactMap { other -> (scored: TasteOrder.Scored, fit: Double, isSame: Bool)? in
            let entry = table.entry(other)
            guard entry.quality >= TasteTable.worthIt else { return nil }
            let fit = order.fit(entry.place), isSame = fit >= leastOfStory && TasteOrder.saga(other.name) == saga
            var score = fit + forQuality * (entry.quality - 61) + forFame * entry.fame + forGenres * shared(title.genres, other.genres, table.genreWeights)
            if !moods.isEmpty, let own = table.moods[other.id] { score += forMoods * min(1, Double(moods.intersection(own).count) / Double(min(moods.count, 3))) }
            if isSame { score += forStory }
            if let year = title.year, let its = other.year { score -= forYears * min(1, Double(abs(year - its)) / 30) }
            return (TasteOrder.Scored(title: other, entry: entry, score: score), fit, isSame)
        }
        let close = all.map(\.fit).sorted(by: >).prefix(10).last ?? 0, same = Set(all.filter(\.isSame).map(\.scored.title.id))
        // Those that come out even stay in their order.
        let sorted = all.filter { $0.isSame || $0.fit >= max(least, close * share) }.map(\.scored).enumerated()
            .sorted { ($1.element.score, $0.offset) < ($0.element.score, $1.offset) }.map(\.element)
        let picked = TasteOrder.varied(sorted, varied, storiesApart: false)
        let first = picked.filter { $0.entry.quality >= goodInFront || same.contains($0.title.id) }.prefix(front).map(\.title.id), had = Set(first)
        let rest = picked.map(\.title.id).filter { !had.contains($0) }, places = Dictionary(sorted.map { ($0.title.id, $0.title) }, uniquingKeysWith: { one, _ in one })
        let shown = first + rest, isShown = Set(shown)
        return shown.compactMap { places[$0] } + sorted.map(\.title).filter { !isShown.contains($0.id) }
    }

    /// How much of their genres two titles share, from 0 to 1. The rare ones count more.
    static func shared(_ one: [String], _ other: [String], _ weights: [String: Double]) -> Double {
        func sum(_ genres: some Sequence<String>) -> Double { genres.reduce(0) { $0 + (weights[$1] ?? 1) } }
        let common = sum(one.filter(other.contains)), all = sum(one) + sum(other) - common
        return all > 0 ? common / all : 0
    }

    static func isOut(_ title: AlikeTitle, _ today: String) -> Bool {
        if let day = title.day, day.count == 10 { return day <= today }
        guard let year = title.year, let now = Int(today.prefix(4)) else { return true }
        return year <= now
    }
}

/// Finds films and series like another in the lists of popular ones, and among those of `TasteTable`.
actor AlikeLibrary {
    static let shared = AlikeLibrary(folder: PopularLists.folder, lists: .shared, table: .shared, fetch: PublicList.live)

    private static let hour: TimeInterval = 60 * 60
    private static let pages = 3
    /// More genres than any title has. Each is a list to ask for.
    private static let mostGenres = 5
    /// The viewer may have seen many of them.
    private static let most = 200

    private let lists: PopularLists
    private let titles: KeptAnswers<[AlikeTitle]>
    private let now: @Sendable () -> Date
    /// `nil` for tests that only want what the lists have.
    private let table: TasteTable?

    init(folder: URL, lists: PopularLists? = nil, table: TasteTable? = nil, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        (self.now, self.table) = (now, table)
        self.lists = lists ?? PopularLists(folder: folder, fetch: fetch, now: now)
        titles = KeptAnswers(file: folder.appending(path: "Titles.json"), limit: 200, fetch: fetch, now: now, read: { AlikeTitle.read($0) }) {
            $0.isEmpty ? Self.hour : 7 * 24 * Self.hour
        }
    }

    /// The most alike come first.
    /// - Parameter known: what to choose from when the lists don't answer.
    func titles(like title: AlikeTitle, orAmong known: [Poster]) async -> [Poster] {
        guard title.type == "movie" || title.type == "series" else { return [] }
        let title = await filledIn(title), found = await popular(in: title.genres, type: title.type)
        var own = title
        // The lists sometimes know a genre that the title itself doesn't mention.
        if let listed = found.first(where: { $0.id == title.id }) { own.genres = AlikeGenres.joined(own.genres, listed.genres) }
        let today = now().formatted(.iso8601.year().month().day())
        // The lists know more about a title, so theirs comes first.
        let all = AlikeTitle.once((found.isEmpty ? known.map(AlikeTitle.init) : found) + (table?.titles ?? []))
        let sorted = AlikeOrder.sorted(all, like: own, today: today)
        return sorted.prefix(Self.most).map(\.asPoster)
    }

    /// The same title with what the lists know of it, such as its prizes. As it was when they don't answer.
    func about(_ title: AlikeTitle) async -> AlikeTitle { await filledIn(title) }

    /// Other add-ons write genres and names in another language or leave them out, so the lists' own answer is asked for too.
    private func filledIn(_ title: AlikeTitle) async -> AlikeTitle {
        guard title.id.wholeMatch(of: #/tt[0-9]{1,12}/#) != nil,
              let address = URL(string: "https://v3-cinemeta.strem.io/meta/\(title.type)/\(title.id).json"),
              var usual = await titles.value(title.id, at: address)?.first, usual.id == title.id else { return title }
        usual.genres = usual.genres.isEmpty ? title.genres : AlikeGenres.joined(usual.genres, title.genres.filter(AlikeGenres.listed.contains))
        if usual.makers.isEmpty { usual.makers = title.makers }
        if usual.cast.isEmpty { usual.cast = title.cast }
        return usual
    }

    private func popular(in genres: [String], type: String) async -> [AlikeTitle] {
        let listed = type == "series" ? AlikeGenres.listed.union(AlikeGenres.listedForSeries) : AlikeGenres.listed
        let genres = genres.filter(listed.contains).prefix(Self.mostGenres)
        return await lists.titles(genres.flatMap { genre in (0..<Self.pages).map { PopularLists.Page(type: type, genre: genre, number: $0) } }) ?? []
    }
}
