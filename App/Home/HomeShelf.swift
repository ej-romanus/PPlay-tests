import Foundation
import Observation

/// What one page of Home shows: everything, or films or series alone. Each property changes only when that part of the page does.
@MainActor @Observable
final class HomePart {
    fileprivate(set) var featured: HomeFeatured?
    /// Beside it, for a finger to turn to.
    fileprivate(set) var others: [HomeFeatured] = []
    fileprivate(set) var kept: [HomeKept] = []
    fileprivate(set) var rows: [HomeShown.Row] = []
    /// Waits in the library.
    fileprivate(set) var toWatch: [Poster] = []

    var isEmpty: Bool { featured == nil && kept.isEmpty && rows.isEmpty }

    fileprivate func show(_ next: HomeShown) {
        if next.featuredCard != featured { featured = next.featuredCard }
        if next.otherCards != others { others = next.otherCards }
        if next.keptCards != kept { kept = next.keptCards }
        if next.rowsBelow != rows { rows = next.rowsBelow }
        if next.toWatch ?? [] != toWatch { toWatch = next.toWatch ?? [] }
    }
}

/// Decides what Home shows, from the core and from what was saved last time.
@MainActor @Observable
final class HomeShelf {
    enum State: Equatable {
        /// For the very first time, with nothing to show yet.
        case loading
        case showing
        /// There is nothing to show, and nothing on the way.
        case offline, failed, empty
    }

    static let shared: HomeShelf = {
        #if DEBUG
        if CoreNetwork.isDemo { return HomeShelf(file: CoreNetwork.demoFolder.appending(path: "Home.json")) }
        #endif
        return HomeShelf(file: .appCaches.appending(path: "Home.json"))
    }()

    private(set) var state = State.loading
    private let whole = HomePart(), films = HomePart(), series = HomePart()
    /// An add-on gives sources. Without one there is only something to read.
    private(set) var canPlay = true
    private(set) var order: HomeOrder
    var featured: HomeFeatured? { whole.featured }
    var rows: [HomeShown.Row] { whole.rows }

    @ObservationIgnored private let file: URL
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private var shown: HomeShown?
    @ObservationIgnored private var saved: HomeShown?
    @ObservationIgnored private var saving: Task<Void, Never>?
    @ObservationIgnored private var core: Core?
    @ObservationIgnored private var latest: HomeNow?
    @ObservationIgnored private var alone: Set<HomeKind> = []
    @ObservationIgnored private var described: [Described] = []
    /// Of the title that a pointer rests on, or of those in front of the viewer.
    @ObservationIgnored private var more: [Described] = []
    @ObservationIgnored private var hasOpenedBoard = false
    /// The first rows were asked for, before the page has them in sight.
    @ObservationIgnored private var hasAskedForRows = false
    @ObservationIgnored private var wasOffline = false
    /// A film lies over Home. Each pause changes the library, just when the controls should answer at once, and nobody sees Home then.
    @ObservationIgnored var isCovered = false {
        didSet {
            guard !isCovered, isDue else { return }
            isDue = false
            look()
        }
    }
    /// Something changed under the film.
    @ObservationIgnored private var isDue = false

    /// One write after another.
    private static let disk = DispatchQueue(label: "com.pplay.home", qos: .utility)

    init(file: URL, defaults: UserDefaults = .standard) {
        (self.file, self.defaults, order) = (file, defaults, HomeOrder(from: defaults))
        saved = HomeShown(file: file)
        shown = saved
        if let saved { show(saved) }
        if featured != nil { state = .showing }
    }

    // MARK: From the core

    func follow(_ core: Core) {
        guard self.core !== core else { return }
        self.core = core
        look()
    }

    /// Looks again after each change. Changes come in bursts, and are then read once.
    private func look() {
        guard let core else { return }
        let now = withObservationTracking { HomeNow(core) } onChange: { [weak self] in
            Task { @MainActor in
                guard let self else { return }
                if self.isCovered { self.isDue = true } else { self.look() }
            }
        }
        if let now { take(now) }
    }

    func part(_ only: HomeKind?) -> HomePart {
        switch only {
        case nil: whole
        case .films: films
        case .series: series
        }
    }

    /// The viewer went to films or series alone, whose featured title nobody has asked about yet.
    func look(into kind: HomeKind) {
        if alone.insert(kind).inserted, let latest { take(latest) }
    }

