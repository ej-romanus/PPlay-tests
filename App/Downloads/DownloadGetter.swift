import Foundation
import Observation

/// Waits for the best source as Play does, and hands it to the store. One after the other, because the core has one title open.
///
/// While that belongs to a film that plays, or to another title's page, the rest waits. So nobody has to stay on a page for it.
/// The episodes of a season are kept, and go on when PPlay is opened again.
@MainActor @Observable
final class DownloadGetter {
    static let shared = DownloadGetter(file: .appSupport.appending(path: "DownloadsToFind.json"))

    struct Problem: Equatable {
        var title: String
        var text: String
        /// The others that wait would come to the same.
        var goesForAll = false
    }

    struct Wanted: Codable, Identifiable, Equatable {
        /// With the film or episode in `video`.
        var title: TitleRef
        var about: FilmAbout
        /// Picked by hand. Otherwise the best one is looked for.
        var choice: SourceChoice?
        /// One of a season's, which are asked for together.
        var isOfMany = false

        var id: String { "\(title.id) \(title.video ?? "")" }

        private enum CodingKeys: String, CodingKey { case title, about, isOfMany }

        static let example = Wanted(title: TitleRef(type: "series", id: "", name: "", video: ""), about: FilmAbout(title: ""), isOfMany: true)
    }

    /// What became of one that was looked for.
    private enum End {
        case added, problem(Problem)
        /// Something else needs the core now.
        case later
    }

    /// Those that still need a source.
    private(set) var wanted: [Wanted] = []
    /// The one that the core is asked for now.
    private(set) var current: Wanted?
    /// Stays until the viewer has seen it.
    var problem: Problem?
    /// The title whose sources the viewer looks through, which needs the core for itself.
    var holder: String? {
        didSet { if holder == nil, holder != oldValue { begin() } }
    }
    /// Whether the core may be asked for this title now.
    @ObservationIgnored var isFree: @MainActor (TitleRef) -> Bool = { _ in true }

    /// Those of a season without a source.
    @ObservationIgnored private var missed: [Wanted] = []
    @ObservationIgnored private var work: Task<Void, Never>?
    @ObservationIgnored private var core: Core?
    @ObservationIgnored private let store: Downloads
    @ObservationIgnored private let file: URL?

    /// - Parameter file: where the episodes of seasons are kept. `nil` keeps nothing.
    init(store: Downloads = .shared, file: URL? = nil) {
        (self.store, self.file) = (store, file)
        guard let file else { return }
        wanted = Saved.list(try? Data(contentsOf: file), like: Wanted.example, needed: ["title.id"]).values
    }

    var isBusy: Bool { !wanted.isEmpty }

    /// How many episodes of a series still need a source.
    func left(of title: String) -> Int { wanted.count { $0.isOfMany && $0.title.id == title } }

    /// The series with episodes that still need a source, in their order.
    var series: [TitleRef] {
        var seen: Set<String> = []
        return wanted.filter { $0.isOfMany && seen.insert($0.title.id).inserted }.map(\.title)
    }

    func isAsking(for title: TitleRef) -> Bool { wanted.contains { $0.title.id == title.id && $0.title.video == title.video } }

    // MARK: Asking for something

    /// - Parameter title: with the film or episode in `video`.
    func get(_ title: TitleRef, about: FilmAbout, choice: SourceChoice? = nil, with core: Core) {
        // Someone waits for this one, so it doesn't stand behind a whole season.
        wanted.removeAll { ($0.isOfMany || choice != nil) && $0.title.id == title.id && $0.title.video == title.video && $0.id != current?.id }
        guard !isAsking(for: title) else { return }
        wanted.insert(Wanted(title: title, about: about, choice: choice), at: wanted.firstIndex(where: \.isOfMany) ?? wanted.count)
        goOn(with: core)
    }

    /// Several episodes, one after the other. What goes wrong is said once, at the end.
    func get(_ episodes: [(title: TitleRef, about: FilmAbout)], with core: Core) {
        wanted += episodes.filter { !isAsking(for: $0.title) }.map { Wanted(title: $0.title, about: $0.about, isOfMany: true) }
        goOn(with: core)
    }

