import Foundation

/// How the viewer wants Home: the order of the add-ons' rows, those that they don't want there, and what else it shows. Saved on
/// this device.
struct HomeOrder: Codable, Equatable {
    static let key = "HomeRows"

    /// Empty for the usual order.
    var ids: [String] = []
    var hidden: Set<String> = []
    /// The large card at the top has something new, instead of what the viewer was watching.
    var leadsWithNew = false
    /// What waits in the library has a row.
    var showsLibrary = true
    /// The next episodes of the viewer's series have a row.
    var showsComing = true
    /// PPlay adds rows of its own between and below those of the add-ons.
    var showsMade = true

    var isUsual: Bool { self == HomeOrder() }
    var hasUsualRows: Bool { ids.isEmpty && hidden.isEmpty }

    init(ids: [String] = [], hidden: Set<String> = [], leadsWithNew: Bool = false, showsLibrary: Bool = true, showsComing: Bool = true,
         showsMade: Bool = true) {
        (self.ids, self.hidden, self.leadsWithNew) = (ids, hidden, leadsWithNew)
        (self.showsLibrary, self.showsComing, self.showsMade) = (showsLibrary, showsComing, showsMade)
    }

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
