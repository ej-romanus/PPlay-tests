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

    private(set) var ready: Ready?
    private var asked: Asked?
    private var task: Task<Void, Never>?
    private var observers: [NSObjectProtocol] = []
    /// How a film is opened. Tests have a player of their own.
    private let open: @MainActor (PlayerItem, TrackWishes) -> PlayerModel

    private let isAllowed: @MainActor () -> Bool

    init(open: @escaping @MainActor (PlayerItem, TrackWishes) -> PlayerModel = { .usual($0, wishes: $1) },
         isAllowed: @escaping @MainActor () -> Bool = { FilmAhead.isCheap }) {
        (self.open, self.isAllowed) = (open, isAllowed)
        #if os(iOS)
        for name in [UIApplication.didEnterBackgroundNotification, UIApplication.didReceiveMemoryWarningNotification] {
            observers.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.close() }
            })
        }
        #endif
    }

    static var isCheap: Bool {
        !DearData.shared.isOn && !ProcessInfo.processInfo.isLowPowerModeEnabled && !Device.appIsAway
            && [.nominal, .fair].contains(ProcessInfo.processInfo.thermalState)
    }

    /// Call it as often as you like. Another title or source takes the place of the one before.
    /// - Parameter choice: what the title's page would play, or `nil` to ask the add-ons for the best.
    func prepare(_ title: TitleRef, choice: SourceChoice? = nil, after wait: Duration = .seconds(1), with core: Core) {
        let next = Asked(title: title.playedID, choice: choice?.id)
        guard next != asked else { return }
        close()
        // Which episode it is has to be known, or the player would be about something else than the film.
        guard isAllowed(), choice != nil || title.video != nil, Downloads.shared.items.finished(title) == nil else { return }
        asked = next
        task = Task { [weak self] in
            // Most pages are left again at once.
            try? await Task.sleep(for: wait)
            guard !Task.isCancelled, self?.isAllowed() == true else { return }
            // The core has one title open at a time, and may be busy with another.
            if choice == nil, DownloadGetter.shared.current != nil || HDRFrameCollector.shared.isResolvingTitle { return }
            if choice == nil, !core.isAt(title) || core.sources?.video != title.video { core.send(.openTitle(type: title.type, id: title.id, video: title.video)) }
            var best = choice
            if best == nil { best = await Showing.best(of: title, core).choice }
            // Asking for one that isn't ready could make a service fetch it, which nobody wanted yet.
            guard let best, !Task.isCancelled, SourceChooser.isEasy(best), let resolved = try? await core.resolve(best.source), !Task.isCancelled,
                  var item = PlayerItem(resolved.playback), item.magnet == nil, let self else { return }
            item.start = Resume.earlier(item.start, by: PlaybackSettings.goesBack)
            let wishes = TrackWishes(title: title.id, isSeries: title.isSeries), model = self.open(item, wishes)
            model.prepare(lightly: true)
            self.ready = Ready(title: title, choice: best, resolved: resolved, model: model, wishes: wishes)
            // Servers close what nobody reads, and links run out.
            try? await Task.sleep(for: .seconds(240))
            if !Task.isCancelled { self.close() }
        }
    }

    /// Hands it over, if it is what the viewer wants to see.
    func take(_ title: TitleRef, choice: SourceChoice? = nil) -> Ready? {
        guard let ready, ready.title.playedID == title.playedID, choice == nil || choice?.id == ready.choice.id else { return nil }
        self.ready = nil
        close()
        return ready
    }

    func close() {
        task?.cancel()
        (task, asked) = (nil, nil)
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
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage

    private struct Now: Equatable {
        var title: TitleRef?
        var isSeen: Bool
    }

    func body(content: Content) -> some View {
        content.task(id: Now(title: title, isSeen: isOnScreen && !stage.covers && core.phase == .ready && !core.isOffline)) {
            guard isOnScreen, !stage.covers, core.phase == .ready, !core.isOffline, let title else { return stage.ahead.close() }
            stage.ahead.prepare(title, after: .seconds(2), with: core)
        }
    }
}

/// The same for a title's page, which knows its sources. It shows nothing, and only this follows them.
struct AheadOfPlay: View {
    let title: TitleRef
    let sources: TitleSources
    let isOnScreen: Bool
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
                guard isSeen else { return stage.ahead.close() }
                guard best != nil else { return }
                // Not while a better one may still come.
                while sources.ready == nil {
                    try? await Task.sleep(for: .milliseconds(300))
                    if Task.isCancelled || sources.best == nil { return }
                }
                if let choice = sources.ready { stage.ahead.prepare(title, choice: choice, with: core) }
            }
    }
}
