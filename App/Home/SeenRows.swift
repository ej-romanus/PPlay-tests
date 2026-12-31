import Foundation

/// Keeps the rows of Home where they were seen. Some come in late, such as those that Home makes by itself or what is coming this week, and
/// one that came in above what somebody looks at would move everything under their finger. So a late one goes below the lowest row that was in sight.
///
/// Nothing is drawn again when this changes.
@MainActor
final class SeenRows {
    /// Every row down to the lowest that was in sight, in the order in which they stood.
    private var ids: [String] = []
    private var inSight: Set<String> = []
    /// The viewer's own order of the rows, which `ids` are from.
    private var arranged = HomeOrder()

    /// Where the rows stand now.
    /// - Parameter usual: where they would stand if all of them had been there from the start.
    func order(_ usual: [String], arranged: HomeOrder) -> [String] { arranged == self.arranged ? Self.order(usual, seen: ids) : usual }

    nonisolated static func order(_ usual: [String], seen: [String]) -> [String] {
        let there = Set(usual), kept = seen.filter(there.contains), above = Set(kept)
        return kept + usual.filter { !above.contains($0) }
    }

    /// - Parameter now: the order in which they stand.
    func came(_ id: String, in now: [String], arranged: HomeOrder) {
        if arranged != self.arranged { (self.arranged, ids) = (arranged, []) }
        inSight.insert(id)
        guard let lowest = now.lastIndex(where: inSight.contains), !ids.contains(now[lowest]) else { return }
        ids = Array(now[...lowest])
    }

    func left(_ id: String) { inSight.remove(id) }

    /// The viewer asked for something new, and stands at the top.
    func startAgain() { ids = [] }
}
