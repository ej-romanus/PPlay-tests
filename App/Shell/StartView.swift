import MediaPlayer
import SwiftUI

/// The window: the places with their bar, and what lies over all of them.
struct StartView: View {
    @Environment(Core.self) private var core
    #if os(macOS)
    @Environment(\.openWindow) private var openWindow
    #endif
    @State private var look = Look.shared
    @State private var stage = Stage()
    @State private var places = Places()
    @State private var recents = RecentLinks()
    /// A link from outside, until nothing is in the way of the player.
    @State private var waiting: String?
    /// An add-on's link from outside, until its sheet can come up.
    @State private var waitingAddon: String?

    var body: some View {
        PlacesView()
            .overlay { Intro() }
            .sheet(isPresented: $places.addsAddon, onDismiss: openWaiting) { AddAddonSheet() }
            // What was watched moves to another place on Home, so nothing goes back to where it came from.
            .onChange(of: stage.covers) { places.forgetOrigins() }
            .showsFilms(of: stage)
            .modifier(TellsNotices())
            .modifier(FindsDownloads())
            .modifier(TellsOfGestures())
            .onOpenURL { url in
                if url.isFileURL {
                    Errands.shared.next = .file(url)
                } else if let link = WidgetLink(url) {
                    Errands.shared.next = Errand(link)
                } else if url.scheme != WidgetLink.scheme { open(url) }
            }
            .task(id: core.phase == .ready && !stage.covers) {
                // The film has to be gone from the screen before a sheet can come.
                if waitingAddon != nil, (try? await Task.sleep(for: .milliseconds(600))) != nil { openWaitingAddon() }
            }
            #if DEBUG
            .onAppear {
                // Lets a test start a video without typing: -open <link>
                if let link = UserDefaults.standard.string(forKey: "open") { open(link) }
            }
            .modifier(Showcase())
            #endif
            #if os(macOS)
            .onAppear {
                MainWindow.shared.shows(places, stage, recents)
                MainWindow.shared.open = { openWindow(id: "main") }
            }
            #endif
            #if os(iOS)
            .onAppear { FrontPages.shared.shows(places, stage) }
            #endif
            .task { if !Device.isTesting { await settleIn() } }
            .modifier(KeepsFresh())
            .modifier(PlansNotices())
            .modifier(AsksWhatIsComing())
            .modifier(KeepsTheYear())
            .modifier(WarmsLibrary())
            .modifier(FeedsWidgets())
            .modifier(FeedsSpotlight())
            .modifier(LooksElsewhere())
            #if os(iOS)
            .modifier(LooksForNewVersion())
            #endif
            #if os(macOS)
            .dropDestination(for: URL.self) { dropped, _ in take(dropped) }
            #endif
            .modifier(RunsErrands { run in
                closeSheets {
                    // The film in a Mac's small window covers nothing.
                    if stage.covers { stage.close() }
                    run()
                }
            })
            .measured()
            .themed()
            .environment(\.isOffline, core.isOffline)
            .environment(\.isUnderFilm, stage.covers)
            .environment(look)
            .environment(stage)
            .environment(places)
            .environment(recents)
            // The clock takes its colour from this, and has to be read over a dark picture too.
            .preferredColorScheme(look.theme().isLight && !look.isOverArtwork ? .light : .dark)
    }

    /// What can wait until Home is up and the app is quiet.
    private func settleIn() async {
        do {
            try await Task.sleep(for: .seconds(2))
            // Its first call is slow, and would otherwise come when the first film opens.
            _ = MPRemoteCommandCenter.shared()
            Task { await Letterboxd.shared.refresh() }
            try await Task.sleep(for: .seconds(20))
            Pictures.shared.tidy()
        } catch {}      // the window is gone
    }

    #if os(macOS)
    /// Something was dropped onto the window: a film, a link, or subtitles for the film that plays.
    private func take(_ dropped: [URL]) -> Bool {
        let subtitles = dropped.filter { $0.isFileURL && FilmFile.isSubtitles($0) }
        if !subtitles.isEmpty {
            guard let model = PlayingNow.shared.model else { return false }
            return subtitles.filter { (try? model.addSubtitles(from: $0)) != nil }.count > 0
        }
        guard let first = dropped.first else { return false }
        if first.isFileURL {
            guard FilmFile.endings.contains(first.pathExtension.lowercased()) else { return false }
            Errands.shared.next = .file(first)
        } else { open(first) }
        return true
    }
    #endif