    /// Goes on with what was left when PPlay was closed. Call it once the core has started.
    func goOn(with core: Core) {
        self.core = core
        keep()
        begin()
    }

    /// The other episodes of this series aren't wanted any more.
    func stop(_ title: String) {
        work?.cancel()
        (work, current) = (nil, nil)
        wanted.removeAll { $0.isOfMany && $0.title.id == title }
        missed.removeAll { $0.title.id == title }
        keep()
        begin()
    }

    private func keep() {
        guard let file else { return }
        let many = wanted.filter(\.isOfMany)
        if many.isEmpty { try? FileManager.default.removeItem(at: file) } else { try? JSONEncoder().encode(many).write(to: file, options: .atomic) }
    }

    // MARK: One after the other

    private func begin() {
        guard current == nil, !wanted.isEmpty, let core else { return }
        // It may be in the middle of a wait.
        work?.cancel()
        work = Task {
            while !Task.isCancelled, !wanted.isEmpty {
                guard let next = wanted.first(where: { mayAsk(for: $0, core) }) else {
                    try? await Task.sleep(for: .seconds(2))
                    continue
                }
                current = next
                let end = await fetch(next, with: core)
                guard !Task.isCancelled else { return }
                current = nil
                switch end {
                case .later: continue
                case .added: finish(next, nil)
                case .problem(let problem): finish(next, problem)
                }
            }
        }
    }

    private func mayAsk(for wanted: Wanted, _ core: Core) -> Bool {
        // A single one says at once that there is no connection. A season can wait for it.
        core.phase == .ready && holder != wanted.title.id && isFree(wanted.title) && !(wanted.isOfMany && core.isOffline)
    }

    private func finish(_ one: Wanted, _ problem: Problem?) {
        wanted.removeAll { $0.id == one.id }
        if let problem {
            if !one.isOfMany || problem.goesForAll { self.problem = problem } else { missed.append(one) }
            if problem.goesForAll { wanted.removeAll(where: \.isOfMany) }
        }
        let others = missed.filter { $0.title.id == one.title.id }
        if !others.isEmpty, left(of: one.title.id) == 0 {
            missed.removeAll { $0.title.id == one.title.id }
            if self.problem == nil { self.problem = Self.problem(missed: others.map(Self.number), of: one.title.name) }
        }
        keep()
    }

    static func problem(missed: [String], of series: String) -> Problem {
        let list = missed.formatted(.list(type: .and).locale(AppLanguage.locale(english: "en")))
        return Problem(title: tr("\(count: missed.count) episodes are missing"),
                       text: tr("None of your add-ons has a source that PPlay can download for \(list) of \(series)."))
    }

    /// Even the slowest add-on should have answered by then.
    private static let limit = Duration.seconds(45)
    /// Nobody waits for the picture here, so slow add-ons get longer than Play gives them.
    private static let patience = Duration.seconds(10)
    private static let step = Duration.milliseconds(200)
    /// So many steps without its sources mean that something else opened another title.
    private static let mostLost = 10

