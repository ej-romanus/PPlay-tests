import SwiftUI

/// Opens what Play would start while the viewer still reads about it, so that it starts at once. Only its first bytes are read: the player
/// waits with the rest. One film at a time, for a few minutes, and never where data or power are scarce.
@MainActor final class FilmAhead {
    struct Ready {
        var title: TitleRef
        var choice: SourceChoice
        var resolved: Resolved
        var model: PlayerModel
        var wishes: TrackWishes

        var coming: Showing.Coming { Showing.Coming(video: title.playedID, source: (choice, resolved), model: model) }
    }

    private struct Asked: Equatable {
        var title: String
        var choice: String?
    }

    /// What the page on screen wants, also while nothing of it is open.
    private struct Wanted {
        var title: TitleRef
        var choice: SourceChoice?
        weak var core: Core?
    }

    private(set) var ready: Ready?
    private var asked: Asked?
    private var wanted: Wanted?
    /// The page that asked last. When two change places, nobody knows which one speaks first.
    private var owner: UUID?
    /// Since when the add-ons are being asked.
    private var askedAt: ContinuousClock.Instant?
    /// How often the same was opened anew, because someone stays on its page for long.
    private var renewals = 0
    private var task: Task<Void, Never>?
    private var observers: [NSObjectProtocol] = []
    /// How a film is opened. Tests have a player of their own.
    private let open: @MainActor (PlayerItem, TrackWishes) -> PlayerModel

    private let isAllowed: @MainActor () -> Bool

    init(open: @escaping @MainActor (PlayerItem, TrackWishes) -> PlayerModel = { .usual($0, wishes: $1) },
         isAllowed: @escaping @MainActor () -> Bool = { FilmAhead.isCheap }) {
        (self.open, self.isAllowed) = (open, isAllowed)
        #if os(iOS)
        let hears: [(Notification.Name, @MainActor (FilmAhead) -> Void)] = [
            (UIApplication.didEnterBackgroundNotification, { $0.drop() }),
            // Most evenings begin on the page that was left the last time.
            (UIApplication.didBecomeActiveNotification, { if $0.asked == nil { $0.prepareAgain() } }),
            // Then nothing comes back before the page changes.
            (UIApplication.didReceiveMemoryWarningNotification, { $0.close() }),
        ]
        for (name, act) in hears {
            observers.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { if let self { act(self) } }
            })
        }
        #endif
    }

    static var isCheap: Bool {
        !DearData.shared.isOn && !ProcessInfo.processInfo.isLowPowerModeEnabled && !Device.appIsAway
            && [.nominal, .fair].contains(ProcessInfo.processInfo.thermalState)
    }

    /// Call it as often as you like. Another title or source takes the place of the one before.
    /// - Parameters:
    ///   - choice: what the title's page would play, or `nil` to ask the add-ons for the best.
    ///   - owner: the page that wants it, which is the only one that may take it back.
    func prepare(_ title: TitleRef, choice: SourceChoice? = nil, after wait: Duration = .seconds(1), for owner: UUID? = nil, with core: Core) {
        self.owner = owner
        let next = Asked(title: title.playedID, choice: choice?.id)
        guard next != asked else { return }
        if wanted?.title.playedID != title.playedID || wanted?.choice?.id != choice?.id { renewals = 0 }
        drop()
        wanted = nil
        // Which episode it is has to be known, or the player would be about something else than the film.
        guard isAllowed(), choice != nil || title.video != nil, Downloads.shared.items.finished(title) == nil else { return }
        asked = next
        wanted = Wanted(title: title, choice: choice, core: core)
        task = Task { [weak self] in
            // Most pages are left again at once.
            try? await Task.sleep(for: wait)
            guard !Task.isCancelled, self?.isAllowed() == true else { return }
            // The core has one title open at a time, and may be busy with another.
            if choice == nil, DownloadGetter.shared.current != nil || HDRFrameCollector.shared.isResolvingTitle { return }
            if choice == nil, !core.isAt(title) || core.sources?.video != title.video { core.send(.openTitle(type: title.type, id: title.id, video: title.video)) }
            if choice == nil { self?.askedAt = .now }
            var best = choice
            // One slow add-on isn't worth starting cold.
            if best == nil { best = await Showing.best(of: title, core, patience: 4).choice }
            // Asking for one that isn't ready could make a service fetch it, which nobody wanted yet.
            guard let best, !Task.isCancelled, SourceChooser.isEasy(best), let resolved = try? await core.resolve(best.source), !Task.isCancelled,
                  var item = PlayerItem(resolved.playback), item.magnet == nil, let self else { return }
            item.start = Resume.earlier(item.start, by: PlaybackSettings.goesBack)
            let wishes = TrackWishes(title: title.id, isSeries: title.isSeries), model = self.open(item, wishes)
            model.prepare(lightly: true)
            self.ready = Ready(title: title, choice: best, resolved: resolved, model: model, wishes: wishes)
            // Servers close what nobody reads, and links run out.
            try? await Task.sleep(for: .seconds(240))
            if !Task.isCancelled { self.renew() }
        }
    }

    /// Whoever stays on the page for longer gets a new link, but not all night.
    private func renew() {
        drop()
        guard renewals < 3 else { return }
        renewals += 1
        prepareAgain()
    }

    private func prepareAgain() {
        guard let wanted, let core = wanted.core, core.phase == .ready, !core.isOffline else { return }
        prepare(wanted.title, choice: wanted.choice, for: owner, with: core)
    }

    /// How long the add-ons have been asked about it already. `nil` for anything else.
    func waited(for title: TitleRef) -> Duration? {
        guard let askedAt, asked?.title == title.playedID else { return nil }
        return askedAt.duration(to: .now)
    }

    /// Hands it over, if it is what the viewer wants to see.
    func take(_ title: TitleRef, choice: SourceChoice? = nil) -> Ready? {
        guard let ready, ready.title.playedID == title.playedID, choice == nil || choice?.id == ready.choice.id else { return nil }
        self.ready = nil
        close()
        return ready
    }

    func close() {
        drop()
        (wanted, owner) = (nil, nil)
    }

    /// For the page that asked. The next one may have been first.
    func close(for owner: UUID) { if self.owner == owner { close() } }

    /// Closes it, and remembers what is wanted.
    private func drop() {
        task?.cancel()
        (task, asked, askedAt) = (nil, nil, nil)
        ready?.model.close()
        ready = nil
    }
}

