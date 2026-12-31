import Foundation

/// The orders that the library can have. The core has the first one, and forgets which was chosen. The others are made here, out of the whole
/// library, so that the same titles always come out the same.
enum LibraryOrder: String, CaseIterable, Sendable {
    case lastWatched, added, name, nameReversed, timesWatched

    /// Saved on this device.
    static let key = "LibraryOrder"

    static var saved: LibraryOrder { UserDefaults.standard.string(forKey: key).flatMap(LibraryOrder.init(rawValue:)) ?? .lastWatched }

    var words: String {
        switch self {
        case .lastWatched: tr("Last watched")
        case .added: tr("Recently added")
        case .name: tr("A to Z")
        case .nameReversed: tr("Z to A")
        case .timesWatched: tr("Most watched")
        }
    }

    /// - Parameter titles: all of them in the core's order, the last watched first.
    func sorted(_ titles: [KeptTitle]) -> [KeptTitle] {
        switch self {
        case .lastWatched: titles
        case .added: titles.sorted { ($1.added ?? 0, $0.id) < ($0.added ?? 0, $1.id) }
        case .name: Self.byName(titles)
        case .nameReversed: Self.byName(titles).reversed()
        case .timesWatched: titles.enumerated().sorted { ($1.element.times ?? 0, $0.offset) < ($0.element.times ?? 0, $1.offset) }.map(\.element)
        }
    }

    /// There can be thousands of them, so this is done out of the way.
    static func sorted(_ titles: [KeptTitle], by order: LibraryOrder) async -> [KeptTitle] {
        await Task.detached(priority: .userInitiated) { order.sorted(titles) }.value
    }

    /// "The Glass Regent" stands under G.
    private static func byName(_ titles: [KeptTitle]) -> [KeptTitle] {
        let named = titles.map { title in
            let words = SearchName(title.name).words
            return (title: title, name: words.isEmpty ? title.name : words.joined(separator: " "))
        }
        return named.sorted { one, other in
            switch one.name.localizedStandardCompare(other.name) {
            case .orderedAscending: true
            case .orderedDescending: false
            case .orderedSame: one.title.id < other.title.id
            }
        }.map(\.title)
    }
}