    // MARK: Links from outside

    private func open(_ url: URL) {
        let link = url.absoluteString
        if AddonLinks.isAddon(link) {
            waitingAddon = link
            openWaitingAddon()
        // The rest are pages of the app that these links are named after.
        } else if url.scheme?.lowercased() != AddonLinks.scheme { open(link) }
    }

    /// It is looked at once the core is there. A film goes on, and the sheet waits until it is closed.
    private func openWaitingAddon() {
        guard let link = waitingAddon, core.phase == .ready, !stage.covers else { return }
        waitingAddon = nil
        if places.addsAddon { places.addonLink = link } else { closeSheets { places.addAddon(link) } }
    }

    private func open(_ link: String) {
        waiting = link
        if places.addsAddon { places.addsAddon = false } else if stage.showing != nil { openWaiting() } else { closeSheets(then: openWaiting) }
    }

    private func openWaiting() {
        guard let link = waiting else { return }
        waiting = nil
        if let item = recents.item(for: link) {
            stage.play(item, from: recents)
        } else {
            if stage.covers { stage.close() }
            places.badLink = link
            places.open(.link)
        }
    }

    /// Sheets belong to the pages that opened them, and nothing can be shown from below one.
    private func closeSheets(then done: @escaping () -> Void) {
        #if os(iOS)
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        if let page = windows.first(where: \.isKeyWindow)?.rootViewController, page.presentedViewController != nil {
            return page.dismiss(animated: true, completion: done)
        }
        #endif
        done()
    }
}

/// Says what went wrong in the background, one after the other. Over a film or a sheet it would not be seen, so it waits until they are gone.
private struct TellsNotices: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(Places.self) private var places
    /// The one that is up.
    @State private var told: CoreNotice?
    /// One was just read. The system only shows the next one once the last has gone.
    @State private var rests = false
    /// The viewer has said what is to happen with what they had as a guest.
    @State private var hasAnswered = false

    private var isFree: Bool { !stage.covers && !places.addsAddon }

    private var next: CoreNotice? {
        guard isFree, !rests else { return nil }
        return core.notices.first { [.addonNotChanged, .addonsNotSent, .notStored, .other].contains($0.kind) }
    }

    func body(content: Content) -> some View {
        content
            .alert("Something went wrong", isPresented: isUp, presenting: told) { _ in
                Button("OK", role: .cancel) {}
            } message: { Text($0.text) }
            // On views of their own, so that they don't get in each other's way.
            .background { signedOut(Color.clear.accessibilityHidden(true)) }
            .background { luggage(Color.clear.accessibilityHidden(true)) }
            .onChange(of: core.account.luggage == nil) { if core.account.luggage == nil { hasAnswered = false } }
            .onChange(of: next, initial: true) { if told == nil, let next { told = next } }
            .task(id: rests) {
                guard rests else { return }
                try? await Task.sleep(for: .milliseconds(400))
                rests = false
            }
    }

    private var isUp: Binding<Bool> {
        Binding { told != nil && isFree } set: { isUp in
            // A film that opens takes it off the screen too, and then it wasn't read.
            guard !isUp, isFree, let told else { return }
            // Another one of its kind may have come while it was up.
            if core.notice(of: told.kind) == told { core.drop(told.kind) }
            self.told = nil
            rests = true
        }
    }

    private var isSignedOut: Bool { core.notice(of: .signedOut) != nil }

    private func signedOut(_ page: some View) -> some View {
        page.alert("You were signed out", isPresented: Binding { isFree && told == nil && !rests && isSignedOut } set: { isUp in
            guard !isUp, isFree else { return }
            core.drop(.signedOut)
            rests = true
        }) {
            Button("Sign in") { places.open(.account) }
            Button("Not now", role: .cancel) {}
        } message: {
            Text("Your account ended the session on this device, for example because the password was changed. Sign in again and your library and add-ons come back.")
        }
    }

    /// Neither button is the usual way out of a question, because one of them can't be taken back.
    private func luggage(_ page: some View) -> some View {
        page.alert("Bring what you added here into your account?",
                   isPresented: Binding { isFree && told == nil && !rests && !isSignedOut && !hasAnswered && core.account.luggage != nil } set: { _ in },
                   presenting: core.account.luggage) { _ in
            Button("Bring them") { answer(.bringLuggage) }
            Button("Leave them") { answer(.leaveLuggage) }
        } message: { Text(tr("There is more on this device than in your account: \($0.words).")) }
    }

    private func answer(_ command: CoreCommand) {
        hasAnswered = true
        core.send(command)
    }
}

