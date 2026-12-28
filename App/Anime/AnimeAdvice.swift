import Foundation
import Observation

/// Looks up which copies of an anime SeaDex recommends. SeaDex is a public list; it hears the numbers of the seasons on
/// AniList, and nothing else.
actor ReleaseLibrary {
    static let shared = ReleaseLibrary(index: .shared, file: .appCaches.appending(path: "Releases.json"), fetch: PublicList.live)

    private static let day: TimeInterval = 24 * 60 * 60
    private let index: AnimeIndex
    private let answers: KeptAnswers<[AnimeRelease]>

    init(index: AnimeIndex, file: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        self.index = index
        // What is listed changes now and then, and what isn't can be soon.
        answers = KeptAnswers(file: file, limit: 80, fetch: fetch, now: now, read: AnimeRelease.read) { $0.isEmpty ? Self.day : 3 * Self.day }
    }

    /// `nil` for what isn't anime, isn't on SeaDex, or isn't known.
    func advice(for video: String, genres: [String]) async -> ReleaseAdvice? {
        guard let number = AnimeNumber(video) else { return nil }
        var entries: [AnimeEntry]
        if number.site == .anilist { entries = [AnimeEntry(anilist: Int(number.number))] }
        else { entries = await index.entries(for: video, genres: genres) ?? [] }
        let near = Self.near(entries, number)
        // The one that is wanted comes first, should there be more than fit in an address.
        entries.sort { near.contains($0.anilist ?? 0) && !near.contains($1.anilist ?? 0) }
        guard let address = Self.address(entries.compactMap(\.anilist)),
              let releases = await answers.value(number.key, at: address) else { return nil }
        return ReleaseAdvice(releases, near: near)
    }

    /// Which of the entries the video can be from. A season is often split in two, so it can be more than one.
    static func near(_ entries: [AnimeEntry], _ number: AnimeNumber) -> Set<Int> {
        var found = entries
        if !number.site.isForAnime, entries.count > 1 {
            if let season = number.season { found = entries.filter { $0.season == season } }
            else { found = entries.filter { $0.media == "MOVIE" } }
        }
        return Set(found.compactMap(\.anilist))
    }

    private static func address(_ numbers: [Int]) -> URL? {
        guard !numbers.isEmpty else { return nil }
        var parts = URLComponents(string: "https://seadex.moe/api/collections/entries/records")
        let wanted = ["infoHash", "releaseGroup", "isBest", "tags", "files"].map { "expand.trs.\($0)" }
        parts?.queryItems = [
            URLQueryItem(name: "filter", value: numbers.prefix(40).map { "alID=\($0)" }.joined(separator: "||")),
            URLQueryItem(name: "expand", value: "trs"), URLQueryItem(name: "fields", value: (["alID"] + wanted).joined(separator: ",")),
            URLQueryItem(name: "perPage", value: "40"), URLQueryItem(name: "skipTotal", value: "true"),
        ]
        return parts?.url
    }
}

/// What is known by now, for the screens. Nothing waits for it: until it is there, sources stand in their usual order.
@MainActor @Observable
final class AnimeAdvice {
    static let shared = AnimeAdvice(library: .shared)

    /// By the id of a film or episode.
    private var found: [String: ReleaseAdvice] = [:]
    @ObservationIgnored private let library: ReleaseLibrary

    init(library: ReleaseLibrary) { self.library = library }

    func known(for video: String?) -> ReleaseAdvice? { video.flatMap { found[$0] } }

    /// True if there is something new to know.
    @discardableResult func ask(_ video: String, genres: [String]) async -> Bool {
        guard found[video] == nil, let advice = await library.advice(for: video, genres: genres), found[video] == nil else { return false }
        found[video] = advice
        return true
    }
}
