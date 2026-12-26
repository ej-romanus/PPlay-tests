import Foundation

/// What is known about a film for comparing it with others.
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
}

extension AlikeTitle {
    /// The start of a description says what a film is about, and thousands of them are kept.
    private static let longestAbout = 200

    init(_ title: TitleRef, _ details: Title.Details) {
        self.init(id: title.id, type: title.type, name: details.name, release: details.release, genres: AlikeGenres.usual(details.genres),
                  makers: details.directors, cast: details.cast, about: details.description.map { String($0.prefix(Self.longestAbout)) })
    }

    init(_ poster: Poster) {
        self.init(id: poster.id, type: poster.type, name: poster.name, poster: poster.poster, release: poster.release,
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
        func names(_ key: String) -> [String] { (entry[key] as? [Any])?.compactMap { $0 as? String } ?? [] }
        return AlikeTitle(
            id: id, type: type, name: name, poster: (entry["poster"] as? String).flatMap { URL(address: $0) },
            release: entry["releaseInfo"] as? String, day: (entry["released"] as? String).map { String($0.prefix(10)) },
            genres: AlikeGenres.usual(names("genres")), makers: names("director") + names("writer").filter { !names("director").contains($0) },
            cast: names("cast"), country: (entry["country"] as? String)?.split(separator: ",").first.map { $0.trimmingCharacters(in: .whitespaces) },
            about: (entry["description"] as? String).map { String($0.prefix(longestAbout)) },
            rating: (entry["imdbRating"] as? String).flatMap(Double.init))
    }

    var asPoster: Poster { Poster(id: id, type: type, name: name, poster: poster, shape: .poster, release: release, genres: genres) }

    fileprivate var year: Int? { release.flatMap { Int($0.prefix(4)) } }
}

/// Add-ons write genres in ways of their own.
enum AlikeGenres {
    /// Those with a list of popular films.
    static let listed: Set = ["Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy",
                              "History", "Horror", "Mystery", "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western"]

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

/// Puts films in order of how much they are like another. All of their genres count together, so that one that they happen to
/// share isn't enough. Who made them, what they are about and when they came out decide among those.
enum AlikeOrder {
    /// How alike the genres are at least, from 0 to 1.
    private static let leastAlike = 0.5
    /// Half of all films are dramas, so that says less than that both are westerns.
    private static let weights = ["Drama": 0.45, "Comedy": 0.7, "Action": 0.75, "Adventure": 0.75, "Thriller": 0.8]
    /// Someone who likes a film of these kinds rarely means other films, whatever else they share.
    private static let apart: Set = ["Animation", "Documentary"]
    private static let commonWords: Set<Substring> = [
        "about", "after", "against", "also", "back", "been", "before", "between", "during", "find", "first", "from", "have", "into", "life", "must",
        "only", "over", "that", "their", "them", "they", "thi", "through", "time", "what", "when", "where", "which", "while", "will", "with", "woman",
        "world", "year", "young", "story", "take", "than", "more", "down", "each", "other",
    ]

    /// - Parameter today: as "2026-12-26". What isn't out by then is left out, as nobody can watch it.
    static func sorted(_ others: [AlikeTitle], like title: AlikeTitle, today: String) -> [AlikeTitle] {
        let others = others.filter { $0.id != title.id && $0.type == title.type && isOut($0, today) }
        let genres = Set(title.genres), words = words(of: title), makers = Set(title.makers), cast = Set(title.cast)
        guard !genres.isEmpty else { return [] }
        let theirWords = others.map(self.words(of:))
        var uses: [Substring: Int] = [:]
        for word in theirWords.joined() where words.contains(word) { uses[word, default: 0] += 1 }

        func score(_ other: AlikeTitle, _ otherWords: Set<Substring>) -> Double? {
            let alike = self.alike(genres, Set(other.genres))
            guard alike >= leastAlike else { return nil }
            var score = alike
            score += min(0.25, 0.15 * Double(makers.intersection(other.makers).count) + 0.06 * Double(cast.intersection(other.cast).count))
            // The rarer a word is, the more it says.
            let rare = words.intersection(otherWords).reduce(0) { $0 + log(Double(others.count) / Double(uses[$1] ?? 1)) }
            score += min(0.25, 0.022 * rare)
            if let year = title.year, let otherYear = other.year { score += 0.08 * max(0, 1 - Double(abs(year - otherYear)) / 25) }
            if let country = title.country, country != "United States", country == other.country { score += 0.1 }
            score += 0.1 * min(1, max(0, ((other.rating ?? 5.5) - 5) / 3.5))
            return score
        }
        let scored = others.indices.compactMap { place in score(others[place], theirWords[place]).map { (place: place, score: $0) } }
        // Those that come out even stay in their order, which is by how popular they are.
        return scored.sorted { ($1.score, $0.place) < ($0.score, $1.place) }.map { others[$0.place] }
    }

    /// 1 for the same genres, 0 for none in common.
    static func alike(_ genres: Set<String>, _ others: Set<String>) -> Double {
        func weight(_ genres: Set<String>) -> Double { genres.reduce(0) { $0 + (weights[$1] ?? 1) } }
        guard !genres.isEmpty, !others.isEmpty else { return 0 }
        let alike = weight(genres.intersection(others)) / (weight(genres) * weight(others)).squareRoot()
        return genres.intersection(apart) == others.intersection(apart) ? alike : alike * 0.6
    }

