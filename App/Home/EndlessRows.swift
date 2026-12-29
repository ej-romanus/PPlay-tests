import Foundation
import Observation

/// The rows that Home makes by itself. There are always a few more than someone has scrolled to.
@MainActor @Observable
final class EndlessRows {
    /// One for each page of Home. They stay while the viewer goes to another page and back.
    private static var pages: [HomeKind?: EndlessRows] = [:]

    static func of(_ only: HomeKind?) -> EndlessRows {
        if let rows = pages[only] { return rows }
        let rows = EndlessRows(only: only)
        pages[only] = rows
        return rows
    }

    /// What they are made for. When that changes, they start again.
    struct Viewer: Equatable {
        var owner: String
        var watching: [AlikeTitle]
        /// The films with many stars or a heart on Letterboxd.
        var loved: [AlikeTitle] = []
        /// What they gave two thumbs or one in PPlay. That never starts the rows again: `love` adds one instead.
        var own: [AlikeTitle] = [], liked: [AlikeTitle] = []
        var taste: [String]
        var day: String
    }

    private(set) var rows: [RowMaker.Row] = []
    /// There is something to wait for below the last one.
    private(set) var hasMore = true

    /// How many come at once, and how many are left below when the next ones are asked for.
    private static let step = 5, ahead = 4

    private let only: HomeKind?
    private let make: (HomeKind?, Viewer) -> RowMaker
    @ObservationIgnored private var viewer: Viewer?
    @ObservationIgnored private var maker: RowMaker?
    @ObservationIgnored private var making: Task<Void, Never>?
    /// The place of the lowest row that can be in sight. Below it one more moves nothing that the viewer sees.
    @ObservationIgnored private var lowest: Int?

    init(only: HomeKind?, make: @escaping (HomeKind?, Viewer) -> RowMaker = { RowMaker(only: $0?.rawValue, watching: $1.watching, loved: $1.own + $1.loved, liked: $1.liked, taste: $1.taste, day: $1.day) }) {
        (self.only, self.make) = (only, make)
    }

    /// What is being watched changes all the time, and rows that go away under a finger are worse than ones from this morning.
    /// So only another day or another viewer starts them again, or hearing for the first time what someone watches or loved.
    func open(for viewer: Viewer, seen: SeenTitles) {
        let isNews = rows.count <= Self.step * 2 && (self.viewer?.watching.isEmpty == true && !viewer.watching.isEmpty
            || self.viewer?.loved.isEmpty == true && !viewer.loved.isEmpty)
        // Someone signed out of Letterboxd.
        let isGone = self.viewer?.loved.isEmpty == false && viewer.loved.isEmpty
        guard self.viewer?.owner != viewer.owner || self.viewer?.day != viewer.day || isNews || isGone else {
            if rows.isEmpty { more(seen: seen) }
            return
        }
        making?.cancel()
        (self.viewer, maker, making) = (viewer, make(only, viewer), nil)
        rows = []
        lowest = nil
        hasMore = true
        more(seen: seen)
    }

    /// This row came on screen.
    func reached(_ row: RowMaker.Row, seen: SeenTitles) {
        if let place = rows.firstIndex(where: { $0.id == row.id }) { lowest = Self.lowest(lowest, reached: place) }
        if rows.suffix(Self.ahead).contains(where: { $0.id == row.id }) { more(seen: seen) }
    }

    func more(seen: SeenTitles) {
        guard hasMore, making == nil, let maker else { return }
        making = Task { [weak self] in
            let answer = await maker.next(Self.step, seen: seen)
            guard let self, !Task.isCancelled else { return }
            making = nil
            // One of them can have come in by itself meanwhile.
            let there = Set(rows.map(\.id)), new = answer.rows.filter { !there.contains($0.id) }
            if !new.isEmpty { rows += new }
            if answer.isOver || answer.hasFailed { hasMore = false }
        }
    }

    // MARK: What the viewer loves

    /// So many of these rows fit on the tallest screen, with room to spare.
    nonisolated private static let inSight = 6

    /// - Parameter before: the lowest place until now.
    nonisolated static func lowest(_ before: Int?, reached place: Int) -> Int {
        guard let before, before > place else { return place }
        // The viewer goes back up, and there are more in sight below the one that just came.
        return min(before, place + inSight)
    }

    /// Adds a row for it to each page of Home that there is.
    /// - Parameter isStill: they haven't taken it back meanwhile.
    /// - Returns: false when nothing is known that is like it.
    static func love(_ title: AlikeTitle, seen: SeenTitles, isStill: @escaping () -> Bool) async -> Bool {
        var isThere = false
        for (only, rows) in pages where only == nil || only?.rawValue == title.type {
            if await rows.love(title, seen: seen, isStill: isStill) { isThere = true }
        }
        return isThere
    }

    func love(_ title: AlikeTitle, seen: SeenTitles, isStill: () -> Bool = { true }) async -> Bool {
        let id = HomeIdea.loved(title).id
        if rows.contains(where: { $0.id == id }) { return true }
        guard let maker, let row = await maker.row(lovedNow: title, seen: seen), isStill(), self.maker === maker else { return false }
        if !rows.contains(where: { $0.id == id }) { rows.insert(row, at: lowest.map { min($0 + 1, rows.count) } ?? 0) }
        return true
    }

    /// They took it back. A row that they may be looking at stays for today.
    static func forget(_ title: String) { for rows in pages.values { rows.forget(title) } }

    func forget(_ title: String) {
        if let place = rows.firstIndex(where: { $0.id == HomeIdea.lovedID(title) }), place > lowest ?? -1 { rows.remove(at: place) }
    }

    /// There is a connection again, or the viewer asked for it.
    func tryAgain(seen: SeenTitles) {
        guard !hasMore else { return }
        hasMore = true
        more(seen: seen)
    }
}

extension EndlessRows.Viewer {
    @MainActor init(_ core: Core, watching: [HomeKept], day: String = Date.now.formatted(.iso8601.year().month().day())) {
        owner = HomeShown.owner(email: core.account.email)
        // A title in several rows of "Because you watched" is enough, and the newest say the most.
        self.watching = watching.prefix(8).map { AlikeTitle(id: $0.title.id, type: $0.title.type, name: $0.title.name) }
        loved = Letterboxd.shared.loved
        (own, liked) = (Opinions.shared.titles(.love), Opinions.shared.titles(.like))
        let genres = watching.flatMap { AlikeGenres.usual($0.about?.genres ?? []) }, theirs = own.flatMap(\.genres).map { ($0, 2) } + liked.flatMap(\.genres).map { ($0, 1) }
        let counts = Dictionary(genres.map { ($0, 1) } + theirs, uniquingKeysWith: +)
        taste = counts.sorted { ($1.value, $0.key) < ($0.value, $1.key) }.map(\.key)
        self.day = day
    }
}
