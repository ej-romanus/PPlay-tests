import Foundation

/// How the page of what someone has watched puts numbers and months into words.
enum PastWords {
    /// A number, and what it counts.
    struct Figure: Equatable, Identifiable {
        var number: String
        var name: String

        var id: String { name }
    }

    /// The months of the list, each with what was last watched in it.
    struct Month: Identifiable, Equatable {
        /// "2026-12", or empty for what has no date.
        var id: String
        var name: String
        var titles: [WatchedPast.Entry]
    }

    /// The time first. A nought says nothing, so it isn't there.
    static func figures(_ past: WatchedPast) -> [Figure] {
        let minutes = Int(past.seconds / 60), hours = minutes / 60
        let time = hours > 0 ? figure(hours, "hour") : figure(minutes, "minute")
        return [time, figure(past.films, "film"), past.series > 0 ? Figure(number: past.series.formatted(), name: "series") : nil].compactMap { $0 }
    }

    private static func figure(_ number: Int, _ name: String) -> Figure? {
        number > 0 ? Figure(number: number.formatted(), name: number == 1 ? name : name + "s") : nil
    }

    /// As many days as the hours are, once that is worth saying: "That is 8 days and 20 hours."
    static func days(_ seconds: TimeInterval) -> String? {
        let hours = Int(seconds / 3600), (days, rest) = hours.quotientAndRemainder(dividingBy: 24)
        guard days > 0 else { return nil }
        func count(_ number: Int, _ name: String) -> String? { number > 0 ? "\(number.formatted()) \(name)\(number == 1 ? "" : "s")" : nil }
        return "That is " + [count(days, "day"), count(rest, "hour")].compactMap { $0 }.joined(separator: " and ") + "."
    }

    /// Below a poster: "31 h" or "48 min".
    static func time(_ seconds: TimeInterval) -> String? {
        let minutes = Int((seconds / 60).rounded())
        guard minutes > 0 else { return nil }
        return minutes >= 600 ? "\((minutes / 60).formatted()) h" : HomeWords.length(minutes)
    }

    /// The list comes in order, so the months do too.
    static func months(_ titles: [WatchedPast.Entry], calendar: Calendar = .current) -> [Month] {
        var months: [Month] = []
        for title in titles {
            let parts = title.last.map { calendar.dateComponents([.year, .month], from: $0) }
            let id = parts.map { "\($0.year ?? 0)-\($0.month ?? 0)" } ?? ""
            if months.last?.id == id { months[months.count - 1].titles.append(title) }
            else { months.append(Month(id: id, name: title.last.map { name($0, calendar) } ?? "Some time ago", titles: [title])) }
        }
        return months
    }

    private static func name(_ date: Date, _ calendar: Calendar) -> String {
        var style = Date.FormatStyle.dateTime.month(.wide).year()
        (style.calendar, style.timeZone) = (calendar, calendar.timeZone)
        return date.formatted(style)
    }
}
