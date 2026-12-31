import Foundation
import Network
import Observation

/// The account, its add-ons, library and titles, as the screens see them. Main thread only.
///
/// Screens read the properties and send commands. Each property is one part of a screen, so SwiftUI redraws only what
/// reads the part that changed.
@MainActor @Observable
final class Core {
    enum Phase: Equatable { case starting, ready, failed(String) }

    static let shared: Core = {
        #if DEBUG
        if let demo = CoreNetwork.core() { return demo }
        #endif
        return Core(folder: .appSupport.appending(path: "Core", directoryHint: .isDirectory))
    }()

    private(set) var phase = Phase.starting
    /// What went wrong in the background and nobody has read yet, one of each kind. Whoever shows one drops it.
    private(set) var notices: [CoreNotice] = []

    // Set by CoreLibrary.
    var account = Account() {
        didSet {
            if account.state == .signedIn { endedEmail = nil }
            if oldValue.state == .signedIn, account.state == .guest { lastEmail = oldValue.email }
            if account.addonsFailed, !oldValue.addonsFailed { askAgainForAddons() }
        }
    }
    /// Whose session the account service ended, to sign in with it again. A sign-out by hand never sets it.
    private(set) var endedEmail: String?
    var signInCode: SignInCode?
    var continueWatching: [KeptTitle] = []
    var board: [BoardRow] = []
    var library = Library()
    var title: Title?
    var sources: Sources?
    var addons: [Addon] = []
    var addonFound: AddonFound?
    var playback: Playback?
    var about: [About] = []
    var search: Search?
    var discover: Discover?
    var calendar: CalendarMonth?
    var resolved: Resolved?
    /// The ids of what the viewer has watched or begun, in the library or not.
    var seen: Set<String> = []
    /// The ids of what is in the library.
    var saved: Set<String> = []
    /// The ids of the films that the viewer has watched.
    var watched: Set<String> = []
    /// The newest in the library that the viewer hasn’t begun.
    var toWatch: [KeptTitle] = []
    /// The series that goes on where the open one ends. It doesn't say what was watched in it.
    var following: Title?
    var renewed: Renewed?
    var shop: Shop?

    /// There is no connection to the internet.
    private(set) var isOffline = false

    @ObservationIgnored private let folder: URL
    @ObservationIgnored private let key: @Sendable () throws -> Data?
    @ObservationIgnored private let rust: CoreLibrary
    @ObservationIgnored private var refreshed = Date.distantPast
    @ObservationIgnored private var synced = Date.distantPast
    /// When the viewer was last told that nothing can be saved.
    @ObservationIgnored private var toldNotStored = Date.distantPast
    /// The tests have a clock of their own.
    @ObservationIgnored var now = { Date() }
    /// Something didn't come in or go out since the last refresh.
    @ObservationIgnored private var missed = false
    /// Who was signed in before.
    @ObservationIgnored private var lastEmail: String?
    @ObservationIgnored private var asksAgain: Task<Void, Never>?
    @ObservationIgnored private let connection = NWPathMonitor()
    @ObservationIgnored private var starts = false

    init(folder: URL, network: CoreNetwork = .live, key: @escaping @Sendable () throws -> Data? = CoreKey.current) {
        (self.folder, self.key) = (folder, key)
        rust = CoreLibrary(network: network)
    }

    /// What the viewer has watched, as it is now.
    func past() async -> WatchedPast? { phase == .ready ? await rust.read(view: WatchedPast.view) : nil }

    /// Every title they have kept or begun, as it is now, the last one first.
    func known() async -> [KeptTitle]? { phase == .ready ? await rust.read(view: KeptTitle.knownView) : nil }

    // MARK: The app's life

    /// Starts, or tries again after a failure. After a restart nothing can be read until the first unlock, for example.
    func start() {
        guard !starts, phase != .ready else { return }
        starts = true
        phase = .starting
        rust.start(in: folder, key: key, deliver: { [weak self] changes in
            guard let self else { return }
            for change in changes { change(self) }
        }, done: { [weak self] problem in
            guard let self else { return }
            starts = false
            phase = problem.map(Phase.failed) ?? .ready
            guard problem == nil else { return }
            refresh()
            watchConnection()
        })
    }

    /// The app is on screen again: what changed on other devices comes in, but not more than every ten minutes. What was watched there
    /// comes sooner, because the viewer may have come here to go on with it.
    func returned() {
        guard phase == .ready else { return start() }
        let age = now().timeIntervalSince(refreshed)
        // An add-on that is gone for good shouldn't cost a refresh every time.
        if age > 600 && playback == nil || age > 60 && needsRefresh { return refresh() }
        guard playback == nil, !isOffline, now().timeIntervalSince(synced) > 15 else { return }
        synced = now()
        send(.sync)
    }

    func refresh() {
        refreshed = now()
        synced = refreshed
        missed = false
        send(.refresh)
    }

