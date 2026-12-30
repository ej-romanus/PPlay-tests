import Foundation

/// How long this copy can be opened. An app from outside the App Store carries a file from Apple that runs out, and then iOS
/// doesn't open it until a new one is installed.
enum Signing {
    /// `nil` for a copy without such a file, as on the Mac and in the simulator.
    static let end: Date? = (try? Data(contentsOf: Bundle.main.bundleURL.appending(path: "embedded.mobileprovision"))).flatMap(end)

    /// From when Home says it.
    static let notice = 14

    /// The file is a signed list. The list itself lies in it as plain text.
    static func end(in file: Data) -> Date? {
        guard let start = file.range(of: Data("<?xml".utf8)), let end = file.range(of: Data("</plist>".utf8), in: start.lowerBound..<file.endIndex) else { return nil }
        let list = try? PropertyListSerialization.propertyList(from: file[start.lowerBound..<end.upperBound], format: nil) as? [String: Any]
        return list?["ExpirationDate"] as? Date
    }

    /// `nil` while there is time enough.
    static func warning(_ end: Date?, now: Date = Date(), _ calendar: Calendar = .current) -> String? {
        guard let end else { return nil }
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: now), to: calendar.startOfDay(for: end)).day ?? 0
        guard days < notice else { return nil }
        return switch days {
        case ..<1: tr("This is its last day")
        case 1: tr("It opens until tomorrow")
        default: tr("It opens for \(count: days) more days")
        }
    }
}
