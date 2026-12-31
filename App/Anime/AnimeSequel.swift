import Foundation

/// Finds the season that comes after an anime, on sites that list every season by itself. The order comes from Kitsu, and stays
/// on this device for a while.
actor AnimeSequel {
    static let shared = AnimeSequel(file: .appCaches.appending(path: "AnimeSequels.json"), fetch: PublicList.live, index: .shared)

    private static let day: TimeInterval = 24 * 60 * 60
    /// Kitsu's number of the season after another, or 0 where there is none.
    private let answers: KeptAnswers<Int>
    private let index: AnimeIndex

    init(file: URL, fetch: @escaping PublicList.Fetch, index: AnimeIndex, now: @escaping @Sendable () -> Date = { Date() }) {
        self.index = index
        answers = KeptAnswers(file: file, limit: 500, fetch: fetch, now: now, read: { Self.read($0) }) { ($0 == 0 ? 2 : 30) * Self.day }
    }

    /// Whether the title's id can have one to look for. IMDb and TMDB keep all seasons together.
    static func canFollow(_ title: String) -> Bool {
        switch AnimeNumber(title)?.site {
        case .kitsu, .mal, .anilist: true
        default: false
        }
    }

    /// The series that goes on where this one ends, as the same site calls it. `nil` if there is none, or nobody can say.
    /// - Parameter title: the id of a series, such as "kitsu:7442".
    func after(_ title: String) async -> String? {
        guard Self.canFollow(title), let number = AnimeNumber(title), let kitsu = await self.kitsu(number),
              let address = Self.address(kitsu), let next = await answers.value("kitsu:\(kitsu)", at: address), next > 0 else { return nil }
        guard number.site != .kitsu else { return "kitsu:\(next)" }
        let entry = await index.entries(for: "kitsu:\(next)", genres: [])?.first
        guard let own = number.site == .mal ? entry?.mal : entry?.anilist else { return nil }
        return "\(number.site.rawValue):\(own)"
    }

    private func kitsu(_ number: AnimeNumber) async -> Int? {
        if number.site == .kitsu { return Int(number.number) }
        return await index.entries(for: number.key, genres: [])?.first?.kitsu
    }

    private static func address(_ kitsu: Int) -> URL? {
        URL(string: "https://kitsu.io/api/edge/anime/\(kitsu)/media-relationships?filter%5Brole%5D=sequel&include=destination"
            + "&fields%5Banime%5D=subtype")
    }

    /// The first that is a series. A story that goes on in a film is left to the viewer.
    static func read(_ answer: Data) -> Int? {
        guard let json = try? JSONSerialization.jsonObject(with: answer) as? [String: Any], json["data"] is [Any] else { return nil }
        for each in json["included"] as? [[String: Any]] ?? [] where each["type"] as? String == "anime" {
            let about = each["attributes"] as? [String: Any]
            guard ["TV", "ONA"].contains(about?["subtype"] as? String), let number = (each["id"] as? String).flatMap({ Int($0) }) else { continue }
            return number
        }
        return 0
    }
}
