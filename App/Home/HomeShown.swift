import Foundation

/// What Home shows. It is saved, so that the next launch opens with it.
struct HomeShown: Codable, Equatable {
    struct Row: Codable, Identifiable, Equatable {
        /// The core's own, which stays the same from launch to launch.
        var id: String
        var name: String
        var type: String
        /// Empty while it loads for the first time.
        var items: [Poster]
        /// Where the core has it. `nil` for one that is only remembered.
        var place: Int?
        /// Nobody has asked for it yet.
        var isWaiting = false

        /// Files rather than films, such as what lies in an account for torrents. They have no pictures worth a place further up.
        var isFiles: Bool { type.lowercased() == "other" }

        /// By the name that `HomeWords` gave it.
        var isPopular: Bool { ["popular films", "popular movies", "popular series", "popular shows"].contains(name.lowercased()) || name == HomeWords.row("Popular", type: type) }
    }

    static let current = 1
    static let guest = "guest"
    /// How many of the titles being watched have a still, which has to be asked for.
    static let stills = 12
    /// How many posters can be the featured one, because not every title has a wide picture.
    static let candidates = 5

    var version = Self.current
    var owner = Self.guest
    var rows: [Row] = []
    var kept: [KeptTitle] = []
    var about: [About] = []
    /// The large one at the top.
    var featured: TitleRef?
    /// The row it was picked from. It stays that one for this launch, also when an earlier row comes in later.
    var lead: String?
    /// An add-on gives sources.
    var canPlay = false
    /// What waits in the library. Older versions didn't save it.
    var toWatch: [Poster]?
    /// The large one is new to the viewer, by their own choice.
    var leadsWithNew: Bool?
}

/// What the core says at this moment.
struct HomeNow: Equatable {
    /// `nil` while someone is signing in.
    var owner: String?
    var board: [BoardRow] = []
    var kept: [KeptTitle] = []
    var toWatch: [KeptTitle] = []
    var about: [About] = []
    var givesRows = true
    /// More than what everyone begins with.
    var givesSources = true
    var isOffline = false
    /// The kinds that the viewer looked at alone since the app started.
    var alone: Set<HomeKind> = []
    /// The viewer's own.
    var order = HomeOrder()
    /// The ids of what they aren't interested in.
    var unwanted: Set<String> = []
}

extension HomeShown {
    /// - Parameter before: what was on screen or was saved. It fills in for what is still loading and for what failed.
    init(_ now: HomeNow, before: HomeShown?) {
        owner = now.owner ?? before?.owner ?? Self.guest
        let before = before?.owner == owner ? before : nil
        rows = Self.without(now.unwanted, now.order.shown(Self.usual(now, before?.rows ?? [])))
        kept = now.kept
        toWatch = now.order.showsLibrary ? now.toWatch.map(Poster.init) : []
        leadsWithNew = now.order.leadsWithNew
        canPlay = now.givesSources
        // A row of files isn't featured only because it came in before the films.
        let canLead = rows.contains { !$0.isFiles } ? rows.filter { !$0.isFiles } : rows
        let filled = canLead.filter { !$0.items.isEmpty }.map(\.id)
        lead = before?.lead.flatMap { filled.contains($0) ? $0 : nil } ?? filled.first
        about = wanted(alone: now.alone).compactMap { Self.about($0, now.about, before?.about ?? []) }
        featured = pickFeatured()
    }

    /// In the order that they have without one of the viewer's own: files come last.
    private static func usual(_ now: HomeNow, _ before: [Row]) -> [Row] {
        let all = rows(now, before)
        return all.filter { !$0.isFiles } + all.filter(\.isFiles)
    }

    /// Everything that Home could have.
    @MainActor static func usual(_ core: Core) -> [Row] { HomeNow(core).map { usual($0, []) } ?? [] }