/// What changed on other devices also comes in after a long film, and while the app stays open all day. Coming back to the app is one of the
/// moments for that, but not into a film, and the core knows itself what is too soon.
private struct KeepsFresh: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.scenePhase) private var scene

    private struct Quiet: Equatable { var isCovered, isActive: Bool }

    func body(content: Content) -> some View {
        content
            .task(id: Quiet(isCovered: stage.covers, isActive: scene == .active)) {
                guard !Device.isTesting, !stage.covers, scene == .active else { return }
                do {
                    // The way back from a film comes first.
                    try await Task.sleep(for: .seconds(2))
                    while true {
                        core.returned()
                        try await Task.sleep(for: .seconds(60 * 60))
                    }
                } catch {}      // a film opens, or the app is left
            }
            // Without a movement, so that only the lines that say how far someone is are seen to move. Once the app is left, the widgets and the
            // next start want the last place, which only comes a moment later.
            .onChange(of: stage.covers && scene != .background) { _, isCovered in Openings.atOnce { HomeShelf.shared.isCovered = isCovered } }
    }
}

extension Account.Luggage {
    /// "2 add-ons and 5 titles"
    fileprivate var words: String {
        Words.list([addons > 0 ? TitleWords.addons(addons) : nil, titles > 0 ? tr("\(count: titles) titles") : nil].compactMap { $0 })
    }
}

/// Episodes that are to be downloaded get their sources whatever page is open. What went wrong is said here for the same reason.
private struct FindsDownloads: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(Places.self) private var places

    func body(content: Content) -> some View {
        let getter = DownloadGetter.shared
        content
            // On a view of its own, so that this and other messages don't get in each other's way.
            .background { Color.clear.accessibilityHidden(true).says(getter, isFree: !stage.covers && !places.addsAddon) }
            .onAppear {
                getter.isFree = { [stage, places] title in
                    !stage.covers && places.leavesCore(to: title.id) && !HDRFrameCollector.shared.isResolvingTitle
                }
            }
            .onChange(of: core.phase, initial: true) { if core.phase == .ready, !Device.isTesting { getter.goOn(with: core) } }
    }
}

/// Notices when a newcomer has seen their first film. Home then has a card about the gestures.
private struct TellsOfGestures: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @State private var began: ContinuousClock.Instant?

    func body(content: Content) -> some View {
        content
            .onChange(of: core.phase, initial: true) {
                if core.phase == .ready, !Device.isTesting { GesturesCard.begin(hasWatched: !core.continueWatching.isEmpty || !core.watched.isEmpty) }
            }
            .onChange(of: stage.covers) {
                if stage.covers { began = .now } else if let began { GesturesCard.watched(for: began.duration(to: .now)) }
            }
    }
}

/// The places on top of each other. Only one can be seen, and the others stay as they were left.
private struct PlacesView: View {
    /// A place is made when it is first gone to.
    @State private var made: Set<Place> = [.home]
    /// They were laid out already, so they can be shown at once.
    @State private var ready: Set<Place> = [.home]
    /// The one that was in front until now. It stays while a new one is made.
    @State private var last = Place.home
    @Environment(Places.self) private var places
    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures
    @Environment(\.theme) private var theme

    var body: some View {
        let hasTopBar = measures.hasTopBar, front = ready.contains(places.current) ? places.current : last
        ZStack(alignment: .topLeading) {
            theme.background.color.ignoresSafeArea()
            ZStack {
                ForEach(Place.allCases) { place in
                    if made.contains(place) { PlaceView(place: place, isCurrent: place == front) }
                }
            }
            .padding(.top, hasTopBar ? Measures.topBar : 0)
            #if os(iOS)
            PulledLayer()
            #endif
            OpeningSheet()
            GlanceLayer()
            HDRFramesFloatingBar()
            if hasTopBar { PlacesTopBar() } else if !isSigningIn { Bar() }
            KeptNoteLayer()
            FlightLayer()
        }
        .onChange(of: front) { _, front in last = front }
        .task(id: places.current) { await make(places.current) }
        .onChange(of: measures.window) { places.forgetOrigins(); Glances.shared.close() }
        .onChange(of: hasTopBar, initial: true) { places.layOut(hasTopBar: hasTopBar) }
        .onChange(of: places.hasTint) { _, hasTint in
            guard !hasTint else { return }
            look.tint = nil
            look.isPastGlow = false
            look.isOverArtwork = false
        }
        // Its artwork lies under the clock. Another place sees to that itself.
        .onChange(of: isSigningIn && !hasTopBar) { _, isOver in if places.current == .settings { look.isOverArtwork = isOver } }
    }

