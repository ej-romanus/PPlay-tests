import Foundation
import os

/// Anime is counted in two ways: by season, and in one go from the first episode on. The add-ons say the first, and this knows
/// the second for every series whose episodes were seen once. It stays on this device.
final class AnimeCounts: @unchecked Sendable {
    static let shared = AnimeCounts(file: .appCaches.appending(path: "AnimeCounts.json"), index: .shared)

    /// How many episodes come before each season.
    typealias Before = [Int: Int]

    private let file: URL
    private let index: AnimeIndex
    private let known: OSAllocatedUnfairLock<[String: Before]>

    init(file: URL, index: AnimeIndex) {
        (self.file, self.index) = (file, index)
        known = OSAllocatedUnfairLock(initialState: (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode([String: Before].self, from: $0) } ?? [:])
    }

    /// The number of an episode from the first one on. `nil` where that says nothing new.
    func overall(title: String, season: Int?, episode: Int?) -> Int? {
        guard let season, let episode, episode > 0, let before = known.withLock({ $0[title]?[season] }) else { return nil }
        return before + episode
    }

    /// "S2 E1 (25)", or "S2 E1" for what is counted in one way only.
    func number(title: String, season: Int?, episode: Int?) -> String? {
        guard let season, let episode else { return nil }
        return Self.number(season, episode, overall: overall(title: title, season: season, episode: episode))
    }

    static func number(_ season: Int, _ episode: Int, overall: Int?) -> String {
        "S\(season) E\(episode)" + (overall.map { " (\($0))" } ?? "")
    }

    /// The same title, with what is known in its episodes.
    func counted(_ title: Title) -> Title {
        guard let videos = title.details?.videos, known.withLock({ $0[title.id] != nil }) else { return title }
        var title = title
        title.details?.videos = videos.map { episode in
            var episode = episode
            episode.overall = overall(title: title.id, season: episode.season, episode: episode.episode)
            return episode
        }
        return title
    }

    /// Finds out whether a title is anime, and counts its episodes. False if nothing changed.
    func learn(_ title: Title) async -> Bool {
        guard let details = title.details, let video = details.videos.first?.id else { return false }
        let before = Self.before(details.videos)
        guard before != known.withLock({ $0[title.id] ?? [:] }) else { return false }
        if !before.isEmpty, title.type != "anime" { guard await index.isAnime(video: video, genres: details.genres) else { return false } }
        let all = known.withLock { known in
            known[title.id] = before.isEmpty ? nil : before
            return known
        }
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(all).write(to: file, options: .atomic)
        return true
    }

    static func before(_ videos: [Episode]) -> Before {
        var numbers: [Int: (first: Int, last: Int)] = [:]
        for case let (season?, episode?) in videos.map({ ($0.season, $0.episode) }) where season > 0 && episode > 0 {
            let old = numbers[season] ?? (episode, episode)
            numbers[season] = (min(old.first, episode), max(old.last, episode))
        }
        var before: Before = [:], total = 0, season = 1
        // After a season that isn't there, nobody knows how many came before.
        while let (first, last) = numbers[season] {
            if total > 0, first > total {
                // The add-on goes on counting by itself.
                total = last
            } else {
                if total > 0 { before[season] = total }
                total += last
            }
            season += 1
        }
        return before
    }
}
