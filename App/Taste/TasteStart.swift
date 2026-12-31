import Foundation

/// What nearly everyone likes, for someone of whom nothing is known yet: sixty films and sixty series of twelve kinds each, chosen by hand.
struct TasteStart: Sendable {
    static let shared = TasteStart(Bundle.main.url(forResource: "TasteStart", withExtension: "json").flatMap { try? Data(contentsOf: $0) })

    /// The ids of each kind, by "movie" and "series".
    let kinds: [String: [String: [String]]]

    /// - Parameter file: the names in it are only for whoever reads it.
    init(_ file: Data?) {
        let read = file.flatMap { try? JSONDecoder().decode([String: [String: [String: String]]].self, from: $0) } ?? [:]
        kinds = read.mapValues { $0.mapValues { $0.keys.sorted() } }
    }

    /// One of each kind before there is a second one of any, in another order each day.
    func ids(_ type: String, day: String) -> [String] {
        var dice = Dice(day + "/start/" + type)
        let kinds = (kinds[type] ?? [:]).sorted { $0.key < $1.key }.map { $0.value.shuffled(using: &dice) }.shuffled(using: &dice)
        return (0..<(kinds.map(\.count).max() ?? 0)).flatMap { place in kinds.compactMap { $0.indices.contains(place) ? $0[place] : nil } }
    }
}
