import Foundation

/// How long this copy can be opened. An app from outside the App Store carries a file from Apple that runs out, and then iOS
/// doesn't open it until a new one is installed.
enum Signing {
    /// What the file says of its own time.
    struct Term: Equatable {
        var end: Date
        /// `nil` if it doesn't say when it was made.
        var begin: Date?

        /// How many days before the end Home says it. With a free Apple account all of it is a week, and a warning that is always there
        /// is soon passed over.
        var notice: Int {
            guard let begin else { return 14 }
            return min(14, max(2, Int(end.timeIntervalSince(begin) / 86_400) / 5))
        }
    }

    /// `nil` for a copy without such a file, as on the Mac and in the simulator.
    static let term: Term? = (try? Data(contentsOf: Bundle.main.bundleURL.appending(path: "embedded.mobileprovision"))).flatMap(term)

    /// The file is a signed list. The list itself lies in it as plain text.
    static func term(in file: Data) -> Term? {
        guard let start = file.range(of: Data("<?xml".utf8)), let end = file.range(of: Data("</plist>".utf8), in: start.lowerBound..<file.endIndex) else { return nil }
        let list = try? PropertyListSerialization.propertyList(from: file[start.lowerBound..<end.upperBound], format: nil) as? [String: Any]
        return (list?["ExpirationDate"] as? Date).map { Term(end: $0, begin: list?["CreationDate"] as? Date) }
    }

    /// The days that are left, if Home is to say it.
    /// - Parameter closed: when the viewer last took the card away. It comes back three days before the end, on the day before it and on the last.
    static func warning(_ term: Term?, closed: Date? = nil, now: Date = Date(), _ calendar: Calendar = .current) -> Int? {
        guard let term else { return nil }
        func left(on day: Date) -> Int { calendar.dateComponents([.day], from: calendar.startOfDay(for: day), to: calendar.startOfDay(for: term.end)).day ?? 0 }
        let days = left(on: now)
        guard days <= term.notice else { return nil }
        // It was another copy's, if that was before this one had anything to say.
        guard days > 0, let closed = closed.map(left), closed <= term.notice else { return days }
        return [3, 1].contains { days <= $0 && $0 < closed } ? days : nil
    }

    static func words(_ days: Int) -> String {
        switch days {
        case ..<1: tr("PPlay stops opening today")
        case 1: tr("PPlay stops opening tomorrow")
        default: tr("PPlay stops opening in \(count: days) days")
        }
    }
}
