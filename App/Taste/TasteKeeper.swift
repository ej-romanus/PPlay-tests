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
        let past = await core.past()?.titles ?? [], now = Date()
        let watched = past.compactMap { entry in
            Taste.weight(watched: entry.seconds, of: entry.title.type, isDone: entry.title.watched || entry.title.progress > 0.85, last: entry.last, now: now)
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
    static func weight(watched seconds: TimeInterval, of type: String, isDone: Bool, last: Date?, now: Date) -> Double? {
        let hours = seconds / 3600
        var weight: Double
        if type == "series" {
            guard hours >= 1 else { return nil }
            weight = min(0.7, 0.15 + hours / 15)
        } else {
            guard isDone || hours >= 0.7 else { return nil }
            weight = isDone ? 0.5 : 0.3
        }
        // Tastes change, but slowly.
        if let last { weight *= 0.6 + 0.4 * exp(-max(0, now.timeIntervalSince(last)) / (365 * 24 * 3600)) }
        return weight
    }
}

/// What "Top picks for you" showed for some days without being opened makes room for others for a while.
struct PicksRest: Codable, Equatable, Sendable {
    /// So many days in sight, and then so many away.
    static let days = 4, rest = 21

    private struct Shown: Codable, Equatable {
        var days = 1
        /// As "2026-12-26".
        var last: String
    }

    private var shown: [String: Shown] = [:]

    mutating func note(_ ids: [String], day: String) {
        for id in ids where shown[id]?.last != day {
            // After its rest it begins again.
            let before = shown[id].flatMap { $0.days < Self.days ? $0.days : nil } ?? 0
            shown[id] = Shown(days: before + 1, last: day)
        }
        if shown.count > 600 { shown = shown.filter { !Self.isOver($0.value.last, day) } }
    }

    func isResting(_ id: String, day: String) -> Bool {
        guard let entry = shown[id], entry.days >= Self.days, entry.last != day else { return false }
        return !Self.isOver(entry.last, day)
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
        rest.note(ids, day: Date.now.formatted(.iso8601.year().month().day()))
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