extension TitleRef {
    /// The episode, or the film itself.
    var playedID: String { video ?? id }
}

extension View {
    /// What this page would play next is opened ahead, for as long as the page is what the viewer sees.
    func opensAhead(_ title: TitleRef?, isOnScreen: Bool) -> some View { modifier(OpeningAhead(title: title, isOnScreen: isOnScreen)) }
}

private struct OpeningAhead: ViewModifier {
    let title: TitleRef?
    let isOnScreen: Bool
    @State private var owner = UUID()
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage

    private struct Now: Equatable {
        var title: TitleRef?
        var isSeen: Bool
    }

    func body(content: Content) -> some View {
        content.task(id: Now(title: title, isSeen: isOnScreen && !stage.covers && core.phase == .ready && !core.isOffline)) {
            guard isOnScreen, !stage.covers, core.phase == .ready, !core.isOffline, let title else { return stage.ahead.close(for: owner) }
            stage.ahead.prepare(title, after: .seconds(2), for: owner, with: core)
        }
    }
}

/// The same for a title's page, which knows its sources. It shows nothing, and only this follows them.
struct AheadOfPlay: View {
    let title: TitleRef
    let sources: TitleSources
    let isOnScreen: Bool
    @State private var owner = UUID()
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage

    private struct Now: Equatable {
        var video: String?
        var choice: String?
        var isSeen: Bool
    }

    var body: some View {
        let best = sources.best, isSeen = isOnScreen && !stage.covers
        // Without any size, or VoiceOver finds something without a name as large as the page.
        Color.clear.frame(width: 0, height: 0).accessibilityHidden(true)
            .task(id: Now(video: title.video, choice: best?.id, isSeen: isSeen)) {
                guard isSeen else { return stage.ahead.close(for: owner) }
                guard best != nil else { return }
                // Not while a better one may still come.
                while sources.ready == nil {
                    try? await Task.sleep(for: .milliseconds(300))
                    if Task.isCancelled || sources.best == nil { return }
                }
                if let choice = sources.ready { stage.ahead.prepare(title, choice: choice, for: owner, with: core) }
            }
    }
}
