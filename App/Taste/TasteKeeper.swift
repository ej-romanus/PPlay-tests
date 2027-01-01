import Foundation

/// Knows what the viewer likes, from everything they did in PPlay and on Letterboxd. It is worked out on this device and stays there.
@MainActor
final class TasteKeeper {
    static let shared = TasteKeeper()

    /// As it was last worked out.
    private(set) lazy var order = TasteOrder(Taste())
    private var taste = Taste()

    func now(_ core: Core) async -> TasteOrder {
        // Reading the table takes a moment the first time, and Home is moving by then.
        await Task.detached(priority: .userInitiated) { _ = TasteTable.shared }.value
        let past = await core.past()?.taste ?? [], now = Date()
        let watched = past.compactMap { entry in
            Taste.weight(watched: entry.seconds, episodes: entry.episodes, of: entry.title.type, isDone: entry.title.watched || entry.title.progress > 0.85, last: entry.last, now: now)
                .map { Taste.Sign(title: AlikeTitle(id: entry.title.id, type: entry.title.type, name: entry.title.name), weight: $0) }
        }
        let own = Opinions.shared, loved = own.titles(.love) + Letterboxd.shared.loved.prefix(Taste.most)
        let next = Taste(liked: loved.map { Taste.Sign(title: $0, weight: 1) } + own.titles(.like).map { Taste.Sign(title: $0, weight: 0.6) } + watched
                            + core.toWatch.prefix(20).map { Taste.Sign(title: AlikeTitle(id: $0.id, type: $0.type, name: $0.name), weight: 0.15) },
                         unwanted: Unwanted.shared.titles.prefix(Taste.most).map { Taste.Sign(title: AlikeTitle($0), weight: 1) })
        if next != taste { (taste, order) = (next, TasteOrder(next)) }
        return order
    }
}

extension Taste {
    /// What it says about someone that they watched this. `nil` for what they hardly began: they may have been tired.
    /// - Parameter episodes: how many are marked as watched. Some have seen a series elsewhere and only say so here, so no time is known.
    static func weight(watched seconds: TimeInterval, episodes: Int = 0, of type: String, isDone: Bool, last: Date?, now: Date) -> Double? {
        let hours = seconds / 3600, ago = last.map { max(0, now.timeIntervalSince($0)) }, day = 24 * 3600.0
        var weight: Double
        if type == "series" {
            let isTold = episodes > 1 || episodes == 1 && seconds == 0
            weight = max(hours >= 1 ? min(0.7, 0.15 + hours / 15) : 0, isTold ? min(0.6, 0.3 + 0.02 * Double(episodes)) : 0, isDone ? 0.5 : 0)
            guard weight > 0 else { return nil }
        } else if isDone {
            weight = 0.5
        } else {
            // What someone left in the middle long ago wasn't good enough to go on with.
            guard hours >= 0.4, let ago, ago < 60 * day else { return nil }
            weight = hours >= 0.7 ? 0.3 : 0.2
        }
        // Tastes change, but slowly. For what was only marked, the account has the day it came out instead.
        if let ago, seconds > 0 { weight *= 0.6 + 0.4 * exp(-ago / (365 * day)) }
        return weight
    }
}

extension WatchedPast {
    /// What the viewer has come to the end of, the last one first.
    struct Lately: Equatable, Sendable {
        /// In the last two months.
        var titles: [AlikeTitle] = []
        /// The id of the first of them, if that was only days ago.
        var justNow: String?
        /// Those before them.
        var before: [AlikeTitle] = []
    }

    /// - Parameter watching: the ids of what they are in the middle of, so that isn't finished.
    func lately(now: Date, watching: Set<String>) -> Lately {
        let day = 24 * 3600.0, done = titles.filter { ($0.title.watched || $0.title.progress > 0.85) && $0.seconds > 0 && !watching.contains($0.id) }
        func ago(_ entry: Entry) -> TimeInterval { entry.last.map { now.timeIntervalSince($0) } ?? .infinity }
        let new = done.filter { ago($0) < 60 * day }.prefix(5), ids = Set(new.map(\.id))
        func alike(_ entry: Entry) -> AlikeTitle { AlikeTitle(id: entry.title.id, type: entry.title.type, name: entry.title.name) }
        return Lately(titles: new.map(alike), justNow: new.first.flatMap { ago($0) < 14 * day ? $0.id : nil }, before: done.filter { !ids.contains($0.id) }.prefix(40).map(alike))
    }
}