    /// A new page takes a moment to lay out. The mark in the bar moves before that, and the page comes in softly after it.
    private func make(_ place: Place) async {
        guard !ready.contains(place) else { return }
        do {
            try await Task.sleep(for: .milliseconds(16))
            made.insert(place)
            try await Task.sleep(for: .milliseconds(16))
        } catch { return }
        ready.insert(place)
    }

    /// That page has the whole window.
    private var isSigningIn: Bool {
        places.current == .settings && places.settings.last == .account && core.phase == .ready && core.account.state != .signedIn
    }
}

private struct PlaceView: View {
    let place: Place
    let isCurrent: Bool
    @Environment(Places.self) private var places

    var body: some View {
        Group {
            switch place {
            case .home, .search, .discover, .library, .calendar: TitleStack(place: place)
            case .addons, .settings: SettingsStack(place: place)
            }
        }
        .environment(\.topCalls, places.topCalls[place] ?? 0)
        .opacity(isCurrent ? 1 : 0)
        // It comes in softly over the one before, which goes once nothing of it can be seen.
        .animation(isCurrent ? Motion.fade : .linear(duration: 0.01).delay(0.18), value: isCurrent)
        .zIndex(isCurrent ? 1 : 0)
        .allowsHitTesting(isCurrent)
        .accessibilityHidden(!isCurrent)
        // Keyboard shortcuts would work there otherwise.
        .disabled(!isCurrent)
    }
}

// MARK: The places with titles

private struct TitleStack: View {
    let place: Place
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage
    @Environment(\.measures) private var measures
    @Environment(\.theme) private var theme
    @Environment(\.displayScale) private var scale

    var body: some View {
        NavigationStack(path: Binding { places.path(of: place) } set: { places.pages[place] = $0 }) {
            start
                .swipesBack()
                .asPage()
                .navigationDestination(for: PageStep.self) { StepPage(step: $0, place: place).asPage($0) }
        }
        .environment(\.openTitle, OpenTitle { title, origin in
            if HDRFrameCollector.shared.isPickMode, title.type == "movie", core.givesSources {
                HDRFrameCollector.shared.toggleQueued(title: title, with: core)
                return
            }
            if HDRFrameCollector.shared.isAnimePickMode, core.givesSources {
                HDRFrameCollector.shared.toggleAnimePicturesQueued(title: title, with: core)
                return
            }
            if origin != nil {
                askAhead(title)
                askForArtwork(of: title)
            }
            places.open(title, in: place, from: origin, stays: origin?.standsIn(measures) == true)
        })
    }

    /// The page only comes once the picture has grown over the whole window. Its details are on their way by then.
    private func askAhead(_ title: TitleRef) {
        // The core has one title open, and the page that is still there may be another one's. Frames may be looking for sources too.
        if case .title = places.path(of: place).last { return }
        if HDRFrameCollector.shared.isResolvingTitle { return }
        if core.phase == .ready, !core.isAt(title) { core.send(.openTitle(type: title.type, id: title.id, video: title.video)) }
    }

    /// Cut as the page will want it. Where nothing is known of it yet, the page itself has to wait for the details too.
    private func askForArtwork(of title: TitleRef) {
        guard let address = title.background else { return }
        let cut = measures.titleCut(theme, scale: scale)
        Task { _ = await Pictures.shared.picture(address, cut) }
    }

