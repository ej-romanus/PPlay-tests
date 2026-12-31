import Foundation

/// What is over, once a film or an episode has ended and nothing follows it.
enum Ending: Equatable {
    /// A film, or an episode in the midst of others.
    case watched
    /// All there is of a series.
    case series(seasons: Int, episodes: Int)
    /// The series goes on, and this says when: "Season 3 begins on March 2".
    case waits(String)

    var isFinished: Bool { if case .series = self { true } else { false } }

    /// - Parameter video: the episode that has just ended. The core may not count it as watched yet.
    static func of(_ details: Title.Details?, video: String?, now: Date = Date(), calendar: Calendar = .current) -> Ending {
        guard let details, let video else { return .watched }
        // Specials don't count, and neither does anything without a number: nobody knows what follows it.
        let all = details.videos.filter { $0.number != nil && $0.season != 0 }
        guard all.contains(where: { $0.id == video }) else { return .watched }
        if let coming = TitleWords.coming(all, now: now, calendar: calendar) { return .waits(coming) }
        guard details.isLast(video), all.allSatisfy({ $0.watched || $0.id == video }) else { return .watched }
        return .series(seasons: Set(all.compactMap(\.season)).count, episodes: all.count)
    }

    /// The small line above the name.
    var words: String { isFinished ? tr("You finished") : tr("You watched") }

    /// Below the name. `nil` for a film.
    var facts: String? {
        switch self {
        case .watched: nil
        case .series(let seasons, let episodes): [tr("\(count: seasons) seasons"), tr("\(count: episodes) episodes")].joined(separator: ", ")
        case .waits(let coming): coming
        }
    }

    /// One for each season, unless it is the only one. A row of more than that would be a line.
    var dots: Int { if case .series(let seasons, _) = self, seasons > 1 { min(12, seasons) } else { 0 } }

    func spoken(_ name: String) -> String { isFinished ? tr("You finished \(name)") : tr("You watched \(name)") }
}