    /// For a page that was pulled down: until the answers are here, but not for long, and long enough to be seen.
    /// - Parameter ask: for what else the page shows.
    func refreshAndWait(also ask: () async -> Void = {}) async {
        refresh()
        await ask()
        async let least: ()? = try? Task.sleep(for: .milliseconds(600))
        if !isOffline { await save(within: .seconds(6)) }
        _ = await least
    }

    /// Without the account's add-ons nothing plays, so nobody should have to ask for them by hand.
    private func askAgainForAddons() {
        asksAgain?.cancel()
        asksAgain = Task { [weak self] in
            for wait in [5, 20, 60] {
                do { try await Task.sleep(for: .seconds(wait)) } catch { return }
                guard let self, self.account.addonsFailed else { return }
                // Without a connection it waits for that, and a film shouldn't share it.
                if !isOffline, playback == nil { refresh() }
            }
        }
    }

    private var needsRefresh: Bool {
        missed || account.addonsFailed || discover?.state == .failed || calendar?.state == .failed
            || (board + (search?.rows ?? [])).contains { $0.state == .failed }
    }

    /// What failed without a connection is tried again as soon as there is one.
    private func watchConnection() {
        connection.pathUpdateHandler = { [weak self] path in
            MainActor.assumeIsolated {
                guard let self else { return }
                let isOffline = path.status != .satisfied, isBack = self.isOffline && !isOffline
                if isOffline != self.isOffline { self.isOffline = isOffline }
                if isBack, self.needsRefresh { self.refresh() }
            }
        }
        connection.start(queue: .main)
    }

    #if DEBUG
    /// For looking at the pages.
    func pretendOffline() {
        connection.cancel()
        isOffline = true
    }
    #endif

    /// Waits until the last position is stored and has reached the account. For when the app is left or quit. False if time
    /// ran out first.
    @discardableResult func save(within limit: Duration) async -> Bool { await rust.settle(for: limit) }

    // MARK: Commands

    func send(_ command: CoreCommand) { rust.send(command) }

    struct Refused: LocalizedError {
        var errorDescription: String?
    }

    /// Waits for the views that change at once, and throws if the command made no sense.
    func run(_ command: CoreCommand) async throws {
        let problem = await withCheckedContinuation { answer in rust.send(command) { answer.resume(returning: $0) } }
        if let problem { throw Refused(errorDescription: problem) }
    }

    /// Finds out where a source of the open title comes from, without playing it.
    func resolve(_ source: Source) async throws -> Resolved {
        try await run(.resolve(source: source.id))
        guard let resolved, resolved.playback.source == source.id else { throw DownloadProblem.noAddress }
        return resolved
    }

    /// The film that plays, at an address that its add-on gives now. `nil` if it has the file no more, or takes too long.
    func renew(_ source: String) async -> PlayerItem? {
        guard (try? await run(.renew(source: source))) != nil else { return nil }
        for _ in 0..<200 {
            guard let renewed, renewed.source == source, !Task.isCancelled else { return nil }
            if renewed.state != .loading { return renewed.playback.flatMap(PlayerItem.init) }
            try? await Task.sleep(for: .milliseconds(100))
        }
        return nil
    }

    func receive(_ notice: CoreNotice) {
        switch notice.kind {
        case .addonsNotLoaded, .libraryNotLoaded, .progressNotSent:
            // Their pages say so themselves, and it is tried again.
            missed = true
            return
        case .addonsNotSent: missed = true
        case .notStored:
            // On a full device this comes every few seconds while a film plays.
            guard now().timeIntervalSince(toldNotStored) > 60 * 60 else { return }
            toldNotStored = now()
        // The account is a guest's by now.
        case .signedOut: endedEmail = lastEmail
        case .signInFailed, .addonNotChanged, .other: break
        }
        if let place = notices.firstIndex(where: { $0.kind == notice.kind }) { notices[place] = notice }
        else if notice.kind == .notStored { notices.insert(notice, at: 0) }
        else { notices.append(notice) }
    }

    func notice(of kind: CoreNotice.Kind) -> CoreNotice? { notices.first { $0.kind == kind } }

    func drop(_ kind: CoreNotice.Kind) {
        if notice(of: kind) != nil { notices.removeAll { $0.kind == kind } }
    }

    func receive(title new: Title?) {
        title = new.map(AnimeCounts.shared.counted)
        guard let new, new.details != nil else { return }
        Task {
            guard await AnimeCounts.shared.learn(new), let now = title, now.id == new.id else { return }
            title = AnimeCounts.shared.counted(now)
        }
    }

    /// For tests.
    func settle() async {
        await save(within: .seconds(5))
        // What it changed is on its way to the main thread.
        await withCheckedContinuation { answer in rust.afterChanges { answer.resume() } }
    }

    func stop() async {
        connection.cancel()
        await rust.stop()
    }
}
