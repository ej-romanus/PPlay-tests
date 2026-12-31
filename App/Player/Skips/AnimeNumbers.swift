import Foundation

/// What MyAnimeList and IMDb call an episode. Seasons there are often split, each part counting from one.
struct AnimeNumbers {
    struct Found {
        /// MyAnimeList's number, or 0.
        var anime: Int
        var episode: Int
        /// The same episode on IMDb, for a title that is only known by another number.
        var imdb: VideoNumber?
    }

    let json: @Sendable (URL) async -> Any?

    private typealias Entry = [String: Any]
    private static let root = "https://arm.haglund.dev/api/v2/"

    func find(_ video: VideoNumber) async -> Found? {
        guard let episode = video.episode, episode > 0 else { return nil }
        switch video.site {
        case .imdb, .tmdb:
            let list = video.site == .imdb ? "imdb" : "themoviedb", season = video.season ?? 1
            let parts = shows(await get("\(list)?id=\(video.number)"), season: season)
            guard let first = parts.first else { return nil }
            var title: VideoNumber?
            if video.site == .tmdb, let imdb = first["imdb"] as? String {
                title = video
                title?.site = .imdb
                title?.number = imdb
            }
            let (anime, place) = await part(parts, episode: parts.count == 1 ? counted(video, episode, first) : episode)
            return Found(anime: anime, episode: place, imdb: title)
        case .kitsu, .mal, .anilist, .anidb:
            let source = video.site == .mal ? "myanimelist" : video.site.rawValue
            let entry = await get("ids?source=\(source)&id=\(video.number)") as? Entry ?? [:]
            let anime = video.site == .mal ? Int(video.number) ?? 0 : number(entry["myanimelist"])
            var found = Found(anime: anime, episode: episode)
            let season = number(entry["thetvdb-season"])
            guard let imdb = entry["imdb"] as? String, season > 0,
                  let before = await episodes(before: anime, in: shows(await get("imdb?id=\(imdb)"), season: season)) else { return found }
            var title = video
            (title.site, title.number, title.season, title.episode) = (.imdb, imdb, season, episode + before)
            found.imdb = title
            return found
        }
    }

    /// A film's number on IMDb, with "tt" in front.
    func film(_ video: VideoNumber) async -> String? {
        let entry: Entry?
        switch video.site {
        case .imdb: return video.number
        case .tmdb: entry = (await get("themoviedb?id=\(video.number)") as? [Entry])?.first { $0["media"] as? String == "MOVIE" }
        case .kitsu, .mal, .anilist, .anidb:
            entry = await get("ids?source=\(video.site == .mal ? "myanimelist" : video.site.rawValue)&id=\(video.number)") as? Entry
        }
        return entry?["imdb"] as? String
    }

    private func get(_ path: String) async -> Any? {
        guard let address = URL(string: Self.root + path) else { return nil }
        return await json(address)
    }

    /// Whatever doesn't fit isn't a number of theirs. Swift would stop the app for it.
    private func number(_ value: Any?) -> Int { SkipList.number(value).flatMap { abs($0) < 1e12 ? Int($0) : nil } ?? 0 }

    /// The parts of a season in the order they were shown.
    private func shows(_ json: Any?, season: Int) -> [Entry] {
        let all = (json as? [Entry] ?? []).filter { number($0["myanimelist"]) > 0 && ["TV", "ONA"].contains($0["media"] as? String ?? "") }
        var parts = all.filter { number($0["thetvdb-season"]) == season }
        if parts.isEmpty, all.count == 1 { parts = all }        // one long run, such as One Piece
        return parts.sorted { number($0["myanimelist"]) < number($1["myanimelist"]) }
    }

    /// A show listed as one long run is numbered without seasons.
    private func counted(_ video: VideoNumber, _ episode: Int, _ entry: Entry) -> Int {
        guard let season = video.season, season > 1, number(entry["thetvdb-season"]) != season else { return episode }
        if let first = video.first { return first > 1 ? episode : (video.before ?? 0) + episode }
        return episode > 100 ? episode : 0
    }

    private func count(_ entry: Entry) async -> Int {
        let kitsu = number(entry["kitsu"])
        guard kitsu > 0, let address = URL(string: "https://kitsu.io/api/edge/anime/\(kitsu)?fields%5Banime%5D=episodeCount") else { return 0 }
        let data = (await json(address) as? Entry)?["data"] as? Entry
        return number((data?["attributes"] as? Entry)?["episodeCount"])
    }

    /// Which part of a split season an episode is in, and its number there.
    private func part(_ parts: [Entry], episode: Int) async -> (anime: Int, episode: Int) {
        var episode = episode
        for (at, entry) in parts.enumerated() where episode > 0 {
            let anime = number(entry["myanimelist"])
            if at == parts.count - 1 { return (anime, episode) }
            let count = await count(entry)
            if count < 1 { return at == 0 && episode > 13 ? (0, 0) : (anime, episode) }
            if episode <= count { return (anime, episode) }
            episode -= count
        }
        return (0, 0)
    }

    /// How many episodes the parts of the season before this one have. `nil` if that isn't known.
    private func episodes(before anime: Int, in parts: [Entry]) async -> Int? {
        var sum = 0
        for entry in parts {
            if number(entry["myanimelist"]) == anime { return sum }
            let count = await count(entry)
            guard count > 0 else { return nil }
            sum += count
        }
        return nil
    }
}
