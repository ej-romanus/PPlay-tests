import Foundation

/// The episodes that a title's page shows together.
struct Season: Identifiable, Equatable {
    /// `nil` for videos without a season.
    var number: Int?
    var episodes: [Episode]

    var id: Int? { number }

    var name: String {
        switch number {
        case nil: "Episodes"
        case 0: "Specials"
        case .some(let number): "Season \(number)"
        }
    }

    var count: String { episodes.count == 1 ? "1 episode" : "\(episodes.count) episodes" }

    /// "25 to 47", for anime that is also counted in one go.
    var range: String? {
        let numbers = episodes.compactMap(\.overall)
        return numbers.min().flatMap { first in numbers.max().map { first == $0 ? "\(first)" : "\(first) to \($0)" } }
    }

    /// "Season 2 (25 to 47)"
    var fullName: String { range.map { "\(name) (\($0))" } ?? name }

    /// Upcoming ones don't count.
    var isWatched: Bool { Self.isWatched(episodes) }

    static func isWatched(_ episodes: [Episode]) -> Bool {
        let out = episodes.filter { !$0.upcoming }
        return !out.isEmpty && out.allSatisfy(\.watched)
    }

    /// In order, with the specials after the others.
    static func all(of videos: [Episode]) -> [Season] {
        func place(_ number: Int?) -> Int { number.map { $0 == 0 ? .max - 1 : $0 } ?? .max }
        return Dictionary(grouping: videos, by: \.season).sorted { place($0.key) < place($1.key) }.map { number, episodes in
            // Those without a number stay as the add-on has them.
            let inOrder = episodes.enumerated().sorted { ($0.element.episode ?? .max, $0.offset) < ($1.element.episode ?? .max, $1.offset) }
            return Season(number: number, episodes: inOrder.map(\.element))
        }
    }
}

/// How a title's page puts what is known into words.
enum TitleWords {
    /// Past this only the credits are left.
    private static let finished = 0.9

    static func facts(_ details: Title.Details, hasEpisodes: Bool) -> [String] {
        let seasons = Set(details.videos.compactMap(\.season)).subtracting([0]).count
        let length = hasEpisodes ? (seasons == 0 ? nil : seasons == 1 ? "1 season" : "\(seasons) seasons") : details.runtime.flatMap(HomeWords.runtime)
        return [details.genres.first, length, episodes(details), details.release.flatMap(HomeWords.year)].compactMap { $0 }.filter { !$0.isEmpty }
    }

    /// "59 episodes" so far, for anime that is also counted in one go.
    private static func episodes(_ details: Title.Details) -> String? {
        guard details.videos.contains(where: { $0.overall != nil }) else { return nil }
        let out = details.videos.filter { ($0.season ?? 0) > 0 && $0.released != nil && !$0.upcoming }.count
        return out > 0 ? "\(out) episodes" : nil
    }

    /// "Play", "Continue" or "Continue S1 E2".
    static func play(_ next: NextUp?, _ details: Title.Details?) -> String {
        let hasPlace = next?.isContinued ?? details.map { $0.videos.isEmpty && $0.progress > 0 && $0.progress < finished } ?? false
        return [hasPlace ? "Continue" : "Play", next?.short].compactMap { $0 }.joined(separator: " ")
    }

    /// The place that is saved in an episode, from 0 to 1.
    static func progress(of episode: Episode, in details: Title.Details) -> Double? {
        episode.id == details.lastVideo && details.progress > 0 && details.progress < finished ? details.progress : nil
    }

    /// Where Continue goes on, from 0 to 1, and in words: "29 min left in Night Shift". `nil` when Play begins something.
    static func place(_ next: NextUp?, _ details: Title.Details?) -> (part: Double, words: String)? {
        guard let details, details.progress > 0, details.progress < finished, next?.isContinued ?? details.videos.isEmpty else { return nil }
        let episode = next?.episode?.covered().title.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard let left = left(details) else { return (details.progress, episode) }
        return (details.progress, episode.isEmpty ? left : "\(left) in \(episode)")
    }

    private static func left(_ details: Title.Details) -> String? {
        details.left.map { "\(HomeWords.length(max(1, Int(($0 / 60).rounded())))) left" }
    }

    static func name(of episode: Episode) -> String {
        let title = episode.title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let number = episode.episode else { return title.isEmpty ? "Episode" : title }
        return title.isEmpty || title.lowercased() == "episode \(number)" ? "Episode \(number)" : "\(number). \(title)"
    }

    /// What is under an episode's name.
    static func note(on episode: Episode, in details: Title.Details, now: Date = Date()) -> String? {
        if progress(of: episode, in: details) != nil { return left(details) ?? "Not finished" }
        if episode.watched { return "Watched" }
        guard let released = episode.released else { return episode.upcoming ? "Not out yet" : nil }
        guard episode.upcoming else { return released.formatted(date: .abbreviated, time: .omitted) }
        let isThisYear = Calendar.current.isDate(released, equalTo: now, toGranularity: .year)
        let day = Date.FormatStyle.dateTime.day().month(.wide)
        return "Out on \(released.formatted(isThisYear ? day : day.year()))"
    }

    /// "New episode tomorrow", or "Season 3 begins on March 2". `nil` when nobody knows of one with a date.
    static func coming(_ episodes: [Episode], now: Date = Date(), calendar: Calendar = .current) -> String? {
        let known = episodes.compactMap { episode in
            episode.upcoming && episode.season != 0 ? episode.released.map { (episode: episode, day: $0, wait: $0.timeIntervalSince(now)) } : nil
        }
        guard let next = known.filter({ $0.wait > 0 }).min(by: { $0.wait < $1.wait }) else { return nil }
        let when = Self.when(next.day, now, calendar)
        if next.episode.episode == 1, let season = next.episode.season, season > 1 { return "Season \(season) begins \(when)" }
        return "New episode \(when)"
    }

    /// "Comes out on March 14" for a film that nobody can have yet.
    static func coming(_ released: Date?, now: Date = Date(), calendar: Calendar = .current) -> String? {
        guard let released, released.timeIntervalSince(now) > 0 else { return nil }
        return "Comes out \(when(released, now, calendar))"
    }

    private static func when(_ day: Date, _ now: Date, _ calendar: Calendar) -> String {
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: now), to: calendar.startOfDay(for: day)).day ?? 0
        let isThisYear = calendar.isDate(day, equalTo: now, toGranularity: .year), style = Date.FormatStyle.dateTime.day().month(.wide)
        return days == 0 ? "today" : days == 1 ? "tomorrow" : "on \(day.formatted(isThisYear ? style : style.year()))"
    }

    static func addons(_ count: Int) -> String { count == 1 ? "1 add-on" : "\(count) add-ons" }
}