    private func fetch(_ wanted: Wanted, with core: Core) async -> End {
        let title = wanted.title
        // It came another way in the meantime.
        if wanted.isOfMany, let there = store.find(title: title.id, video: title.video), !there.state.isFailed { return .added }
        core.send(.openTitle(type: title.type, id: title.id, video: title.video))
        // Until this has run, the core can still have another title open.
        await core.save(within: .zero)
        // It takes up room here, so not the largest there is. But a film that has no light one in 4K may take up to half of what is free.
        func newTaste() -> SourceTaste {
            var taste = SourceTaste.saved(for: title, aim: .compatibility, details: core.details(of: title))
            taste.isKept = true
            // Nobody waits in front of it, so it may come slowly.
            taste.tooLarge = nil
            // Of a season each takes less, or a few episodes would fill the device.
            if wanted.isOfMany { taste.light = 12 << 30 } else { taste.room = store.free / 2 }
            taste.cap = store.cap(isEpisode: title.isSeries)
            // It waits for Wi-Fi.
            if store.onlyWiFi { taste.limit = .none }
            return taste
        }
        var taste = newTaste(), hints = core.sourceHints(of: title)
        var read: Sources?, ranked: [SourceChoice] = [], lost = 0
        // While the app is asleep no add-on can answer, so that doesn't count.
        var time = Duration.zero, last = ContinuousClock.now
        // Those that turned out not to be files, and why the last one wasn't.
        var tried: Set<String> = [], why: Error?
        while !Task.isCancelled {
            guard mayAsk(for: wanted, core) else { return .later }
            let now = ContinuousClock.now
            time += min(last.duration(to: now), .seconds(1))
            last = now
            let isLate = time > Self.limit
            if let sources = core.sources(of: title, video: title.video) {
                lost = 0
                if let choice = wanted.choice {
                    if sources.groups.contains(where: { $0.items.contains { $0.id == choice.id } }) {
                        do { try await add(choice, for: wanted, with: core) } catch { return mayAsk(for: wanted, core) ? .problem(Self.problem(error)) : .later }
                        return .added
                    }
                    if isLate || SourceChooser.hasAnswered(sources) {
                        return .problem(Problem(title: tr("The download didn’t start"), text: tr("This source isn’t there any more. Choose another one.")))
                    }
                    try? await Task.sleep(for: Self.step)
                    continue
                }
                if hints != core.sourceHints(of: title) { (hints, taste, read) = (core.sourceHints(of: title), newTaste(), nil) }
                if sources != read { (read, ranked) = (sources, await SourceChooser.rankedAway(sources, taste: taste)) }
                if let best = ranked.first(where: { !tried.contains($0.id) }) {
                    let isReady = SourceChooser.isSettled(sources, with: best, taste: taste) || time > Self.patience && SourceChooser.isEasy(best)
                    if isReady || isLate {
                        do { try await add(best, for: wanted, with: core) } catch {
                            // The core went to another title in between.
                            guard mayAsk(for: wanted, core) else { return .later }
                            // The next one will do, but not without end.
                            guard (error as? DownloadProblem)?.isAboutTheLink == true, tried.count < 20 else { return .problem(Self.problem(error)) }
                            tried.insert(best.id)
                            why = error
                            continue
                        }
                        return .added
                    }
                } else if isLate || SourceChooser.hasAnswered(sources) {
                    if let why, tried.count == 1 { return .problem(Self.problem(why)) }
                    // The connection went away meanwhile. A season waits for it.
                    if core.isOffline, wanted.isOfMany { return .later }
                    return .problem(Problem(title: tr("No source found"), text: core.isOffline ? tr("Connect to the internet, then try again.")
                        : tr("None of your add-ons has a source for \(Self.name(of: wanted)) that PPlay can download.")))
                }
            } else {
                lost += 1
                if lost > Self.mostLost {
                    lost = 0
                    guard !isLate else {
                        return .problem(Problem(title: tr("The download didn’t start"), text: tr("PPlay couldn’t look for a source of \(Self.name(of: wanted)).")))
                    }
                    core.send(.openTitle(type: title.type, id: title.id, video: title.video))
                }
            }
            try? await Task.sleep(for: Self.step)
        }
        return .later
    }

    private func add(_ choice: SourceChoice, for wanted: Wanted, with core: Core) async throws {
        guard !Task.isCancelled else { return }
        var about = wanted.about
        about.source = choice.summary
        try await store.add(choice.source, title: wanted.title, about: about, addon: choice.addon, isPicked: wanted.choice != nil, with: core)
    }

    // MARK: Words

    private static func problem(_ error: Error) -> Problem {
        Problem(title: tr("The download didn’t start"), text: error.localizedDescription, goesForAll: error as? DownloadProblem == .noRoom)
    }

    /// "S1 E4", or the whole name of what has no number.
    private static func number(of wanted: Wanted) -> String {
        EpisodeName(wanted.about.detail).map { "S\($0.season) E\($0.episode)" } ?? wanted.about.detail ?? wanted.title.name
    }

    private static func name(of wanted: Wanted) -> String {
        EpisodeName(wanted.about.detail) == nil ? wanted.title.name : "\(wanted.title.name), \(number(of: wanted))"
    }
}
