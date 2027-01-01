import Foundation

/// The episodes that a title's page shows together.
struct Season: Identifiable, Equatable {
    /// `nil` for videos without a season.
    var number: Int?
    var episodes: [Episode]

    var id: Int? { number }

    var name: String {
        switch number {
        case nil: tr("Episodes")
        case 0: tr("Specials")
        case .some(let number): tr("Season \(number)")
        }
    }

    var count: String { tr("\(count: episodes.count) episodes") }

    /// "25 to 47" or "60 overall", for anime that is also counted in one go.
    var range: String? {
        let numbers = episodes.compactMap(\.overall)
        return numbers.min().flatMap { first in numbers.max().map { first == $0 ? tr("\(first) overall") : tr("\(first) to \($0)") } }
    }

    /// "Season 2 (25 to 47)"
    var fullName: String { range.map { "\(name) (\($0))" } ?? name }

    /// Upcoming ones don't count.
    var isWatched: Bool { Self.isWatched(episodes) }

    static func isWatched(_ episodes: [Episode]) -> Bool {
        let out = episodes.filter { !$0.upcoming }
        return !out.isEmpty && out.allSatisfy(\.watched)
    }

    /// So many are shown at once of a season that has many more.
    private static let part = 50

    /// A season of hundreds in parts of fifty. `nil` for one that is short enough to scroll through.
    var parts: [EpisodePart]? {
        guard episodes.count > Self.part + 25 else { return nil }
        return stride(from: 0, to: episodes.count, by: Self.part).map { first in
            let last = min(first + Self.part, episodes.count) - 1
            return EpisodePart(places: first...last, first: episodes[first].episode ?? first + 1, last: episodes[last].episode ?? last + 1)
        }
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

/// Some of a long season's episodes, one after another.
struct EpisodePart: Identifiable, Equatable {
    var places: ClosedRange<Int>
    /// The numbers of the two at its ends.
    var first, last: Int

    var id: Int { places.lowerBound }
    var name: String { first == last ? "\(first)" : tr("\(first) to \(last)") }

    /// How many before the next one are left out at first, so that nobody has to scroll past a season they have seen. The last one
    /// before it stays, and a few aren't worth a button.
    static func hidden(before place: Int?) -> Int {
        guard let place, place > 3 else { return 0 }
        return place - 1
    }
}

/// How a title's page puts what is known into words.
enum TitleWords {
    /// Past this only the credits are left.
    private static let finished = 0.9

    static func facts(_ details: Title.Details, hasEpisodes: Bool) -> [String] {
        let seasons = Set(details.videos.compactMap(\.season)).subtracting([0]).count
        let length = hasEpisodes ? (seasons == 0 ? nil : tr("\(count: seasons) seasons")) : details.runtime.flatMap(HomeWords.runtime)
        return [details.genres.first.map { tr(known: $0) }, length, episodes(details), details.release.flatMap(HomeWords.year)].compactMap { $0 }.filter { !$0.isEmpty }
    }

    /// "59 episodes" so far, for anime that is also counted in one go.
    private static func episodes(_ details: Title.Details) -> String? {
        guard details.videos.contains(where: { $0.overall != nil }) else { return nil }
        let out = details.videos.filter { ($0.season ?? 0) > 0 && $0.released != nil && !$0.upcoming }.count
        return out > 0 ? tr("\(count: out) episodes") : nil
    }

    /// "Play", "Continue" or "Continue S1 E2". "Watch again" says by itself that it is from the beginning.
    /// - Parameter isSpoken: in full words, for VoiceOver.
    static func play(_ next: NextUp?, _ details: Title.Details?, isSpoken: Bool = false) -> String {
        if let next, next.isAgain { return [tr("Watch again"), isSpoken ? next.spoken : nil].compactMap { $0 }.joined(separator: " ") }
        let hasPlace = next?.isContinued ?? details.map { $0.videos.isEmpty && $0.progress > 0 && $0.progress < finished } ?? false
        return [hasPlace ? tr("Continue") : tr("Play"), isSpoken ? next?.spoken ?? next?.short : next?.short].compactMap { $0 }.joined(separator: " ")
    }

    /// The place that is saved in an episode, from 0 to 1.
    static func progress(of episode: Episode, in details: Title.Details) -> Double? {
        episode.id == details.lastVideo && details.progress > 0 && details.progress < finished ? details.progress : nil
    }

    /// Where Continue goes on, from 0 to 1, and in words: "29 min left in Night Shift". `nil` when Play begins something.
    /// - Parameter isSpoken: in full words, for VoiceOver.
    static func place(_ next: NextUp?, _ details: Title.Details?, isSpoken: Bool = false) -> (part: Double, words: String)? {
        guard let details, details.progress > 0, details.progress < finished, next?.isContinued ?? details.videos.isEmpty else { return nil }
        let episode = next?.episode?.covered().title.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard let left = left(details, isSpoken: isSpoken) else { return (details.progress, episode) }
        return (details.progress, episode.isEmpty ? left : tr("\(left) in \(episode)"))
    }

    /// How many seconds of a film are left, all of them if it isn't begun. `nil` when nobody says how long it is, or it isn't out yet.
    static func rest(of details: Title.Details) -> Double? {
        guard coming(details.released) == nil else { return nil }
        if details.progress > 0, details.progress < finished, let left = details.left { return left > 0 ? left : nil }
        return details.runtime.flatMap(HomeWords.minutes).flatMap { $0 < 1000 ? Double($0) * 60 : nil }
    }

    private static func left(_ details: Title.Details, isSpoken: Bool = false) -> String? {
        details.left.map { left in
            let minutes = max(1, Int((left / 60).rounded()))
            return tr("\(isSpoken ? HomeWords.spokenLength(minutes) : HomeWords.length(minutes)) left")
        }
    }

    static func name(of episode: Episode) -> String {
        let title = episode.title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let number = episode.episode else { return title.isEmpty ? tr("Episode") : title }
        return title.isEmpty || title.lowercased() == "episode \(number)" ? tr("Episode \(number)") : "\(number). \(title)"
    }

    /// "Season finale", for the last episode of a season that is surely over: a later one has begun, or the series has ended. One that
    /// only pauses looks the same otherwise.
    static func finale(_ episode: Episode, in details: Title.Details) -> String? {
        guard let season = episode.season, season > 0, let number = episode.episode else { return nil }
        let all = details.videos.filter { $0.season == season }, numbers = all.compactMap(\.episode)
        guard numbers.count >= 4, numbers.max() == number, !all.contains(where: { $0.upcoming && $0.id != episode.id }) else { return nil }
        let years = details.release?.split { "-–—".contains($0) }.map { $0.trimmingCharacters(in: .whitespaces) } ?? []
        let hasEnded = years.count == 2 && years.allSatisfy { $0.count == 4 && $0.allSatisfy(\.isNumber) }
        return hasEnded || details.videos.contains { $0.season ?? 0 > season && !$0.upcoming } ? tr("Season finale") : nil
    }

    /// What is under an episode's name.
    static func note(on episode: Episode, in details: Title.Details, now: Date = Date(), isSpoken: Bool = false) -> String? {
        if progress(of: episode, in: details) != nil { return left(details, isSpoken: isSpoken) ?? tr("Not finished") }
        if episode.watched { return tr("Watched", "single") }
        guard let released = episode.released else { return episode.upcoming ? tr("Not out yet") : finale(episode, in: details) }
        guard episode.upcoming else { return [finale(episode, in: details), released.formatted(date: .abbreviated, time: .omitted)].compactMap { $0 }.joined(separator: ", ") }
        return tr("Out on \(released.formatted(style(of: released, now, .current)))")
    }

    /// "New episode tomorrow", or "Season 3 begins on March 2". `nil` when nobody knows of one with a date.
    static func coming(_ episodes: [Episode], now: Date = Date(), calendar: Calendar = .current) -> String? {
        let known = episodes.compactMap { episode in
            episode.upcoming && episode.season != 0 ? episode.released.map { (episode: episode, day: $0, wait: $0.timeIntervalSince(now)) } : nil
        }
        guard let next = known.filter({ $0.wait > 0 }).min(by: { $0.wait < $1.wait }) else { return nil }
        let when = Self.when(next.day, now, calendar)
        if next.episode.episode == 1, let season = next.episode.season, season > 1 { return tr("Season \(season) begins \(when)") }
        return tr("New episode \(when)")
    }

    /// "Comes out on March 14" for a film that nobody can have yet.
    static func coming(_ released: Date?, now: Date = Date(), calendar: Calendar = .current) -> String? {
        guard let released, released.timeIntervalSince(now) > 0 else { return nil }
        return tr("Comes out \(when(released, now, calendar))")
    }

    /// The same for a series, for whoever has seen all of it that is out and waits.
    /// - Parameter isUpToDate: there is nothing to watch before that one.
    static func coming(_ episodes: [Episode], isUpToDate: Bool) -> String? {
        coming(episodes).map { isUpToDate ? tr("You’re up to date.") + " " + $0 : $0 }
    }

    private static func when(_ day: Date, _ now: Date, _ calendar: Calendar) -> String {
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: now), to: calendar.startOfDay(for: day)).day ?? 0
        return days == 0 ? tr("today") : days == 1 ? tr("tomorrow") : tr("on \(day.formatted(style(of: day, now, calendar)))")
    }

    /// A day, with its year only where one could take it for another year's. In December "5 January" is next week.
    private static func style(of day: Date, _ now: Date, _ calendar: Calendar) -> Date.FormatStyle {
        let style = Date.FormatStyle.dateTime.day().month(.wide), days = calendar.dateComponents([.day], from: now, to: day).day ?? 0
        return calendar.isDate(day, equalTo: now, toGranularity: .year) || abs(days) < 180 ? style : style.year()
    }

    static func addons(_ count: Int) -> String { tr("\(count: count) add-ons") }
}
