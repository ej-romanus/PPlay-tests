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

    var body: some View {
        PlacesView()
            .overlay { Intro() }
            .sheet(isPresented: $places.addsAddon, onDismiss: openWaiting) { AddAddonSheet() }
            // What was watched moves to another place on Home, so nothing goes back to where it came from.
            .onChange(of: stage.covers) { places.forgetOrigins() }
            .showsFilms(of: stage)
            .alert("Something went wrong", isPresented: hasNotice, presenting: core.notice) { _ in
                Button("OK", role: .cancel) {}
            } message: { Text($0.text) }
            .modifier(FindsDownloads())
            .onOpenURL { url in
                if url.isFileURL {
                    Errands.shared.next = .file(url)
                } else if let link = WidgetLink(url) {
                    Errands.shared.next = Errand(link)
                } else if url.scheme != WidgetLink.scheme { open(url.absoluteString) }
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
            .task { if !Device.isTesting { await settleIn() } }
            .modifier(PlansNotices())
            .modifier(AsksWhatIsComing())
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
                    stage.close()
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
        } else { open(first.absoluteString) }
        return true
    }
    #endif

    // MARK: Links from outside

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
            stage.close()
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

    // MARK: Notices

    /// The other kinds show where they belong, or sort themselves out. Over a film or a sheet it would not be seen, so it
    /// waits until they are gone.
    private var hasNotice: Binding<Bool> {
        Binding {
            guard !stage.covers, !places.addsAddon else { return false }
            return switch core.notice?.kind {
            case .addonNotChanged, .addonsNotSent, .notStored, .other: true
            default: false
            }
        } set: { if !$0 { core.notice = nil } }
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

/// The places on top of each other. Only one can be seen, and the others stay as they were left.
private struct PlacesView: View {
    @Environment(Places.self) private var places
    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures
    @Environment(\.theme) private var theme

    var body: some View {
        let hasTopBar = measures.hasTopBar
        ZStack(alignment: .topLeading) {
            theme.background.color.ignoresSafeArea()
            ZStack {
                ForEach(Place.allCases) { place in
                    if places.visited.contains(place) { PlaceView(place: place, isCurrent: places.current == place) }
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
        .onChange(of: measures.window) { places.forgetOrigins(); Glances.shared.close() }
        .onChange(of: hasTopBar, initial: true) { places.layOut(hasTopBar: hasTopBar) }
        .onChange(of: places.hasTint) { _, hasTint in
            guard !hasTint else { return }
            look.tint = nil
            look.isOverArtwork = false
        }
        // Its artwork lies under the clock. Another place sees to that itself.
        .onChange(of: isSigningIn && !hasTopBar) { _, isOver in if places.current == .settings { look.isOverArtwork = isOver } }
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
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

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
        .animation(reducesMotion ? nil : isCurrent ? Motion.quick(reduced: false) : .linear(duration: 0.01).delay(0.18), value: isCurrent)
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

    var body: some View {
        NavigationStack(path: Binding { places.path(of: place) } set: { places.pages[place] = $0 }) {
            start
                .swipesBack()
                .asPage()
                .navigationDestination(for: PageStep.self) { StepPage(step: $0, place: place).asPage() }
        }
        .environment(\.openTitle, OpenTitle { title, origin in
            if HDRFrameCollector.shared.isPickMode, title.type == "movie", core.givesSources {
                HDRFrameCollector.shared.toggleQueued(title: title, with: core)
                return
            }
            if origin != nil { askAhead(title) }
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
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        WhenReady(showsEarly: true) {
            ZStack {
                HomePage(only: places.only, isOnScreen: places.isAtStart(of: .home) && !stage.covers,
                         openAddons: { places.open(.addons) }, openAccount: { places.open(.account) },
                         openDownloads: { places.open(.downloads) })
                    // Each begins at its top.
                    .id(places.only)
                    .transition(.opacity)
            }
            .animation(Motion.quick(reduced: reducesMotion), value: places.only)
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
                .navigationDestination(for: SettingsStep.self) { SettingsStepPage(step: $0).asPage() }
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
                Notice(icon: .info, title: tr("PPlay couldn’t open what it saved"), text: problem) {
                    Button("Try again") { core.start() }.buttonStyle(.theme(.main, height: 50, fills: true))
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
    fileprivate func asPage() -> some View { modifier(PageLook()) }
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