    private static func rows(_ now: HomeNow, _ before: [Row]) -> [Row] {
        if now.board.isEmpty {
            guard now.givesRows else { return [] }
            return before.filter { !$0.items.isEmpty }.map { Row(id: $0.id, name: $0.name, type: $0.type, items: $0.items) }
        }
        let known = Dictionary(before.map { ($0.id, $0.items) }, uniquingKeysWith: { first, _ in first })
        func plain(_ row: BoardRow) -> String { row.name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() }
        let kinds = Dictionary(grouping: now.board, by: plain).mapValues { Set($0.map(\.type)).count }
        return now.board.enumerated().compactMap { place, row in
            var items = known[row.id] ?? []
            switch row.state {
            case .waiting, .loading: break
            case .failed: if items.isEmpty { return nil }
            case .ready, .empty:
                items = unique(row.items)
                if items.isEmpty { return nil }
            }
            return Row(id: row.id, name: HomeWords.row(row.name, type: row.type, isShared: kinds[plain(row), default: 0] > 1), type: row.type, items: items, place: place,
                       isWaiting: row.state == .waiting)
        }
    }

    /// A row that had nothing else goes. One that is empty because it still loads stays.
    private static func without(_ unwanted: Set<String>, _ rows: [Row]) -> [Row] {
        guard !unwanted.isEmpty else { return rows }
        return rows.compactMap { row in
            guard row.items.contains(where: { unwanted.contains($0.id) }) else { return row }
            var row = row
            row.items.removeAll { unwanted.contains($0.id) }
            return row.items.isEmpty ? nil : row
        }
    }

    /// Add-ons sometimes name a title twice in a row.
    private static func unique(_ items: [Poster]) -> [Poster] {
        var seen: Set<String> = []
        return items.filter { seen.insert($0.id).inserted }
    }

    private static func about(_ title: Described, _ now: [About], _ before: [About]) -> About? {
        let live = now.first { $0.id == title.id && $0.type == title.type }
        let old = before.first { $0.id == title.id && $0.type == title.type && $0.state == .ready }
        if var live, live.state == .ready {
            if live.video == nil, let video = old?.video, video.id == title.video { live.video = video }
            return live
        }
        guard var old else { return live }
        if let live { old.inLibrary = live.inLibrary }
        return old
    }

    /// The posters the featured title is picked from when nothing is being watched, or the viewer wants a new one.
    private var posters: ArraySlice<Poster> {
        // What someone is in the middle of is nothing new.
        let items = (rows.first { $0.id == lead }?.items ?? []).filter { poster in !kept.contains { $0.id == poster.id } }
        return items.prefix(Self.candidates)
    }

    private var picksNew: Bool { kept.isEmpty || leadsWithNew == true && !posters.isEmpty }

    /// The titles Home wants to know more about, also for each kind that is shown alone.
    func wanted(alone kinds: Set<HomeKind> = []) -> [Described] {
        var wanted = kept.prefix(Self.stills).map { Described(type: $0.type, id: $0.id, video: $0.video) }
        if picksNew {
            wanted += posters.map { Described(type: $0.type, id: $0.id) }.filter { title in !wanted.contains { $0.id == title.id && $0.type == title.type } }
        }
        for kind in HomeKind.allCases where kinds.contains(kind) {
            wanted += only(kind).wanted().filter { title in !wanted.contains { $0.id == title.id && $0.type == title.type } }
        }
        // Beside the featured one, so everything else comes first.
        if !picksNew {
            wanted += posters.map { Described(type: $0.type, id: $0.id) }.filter { title in !wanted.contains { $0.id == title.id && $0.type == title.type } }
        }
        return wanted
    }

    /// Films or series alone, with a featured title of their own.
    func only(_ kind: HomeKind) -> HomeShown {
        var part = self
        part.rows = rows.filter { $0.type == kind.rawValue }
        part.kept = kept.filter { $0.type == kind.rawValue }
        part.toWatch = toWatch?.filter { $0.type == kind.rawValue }
        part.lead = part.rows.contains { $0.id == lead } ? lead : part.rows.first { !$0.items.isEmpty }?.id
        part.featured = part.pickFeatured()
        return part
    }

    func about(type: String, id: String) -> About? { about.first { $0.id == id && $0.type == type } }

