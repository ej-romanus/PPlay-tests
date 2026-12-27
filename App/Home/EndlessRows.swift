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

    init(only: HomeKind?, make: @escaping (HomeKind?, Viewer) -> RowMaker = { RowMaker(only: $0?.rawValue, watching: $1.watching, loved: $1.loved, taste: $1.taste, day: $1.day) }) {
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
        hasMore = true
        more(seen: seen)
    }

    /// This row came on screen.
    func reached(_ row: RowMaker.Row, seen: SeenTitles) {
        if rows.suffix(Self.ahead).contains(where: { $0.id == row.id }) { more(seen: seen) }
    }

    func more(seen: SeenTitles) {
        guard hasMore, making == nil, let maker else { return }
        making = Task { [weak self] in
            let answer = await maker.next(Self.step, seen: seen)
            guard let self, !Task.isCancelled else { return }
            making = nil
            if !answer.rows.isEmpty { rows += answer.rows }
            if answer.isOver || answer.hasFailed { hasMore = false }
        }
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
        let genres = watching.flatMap { AlikeGenres.usual($0.about?.genres ?? []) }, counts = Dictionary(genres.map { ($0, 1) }, uniquingKeysWith: +)
        taste = counts.sorted { ($1.value, $0.key) < ($0.value, $1.key) }.map(\.key)
        self.day = day
    }
}
