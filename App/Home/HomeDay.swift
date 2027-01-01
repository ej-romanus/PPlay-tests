import Foundation

/// Which day it is for Home. A new one begins at four in the morning where the viewer is, so that nobody who is still up gets another Home.
enum HomeDay {
    /// As "2026-12-26".
    static func now(_ date: Date = Date(), zone: TimeZone = .current) -> String {
        date.addingTimeInterval(-4 * 3600).formatted(Date.ISO8601FormatStyle(timeZone: zone).year().month().day())
    }
}
