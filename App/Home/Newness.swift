import Foundation

/// Whether a title came out so short a while ago that its poster says so.
@MainActor
enum Newness {
    private static let days = 45
    /// The first and the last day that count, both as "2026-03-08", and when that was worked out. Rows ask for each of their
    /// posters, and dates in this form can be compared as they are.
    private static var span: (first: String, last: String, at: Date)?

    static func isNew(_ day: String?) -> Bool {
        guard let day else { return false }
        if span.map({ abs($0.at.timeIntervalSinceNow) > 60 * 60 }) ?? true {
            let now = Date(), span = self.span(at: now)
            self.span = (span.first, span.last, now)
        }
        return span.map { isNew(day, first: $0.first, last: $0.last) } ?? false
    }

    static func isNew(_ day: String, first: String, last: String) -> Bool { day >= first && day <= last }

    static func span(at now: Date) -> (first: String, last: String) {
        let style = Date.ISO8601FormatStyle(timeZone: .gmt).year().month().day()
        return (now.addingTimeInterval(-Double(days) * 24 * 60 * 60).formatted(style), now.formatted(style))
    }
}
