/// The order in which the list of sources shows them. What comes in while someone reads goes to the end, so that nothing
/// moves under a finger.
struct ShownSources: Equatable {
    enum Part: String, CaseIterable, Identifiable {
        case all = "All", p8K = "8K", p4K = "4K", p1080 = "1080p", smaller = "Smaller"

        var id: Self { self }

        func has(_ quality: SourceFacts.Quality) -> Bool {
            switch self {
            case .all: true
            case .p8K: quality == .p8K
            case .p4K: quality == .p4K
            case .p1080: quality == .p1080
            case .smaller: quality < .p1080 && quality != .unknown
            }
        }
    }

    private(set) var all: [SourceChoice] = []

    /// - Parameters:
    ///   - listed: every source there is now, the best first.
    ///   - isDone: no add-on is still being asked, so what is missing is gone.
    mutating func take(_ listed: [SourceChoice], isDone: Bool) {
        let now = Dictionary(listed.map { ($0.id, $0) }) { first, _ in first }, shown = Set(all.map(\.id))
        all = all.compactMap { now[$0.id] ?? (isDone ? nil : $0) } + listed.filter { !shown.contains($0.id) }
    }

    /// Puts the best first again. For when the viewer asked for another part of the list.
    mutating func sort(like listed: [SourceChoice]) {
        let places = Dictionary(listed.enumerated().map { ($0.element.id, $0.offset) }) { first, _ in first }
        all = all.enumerated().sorted { (places[$0.element.id] ?? .max, $0.offset) < (places[$1.element.id] ?? .max, $1.offset) }.map(\.element)
    }

    /// 8K is rare, so it is only offered when there is some.
    var parts: [Part] { Part.allCases.filter { $0 != .p8K || all.contains { $0.facts.quality == .p8K } } }

    func part(_ part: Part) -> [SourceChoice] { all.filter { part.has($0.facts.quality) } }
}

/// What the list says about the add-ons.
enum SourceWords {
    /// "7 so far. Still asking Archive Direct."
    static func count(_ count: Int, asking: [String], isDone: Bool) -> String {
        if isDone { return count == 1 ? "1 source" : "\(count) sources" }
        let names = asking.isEmpty ? "your add-ons" : asking.count > 2 ? "\(asking.count) add-ons" : asking.joined(separator: " and ")
        return count == 0 ? "Asking \(names)." : "\(count) so far. Still asking \(names)."
    }

    /// The names of the add-ons that failed, each once.
    static func silent(_ sources: Sources) -> [String] {
        var names: [String] = []
        for group in sources.groups where group.state == .failed {
            let name = group.addon.isEmpty ? "An add-on" : group.addon
            if !names.contains(name) { names.append(name) }
        }
        return names
    }
}
