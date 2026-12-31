import Foundation

/// What a search found, with one group for each add-on and kind.
struct SearchShown: Equatable {
    struct Group: Identifiable, Equatable {
        var type: String
        var addon: String
        var name = ""
        var items: [Poster] = []
        var isLoading = false

        var id: String { "\(type)\n\(addon)" }
    }

    enum Lack { case nothingFound, failed }

    /// Those that have something, or may still get it.
    private(set) var groups: [Group] = []
    /// Why there is nothing, once that is certain.
    private(set) var lack: Lack?

    init(_ search: Search) {
        var all: [Group] = []
        for row in search.rows where !row.items.isEmpty || row.state == .loading || row.state == .waiting {
            var group = Group(type: row.type, addon: row.addon)
            let place = all.firstIndex { $0.id == group.id }
            if let place { group = all[place] }
            // An add-on can have a title in more than one of its lists.
            group.items = (group.items + row.items).unique
            group.isLoading = group.isLoading || row.state == .loading || row.state == .waiting
            if let place { all[place] = group } else { all.append(group) }
        }
        let types = Dictionary(all.map { ($0.type, 1) }, uniquingKeysWith: +)
        groups = all.map { group in
            var group = group
            let kind = TypeName.of(group.type)
            group.name = types[group.type, default: 0] > 1 ? tr("\(kind) from \(group.addon)") : kind
            return group
        }
        guard groups.isEmpty else { return }
        lack = search.state == .failed ? .failed : search.state == .empty ? .nothingFound : nil
    }

    var isDone: Bool { !groups.contains(where: \.isLoading) }

    /// All there is, when it is so little that a row for each kind would stand nearly empty. Nothing is joined before everything is there, or
    /// it would jump away under a finger.
    var few: [Poster]? {
        let all = groups.flatMap(\.items).unique
        return isDone && groups.count > 1 && all.count <= 6 ? all : nil
    }

    /// For VoiceOver.
    var spoken: String {
        let count = groups.reduce(0) { $0 + $1.items.count }
        return count == 0 ? tr("Nothing found") : tr("\(count: count) results")
    }
}

extension [Poster] {
    /// Without those that came before. Add-ons name some titles twice.
    var unique: [Poster] {
        var seen: Set<String> = []
        return filter { seen.insert($0.key).inserted }
    }
}

extension Poster {
    /// Two types can use the same id.
    var key: String { "\(type)\n\(id)" }
}