    private static func isOut(_ title: AlikeTitle, _ today: String) -> Bool {
        if let day = title.day, day.count == 10 { return day <= today }
        guard let year = title.year, let now = Int(today.prefix(4)) else { return true }
        return year <= now
    }

    private static func words(of title: AlikeTitle) -> Set<Substring> {
        let text = ((title.about ?? "") + " " + title.name).lowercased()
        return Set(text.split { !$0.isLetter }.compactMap { word in
            guard word.count > 3 else { return nil }
            let word = word.last == "s" ? word.dropLast() : word
            return commonWords.contains(word) ? nil : word
        })
    }
}

/// Finds films like another in the lists of popular ones that the usual add-on keeps for each genre. Anyone may ask those. They
/// stay on this device for two days.
actor AlikeLibrary {
    static let shared = AlikeLibrary(folder: .appCaches.appending(path: "Alike", directoryHint: .isDirectory), fetch: PublicList.live)

    private static let hour: TimeInterval = 60 * 60
    /// A list comes in pages of 50.
    private static let page = 50, pages = 3
    /// More genres than any title has. Each is a list to ask for.
    private static let mostGenres = 5
    /// The viewer may have seen many of them.
    private static let most = 200

    private let lists: KeptAnswers<[AlikeTitle]>
    private let titles: KeptAnswers<[AlikeTitle]>
    private let now: @Sendable () -> Date

    init(folder: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        self.now = now
        // Room for every genre.
        lists = KeptAnswers(file: folder.appending(path: "Lists.json"), limit: 60, fetch: fetch, now: now, read: { AlikeTitle.read($0) }) {
            $0.isEmpty ? Self.hour : 48 * Self.hour
        }
        titles = KeptAnswers(file: folder.appending(path: "Titles.json"), limit: 200, fetch: fetch, now: now, read: { AlikeTitle.read($0) }) {
            $0.isEmpty ? Self.hour : 7 * 24 * Self.hour
        }
    }

    /// The most alike come first.
    /// - Parameter known: what to choose from when the lists don't answer.
    func titles(like title: AlikeTitle, orAmong known: [Poster]) async -> [Poster] {
        guard title.type == "movie" else { return [] }
        let title = await filledIn(title), found = await popular(in: title.genres)
        var own = title
        // The lists sometimes know a genre that the title itself doesn't mention.
        if let listed = found.first(where: { $0.id == title.id }) { own.genres = Self.joined(own.genres, listed.genres) }
        let today = now().formatted(.iso8601.year().month().day())
        let sorted = AlikeOrder.sorted(found.isEmpty ? Self.once(known.map(AlikeTitle.init)) : found, like: own, today: today)
        return sorted.prefix(Self.most).map(\.asPoster)
    }

    /// Other add-ons write genres and names in another language or leave them out, so the lists' own answer is asked for too.
    private func filledIn(_ title: AlikeTitle) async -> AlikeTitle {
        guard title.id.wholeMatch(of: #/tt[0-9]{1,12}/#) != nil,
              let address = URL(string: "https://v3-cinemeta.strem.io/meta/movie/\(title.id).json"),
              var usual = await titles.value(title.id, at: address)?.first, usual.id == title.id else { return title }
        usual.genres = usual.genres.isEmpty ? title.genres : Self.joined(usual.genres, title.genres.filter(AlikeGenres.listed.contains))
        if usual.makers.isEmpty { usual.makers = title.makers }
        if usual.cast.isEmpty { usual.cast = title.cast }
        return usual
    }

    private func popular(in genres: [String]) async -> [AlikeTitle] {
        let genres = genres.filter(AlikeGenres.listed.contains).prefix(Self.mostGenres), lists = self.lists
        let asked = genres.flatMap { genre in (0..<Self.pages).map { (genre: genre, skip: $0 * Self.page) } }
        let answers = await withTaskGroup(of: (Int, [AlikeTitle]).self) { group in
            for (place, one) in asked.enumerated() {
                let more = one.skip > 0 ? "&skip=\(one.skip)" : ""
                guard let address = URL(string: "https://v3-cinemeta.strem.io/catalog/movie/top/genre=\(one.genre)\(more).json") else { continue }
                group.addTask {
                    let titles = await lists.value("\(one.genre)/\(one.skip)", at: address) ?? []
                    // Being in the list says it too, and one in five doesn't mention it.
                    return (place, titles.map { title in
                        var title = title
                        title.genres = Self.joined(title.genres, [one.genre])
                        return title
                    })
                }
            }
            return await group.reduce(into: [Int: [AlikeTitle]]()) { $0[$1.0] = $1.1 }
        }
        return Self.once(asked.indices.flatMap { answers[$0] ?? [] })
    }

    /// Each title once, with the genres of all lists it is in.
    private static func once(_ titles: [AlikeTitle]) -> [AlikeTitle] {
        var places: [String: Int] = [:], once: [AlikeTitle] = []
        for title in titles {
            if let place = places[title.id] {
                once[place].genres = joined(once[place].genres, title.genres)
            } else {
                places[title.id] = once.count
                once.append(title)
            }
        }
        return once
    }

    private static func joined(_ genres: [String], _ more: [String]) -> [String] { genres + more.filter { !genres.contains($0) } }
}
