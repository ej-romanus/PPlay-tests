import Foundation

/// The viewer's own order of the add-ons' rows on Home, and those that they don't want there. Saved on this device.
struct HomeOrder: Codable, Equatable {
    static let key = "HomeRows"

    /// Empty for the usual order.
    var ids: [String] = []
    var hidden: Set<String> = []

    var isUsual: Bool { ids.isEmpty && hidden.isEmpty }

    init(ids: [String] = [], hidden: Set<String> = []) { (self.ids, self.hidden) = (ids, hidden) }

    init(from defaults: UserDefaults) {
        self = Saved.read(defaults.data(forKey: Self.key), like: HomeOrder(ids: ["row"], hidden: ["row"])) ?? HomeOrder()
    }

    func save(to defaults: UserDefaults) {
        if isUsual { defaults.removeObject(forKey: Self.key) } else { defaults.set(try? JSONEncoder().encode(self), forKey: Self.key) }
    }

    /// A row that is new since then comes after the one it usually comes after.
    func sorted(_ usual: [HomeShown.Row]) -> [HomeShown.Row] {
        guard !ids.isEmpty else { return usual }
        let place = Dictionary(ids.enumerated().map { ($1, $0) }, uniquingKeysWith: { first, _ in first })
        var rows = usual.filter { place[$0.id] != nil }.sorted { place[$0.id, default: 0] < place[$1.id, default: 0] }
        for (index, row) in usual.enumerated() where place[row.id] == nil {
            let before = index > 0 ? rows.firstIndex { $0.id == usual[index - 1].id } : nil
            rows.insert(row, at: before.map { $0 + 1 } ?? 0)
        }
        return rows
    }

    func shown(_ usual: [HomeShown.Row]) -> [HomeShown.Row] { sorted(usual).filter { !hidden.contains($0.id) } }

    /// - Parameter place: where it is afterwards.
    mutating func move(_ id: String, to place: Int, in usual: [HomeShown.Row]) {
        var all = sorted(usual).map(\.id)
        guard let from = all.firstIndex(of: id), all.indices.contains(place) else { return }
        all.remove(at: from)
        all.insert(id, at: place)
        // Those of an add-on that isn't there right now keep their place in case it comes back.
        ids = all + ids.filter { !all.contains($0) }
    }
}
