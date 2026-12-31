import Foundation
import Observation

/// The lists that the viewer has kept, the newest first. Saved on this device.
@MainActor @Observable
final class KeptLists {
    static let shared = KeptLists()
    static let key = "KeptLists"
    static let most = 30

    private(set) var lists: [TitleList]
    @ObservationIgnored private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        lists = Saved.list(defaults.data(forKey: Self.key), like: TitleList(path: "", name: ""), needed: ["path"]).values
    }

    func holds(_ list: TitleList) -> Bool { lists.contains { $0.path == list.path } }

    /// In or out.
    func toggle(_ list: TitleList) {
        let others = lists.filter { $0.path != list.path }
        lists = others.count == lists.count ? Array(([list] + others).prefix(Self.most)) : others
        if lists.isEmpty { defaults.removeObject(forKey: Self.key) } else { defaults.set(try? JSONEncoder().encode(lists), forKey: Self.key) }
    }
}