/// What "Top picks for you" showed for some days without being opened makes room for others for a while, a few of them each day.
struct PicksRest: Codable, Equatable, Sendable {
    /// So many days in sight, and then so many away.
    static let days = 4, rest = 21
    /// So many begin their rest on a day. If all of the best went at once, the row would be another one, and a worse one.
    static let leaving = 3

    private struct Shown: Codable, Equatable {
        var days = 1
        /// As "2026-12-26".
        var last: String
        /// The last day before its rest.
        var rests: String?
    }

    private var shown: [String: Shown] = [:]

    init() {}

    private enum Keys: String, CodingKey { case shown, takesTurns }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: Keys.self)
        shown = try values.decode([String: Shown].self, forKey: .shown)
        // In older versions they all rested from the fourth day on.
        guard try values.decodeIfPresent(Bool.self, forKey: .takesTurns) == nil else { return }
        for (id, entry) in shown where entry.days >= Self.days { shown[id]?.rests = entry.last }
    }

    func encode(to encoder: Encoder) throws {
        var values = encoder.container(keyedBy: Keys.self)
        try values.encode(shown, forKey: .shown)
        try values.encode(true, forKey: .takesTurns)
    }

    /// - Parameter ids: in the order in which they stand in the row.
    mutating func note(_ ids: [String], day: String) {
        for id in ids where shown[id]?.last != day && !isResting(id, day: day) {
            // After its rest it begins again.
            let before = shown[id].flatMap { $0.rests == nil ? $0.days : nil } ?? 0
            shown[id] = Shown(days: before + 1, last: day)
        }
        let room = Self.leaving - shown.values.filter { $0.rests == day }.count
        let tired = ids.enumerated().compactMap { place, id in shown[id].flatMap { $0.days >= Self.days && $0.rests == nil ? (id: id, days: $0.days, place: place) : nil } }
        for next in tired.sorted(by: { ($1.days, $0.place) < ($0.days, $1.place) }).prefix(max(0, room)) { shown[next.id]?.rests = day }
        if shown.count > 600 { shown = shown.filter { !Self.isOver($0.value.last, day) } }
    }

    func isResting(_ id: String, day: String) -> Bool {
        guard let from = shown[id]?.rests, from != day else { return false }
        return !Self.isOver(from, day)
    }

    private static func isOver(_ last: String, _ day: String) -> Bool {
        guard let from = try? Date(last, strategy: .iso8601.year().month().day()), let to = try? Date(day, strategy: .iso8601.year().month().day()) else { return true }
        return to.timeIntervalSince(from) > Double(rest) * 24 * 3600 || to < from
    }

    // MARK: On this device

    static let key = "Picks shown"

    static var saved: PicksRest { UserDefaults.standard.data(forKey: key).flatMap { try? JSONDecoder().decode(PicksRest.self, from: $0) } ?? PicksRest() }

    static func note(_ ids: [String]) {
        var rest = saved
        let before = rest
        rest.note(ids, day: HomeDay.now())
        if rest != before { UserDefaults.standard.set(try? JSONEncoder().encode(rest), forKey: key) }
    }
}

extension Charts {
    /// Of this week, a film and a series in turn. Empty without a chart.
    func titles() async -> [AlikeTitle] {
        await look()
        let films = top(.films) ?? [], series = top(.series) ?? []
        return (0..<max(films.count, series.count)).flatMap { place in
            [films.indices.contains(place) ? AlikeTitle(Poster(films[place], .films)) : nil, series.indices.contains(place) ? AlikeTitle(Poster(series[place], .series)) : nil].compactMap { $0 }
        }
    }
}