    @ViewBuilder private var start: some View {
        let isOnScreen = places.isAtStart(of: place) && !stage.covers
        switch place {
        case .home: HomeStart()
        case .search: WhenReady { SearchPage(isOnScreen: isOnScreen) }
        case .discover:
            WhenReady {
                DiscoverPage(start: places.discoverStart.choice, place: place, isOnScreen: isOnScreen,
                             openAddons: { places.open(.addons) })
                    .id(places.discoverStart.id)
            }
        case .calendar: WhenReady { CalendarPage(isOnScreen: isOnScreen) }
        case .library, .addons, .settings: WhenReady { LibraryPage() }
        }
    }
}

private struct HomeStart: View {
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage

    var body: some View {
        WhenReady(showsEarly: true) {
            ZStack {
                HomePage(only: places.only, isOnScreen: places.isAtStart(of: .home) && !stage.covers,
                         openAddons: { places.open(.addons) }, openDownloads: { places.open(.downloads) })
                    // Each begins at its top.
                    .id(places.only)
                    .transition(.opacity)
            }
            .animation(Motion.fade, value: places.only)
        }
    }
}

private struct StepPage: View {
    let step: PageStep
    let place: Place
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage

    var body: some View {
        let isOnScreen = places.isOnTop(step, in: place) && !stage.covers, openAddons = { places.open(.addons) }
        switch step {
        case .title(let title): TitlePage(title: title, isOnScreen: isOnScreen, origin: isOnScreen ? places.origin(of: place) : nil, openAddons: openAddons)
        case .past: PastPage(isOnScreen: isOnScreen)
        case .year(let year): YearPage(number: year, isOnScreen: isOnScreen)
        case .deck: DeckPage(isOnScreen: isOnScreen)
        case .queue: QueuePage()
        case .person(let person): PersonPage(person: person, isOnScreen: isOnScreen)
        case .list(let list): ListPage(list: list, isOnScreen: isOnScreen)
        case .discover(let choice):
            // From Home it can be opened while the core still starts.
            WhenReady {
                DiscoverPage(start: choice, place: place, isOnScreen: isOnScreen, goBack: { places.goBack() }, openAddons: openAddons)
            }
        }
    }
}

// MARK: Add-ons and Settings

private struct SettingsStack: View {
    let place: Place
    @Environment(Places.self) private var places

    var body: some View {
        @Bindable var places = places
        NavigationStack(path: place == .addons ? $places.addons : $places.settings) {
            WhenReady { if place == .addons { AddonsPage() } else { SettingsPage() } }
                .swipesBack()
                .asPage()
                .navigationDestination(for: SettingsStep.self) { SettingsStepPage(step: $0).asPage($0) }
        }
    }
}

// MARK: Every page

/// What was saved has to be opened first. That takes a moment, in which a page stays empty.
private struct WhenReady<Content: View>: View {
    /// The page has something to show before that.
    var showsEarly = false
    @ViewBuilder let content: Content
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme

    var body: some View {
        if case .failed(let problem) = core.phase {
            VStack {
                Notice(icon: .info, title: tr("PPlay couldn’t open what it saved"), text: tr("Try again, or restart the device.")) {
                    Button("Try again") { core.start() }.buttonStyle(.theme(.main, height: 50, fills: true))
                    Text(problem).lettering(13).foregroundStyle(theme.muted).textSelection(.enabled)
                }
            }
            .padding(24)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(theme.background, ignoresSafeAreaEdges: .all)
        } else if showsEarly || core.phase == .ready {
            content
        } else {
            theme.background.color.ignoresSafeArea()
        }
    }
}

extension View {
    /// Pages have a way back of their own, and go beside the camera of an iPhone on its side. Their margins keep clear of it.
    /// - Parameter step: what it shows. Without that, a page that takes another's place is as far down as that one was.
    func asPage(_ step: some Hashable = 0) -> some View { modifier(PageLook()).id(step) }
}

private struct PageLook: ViewModifier {
    @Environment(\.measures) private var measures
    @Environment(\.isEnabled) private var isEnabled

    func body(content: Content) -> some View {
        content
            // What the window's own buttons take isn't passed on into a NavigationStack.
            .safeAreaPadding(.top, measures.buttons)
            .ignoresSafeArea(.container, edges: measures.hasTopBar ? [] : .horizontal)
            .navigationBarBackButtonHidden()
            // Hiding a whole place from VoiceOver isn't passed on into a NavigationStack either.
            .accessibilityHidden(!isEnabled)
            #if os(iOS)
            .toolbar(.hidden, for: .navigationBar)
            #endif
    }
}