    private func take(_ now: HomeNow) {
        var now = now
        (now.alone, now.order) = (alone, order)
        latest = now
        let next = HomeShown(now, before: shown)
        if let shown, shown.owner != next.owner { forget() }
        if next != shown {
            shown = next
            show(next)
        }
        let state = Self.state(next, now)
        if state != self.state { self.state = state }

        if now.board.isEmpty, !hasOpenedBoard {
            hasOpenedBoard = true
            core?.send(.openBoard)
        }
        if !hasAskedForRows, next.rows.contains(where: { $0.place != nil }) {
            hasAskedForRows = true
            for place in HomeShown.ahead(of: nil, in: next.rows, count: 3) { core?.send(.showRows(from: place, to: place)) }
        }
        // The core asks for failed rows again by itself once there is a connection, but not when only a title's details failed.
        if wasOffline, !now.isOffline, now.about.contains(where: { $0.state == .failed }), !now.board.contains(where: { $0.state == .failed }) {
            core?.refresh()
        }
        wasOffline = now.isOffline
        describe()
        save()
    }

    private static func state(_ shown: HomeShown, _ now: HomeNow) -> State {
        if shown.featured != nil { return .showing }
        if !shown.rows.isEmpty || now.board.isEmpty && now.givesRows { return .loading }
        if now.isOffline { return .offline }
        return now.board.contains { $0.state == .failed } ? .failed : .empty
    }

    private func show(_ next: HomeShown) {
        whole.show(next)
        films.show(next.only(.films))
        series.show(next.only(.series))
        if next.canPlay != canPlay { canPlay = next.canPlay }
    }

    /// One more title than Home itself needs to know about. The answer is among the core's `about`.
    func tellMore(about title: Described) { tellMore(about: [title]) }

    func tellMore(about titles: [Described]) {
        more = titles
        describe()
    }

    /// Once more for those that failed. The core only asks again for what it had let go of.
    func askAgain(about ids: Set<String>) {
        guard described.contains(where: { ids.contains($0.id) }) else { return }
        core?.send(.describe(titles: described.filter { !ids.contains($0.id) }))
        core?.send(.describe(titles: described))
    }

    private func describe() {
        var wanted = shown?.wanted(alone: alone) ?? []
        wanted += more.filter { title in !wanted.contains { $0.id == title.id && $0.type == title.type } }
        guard !wanted.isEmpty, wanted != described else { return }
        described = wanted
        core?.send(.describe(titles: wanted))
    }

    // MARK: Asked for by the viewer

    func arrange(_ order: HomeOrder) {
        self.order = order
        order.save(to: defaults)
        if let latest { take(latest) }
    }

    func refresh() {
        guard let core, core.phase == .ready else { return }
        core.refresh()
        Task { await Charts.shared.look(again: true) }
    }

    /// Waits for the rows too, for as long as someone likes to look at a spinner.
    func refreshAndWait() async {
        refresh()
        for _ in 0..<30 {
            do { try await Task.sleep(for: .milliseconds(200)) } catch { return }
            guard let core, core.board.contains(where: { $0.state == .loading }) else { return }
        }
    }

    // MARK: Saving

    private func save() {
        guard let next = shown?.lasting, next != saved else { return }
        saving?.cancel()
        saving = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(1)) } catch { return }
            guard let self, !Task.isCancelled else { return }
            saved = next
            Self.disk.async { [file] in try? next.write(to: file) }
        }
    }

    /// What the last account watched is nobody else's to see.
    private func forget() {
        saving?.cancel()
        saved = nil
        hasAskedForRows = false
        Self.disk.async { [file] in try? FileManager.default.removeItem(at: file) }
    }
}

extension HomeNow {
    /// `nil` until the core has started, because it doesn't know whose account it is before that.
    @MainActor init?(_ core: Core) {
        guard core.phase == .ready else { return nil }
        let gifts = Set(core.addons.flatMap(\.gives))
        owner = switch core.account.state {
        case .guest: HomeShown.guest
        case .signingIn: nil
        case .signedIn: HomeShown.owner(email: core.account.email)
        }
        board = core.board
        // What the viewer just forgot can still come back for a moment.
        let forgetting = Keeping.shared.forgetting
        kept = forgetting == nil ? core.continueWatching : core.continueWatching.filter { $0.id != forgetting }
        toWatch = core.toWatch
        about = core.about
        // Kept in the library after all.
        unwanted = Unwanted.shared.ids.subtracting(core.saved)
        givesRows = gifts.contains(.rows)
        givesSources = core.addons.contains(where: \.hasMuchToPlay)
        isOffline = core.isOffline
    }
}