    private func pickFeatured() -> TitleRef? {
        if !picksNew, let first = kept.first {
            var title = HomeKept(title: first).next
            title.background = about(type: first.type, id: first.id)?.background
            return title
        }
        let poster = posters.first { !hasNoPicture($0) } ?? posters.first
        guard let poster else { return nil }
        var title = TitleRef(poster)
        title.background = about(type: poster.type, id: poster.id)?.background
        return title
    }

    /// Known for sure, so that the first poster isn't passed over while its answer is on the way.
    private func hasNoPicture(_ poster: Poster) -> Bool {
        guard let about = about(type: poster.type, id: poster.id) else { return false }
        return switch about.state {
        case .ready: about.background == nil
        case .empty, .failed: true
        case .waiting, .loading: false
        }
    }

    // MARK: For the screen

    /// The rows that the Top 10 takes the place of: what is most popular, once for films and once for series.
    static func ranked(_ rows: [Row]) -> Set<String> {
        Set(HomeKind.allCases.compactMap { kind in
            rows.first { $0.type == kind.rawValue && $0.isPopular && ($0.items.isEmpty || $0.items.count >= 10) }?.id
        })
    }

    /// Where the core has the next rows below this one that nobody has asked for yet, in the order in which they are on the page.
    /// - Parameter id: `nil` for those at the top.
    static func ahead(of id: String?, in rows: [Row], count: Int = 2) -> [Int] {
        let below = id.map { id in rows.drop { $0.id != id }.dropFirst() } ?? rows[...]
        return below.prefix(count).filter(\.isWaiting).compactMap(\.place)
    }

    /// The featured title doesn't come first below itself again, unless it has a number there.
    var rowsBelow: [Row] {
        guard picksNew, let featured, let first = rows.firstIndex(where: { $0.id == lead }), rows[first].items.count > 1,
              !Self.ranked(rows).contains(rows[first].id) else { return rows }
        var rows = rows
        rows[first].items.removeAll { $0.id == featured.id && $0.type == featured.type }
        return rows
    }

    var keptCards: [HomeKept] { kept.map { HomeKept(title: $0, about: about(type: $0.type, id: $0.id)) } }

    var featuredCard: HomeFeatured? {
        featured.map { featured in
            HomeFeatured(title: featured, about: about(type: featured.type, id: featured.id), kept: kept.first { $0.id == featured.id && $0.type == featured.type }.map { HomeKept(title: $0) })
        }
    }

    /// What one can turn to beside the featured title. Each is only there once everything about it is, so that it never comes in empty.
    /// Nothing of this is saved by itself, as it follows from the rows and from what is known of their titles.
    var otherCards: [HomeFeatured] {
        guard let featured else { return [] }
        return posters.compactMap { poster in
            guard poster.id != featured.id, let about = about(type: poster.type, id: poster.id), about.state == .ready, let background = about.background else { return nil }
            var title = TitleRef(poster)
            title.background = background
            return HomeFeatured(title: title, about: about)
        }
    }

    // MARK: Saving

    /// Without what only counts for this launch.
    var lasting: HomeShown {
        var saved = self
        saved.rows = rows.filter { !$0.items.isEmpty }.map { Row(id: $0.id, name: $0.name, type: $0.type, items: $0.items) }
        saved.lead = nil
        saved.about = about.filter { $0.state == .ready }
        return saved
    }

    /// `nil` for a file that is missing, damaged or from another version.
    init?(file: URL) {
        guard let data = try? Data(contentsOf: file), let saved = try? JSONDecoder().decode(HomeShown.self, from: data),
              saved.version == Self.current else { return nil }
        self = saved
    }

    func write(to file: URL) throws {
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try JSONEncoder().encode(self).write(to: file, options: .atomic)
    }

    /// Tells accounts apart without writing down whose it is.
    static func owner(email: String?) -> String {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in (email ?? "").lowercased().utf8 { hash = (hash ^ UInt64(byte)) &* 0x100_0000_01b3 }
        return "account-" + String(hash, radix: 16)
    }
}
