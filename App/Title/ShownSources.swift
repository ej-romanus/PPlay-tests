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

    /// What stands first.
    enum Order: CaseIterable, Identifiable {
        case best, smallest, largest, shared

        var id: Self { self }

        var name: String {
            switch self {
            case .best: tr("Best first")
            case .smallest: tr("Smallest first")
            case .largest: tr("Largest first")
            case .shared: tr("Most shared first")
            }
        }
    }

    /// How the viewer wants to see them. Nothing of it is kept for another title.
    struct Wish: Equatable {
        var order = Order.best
        /// Only from this add-on.
        var addon: String?
        /// Only with HDR or Dolby Vision.
        var needsHDR = false

        /// "Smallest first, HDR, Home Cloud". `nil` when it is as usual.
        var name: String? {
            let parts = [order == .best ? nil : order.name, needsHDR ? "HDR" : nil, addon].compactMap { $0 }
            return parts.isEmpty ? nil : parts.joined(separator: ", ")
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

    /// Those that fit the wish, in its order. What nobody knows of a source counts as least, and what is even stays in place.
    func part(_ part: Part, _ wish: Wish) -> [SourceChoice] {
        let fitting = self.part(part).filter { (wish.addon == nil || $0.addon == wish.addon) && (!wish.needsHDR || $0.facts.picture != .plain) }
        func value(_ choice: SourceChoice) -> Int64 {
            switch wish.order {
            case .best: 0
            case .smallest: choice.facts.size.map { -$0 } ?? .min
            case .largest: choice.facts.size ?? -1
            case .shared: Int64(choice.facts.seeders ?? -1)
            }
        }
        guard wish.order != .best else { return fitting }
        let sorted = fitting.map { ($0, value($0)) }.enumerated().sorted { ($1.element.1, $0.offset) < ($0.element.1, $1.offset) }.map(\.element.0)
        // What is from another series, or can't be played here, stays last however small it is.
        func isLast(_ choice: SourceChoice) -> Bool { choice.isStray || choice.source.kind == .page || choice.source.kind == .unsupported }
        return sorted.filter { !isLast($0) } + sorted.filter(isLast)
    }

    /// The orders that make a difference.
    var orders: [Order] {
        Order.allCases.filter { order in
            switch order {
            case .best: true
            case .smallest, .largest: all.count { $0.facts.size != nil } > 1
            case .shared: all.contains { $0.facts.seeders != nil }
            }
        }
    }

    /// Whom they come from, when there is more than one.
    var addons: [String] {
        let names = Set(all.map(\.addon)).subtracting([""]).sorted()
        return names.count > 1 ? names : []
    }

    /// Some have HDR and others don't.
    var hasBothPictures: Bool { all.contains { $0.facts.picture == .plain } && all.contains { $0.facts.picture != .plain } }
}

/// What the list says about the add-ons.
enum SourceWords {
    /// "7 so far. Still asking Archive Direct."
    static func count(_ count: Int, asking: [String], isDone: Bool) -> String {
        if isDone { return tr("\(count: count) sources") }
        let names = asking.isEmpty ? tr("your add-ons") : asking.count > 2 ? tr("\(count: asking.count) add-ons") : Words.list(asking)
        return count == 0 ? tr("Asking \(names).") : tr("\(count) so far. Still asking \(names).")
    }

    /// The names of the add-ons that failed, each once.
    static func silent(_ sources: Sources) -> [String] {
        var names: [String] = []
        for group in sources.groups where group.state == .failed {
            let name = group.addon.isEmpty ? tr("An add-on") : group.addon
            if !names.contains(name) { names.append(name) }
        }
        return names
    }
}
