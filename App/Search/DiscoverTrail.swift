import Foundation

/// The way back to a list. The core only knows the choices that belong to the list it has open, so after another page used
/// it, the choices before the last one have to be made again.
enum DiscoverTrail {
    /// - Parameter open: opens a choice, or the first list for `nil`. False if the core doesn't know it.
    @MainActor static func follow(_ trail: [String], open: @MainActor (String?) async -> Bool) async {
        var last = await enter(trail, open)
        if last == nil {
            guard await open(nil) else { return }
            last = await enter(trail, open)
        }
        guard let last else { return }
        for choice in trail[(last + 1)...] {
            guard await open(choice) else { return }
        }
    }

    /// As far along as the core can start.
    @MainActor private static func enter(_ trail: [String], _ open: @MainActor (String?) async -> Bool) async -> Int? {
        for place in trail.indices.reversed() {
            if await open(trail[place]) { return place }
        }
        return nil
    }
}

extension Discover {
    /// - Parameter before: the trail to what is open now.
    func trail(to choice: String, after before: [String]) -> [String] {
        if types.contains(where: { $0.id == choice }) { return [choice] }
        let type = types.first(where: \.selected).map { [$0.id] } ?? []
        if catalogues.contains(where: { $0.id == choice }) { return type + [choice] }
        let list = type + (catalogues.first(where: \.selected).map { [$0.id] } ?? [])
        // One option takes the place of another. With more filters, an option is only known beside those of the others.
        let options = filters.count < 2 || !before.starts(with: list) ? [] : Array(before.dropFirst(list.count))
        return list + options + [choice]
    }
}
