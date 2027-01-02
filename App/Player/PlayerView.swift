import SwiftUI
import UniformTypeIdentifiers

struct PlayerView: View {
    let about: FilmAbout?
    /// Where the film came from. `nil` for a link, which has no other sources and no next episode.
    private let showing: Showing?
    private let connect: (PlayerModel, Companion) -> Void
    /// Where the viewer had stopped, for a film that begins at its start all the same.
    private let passedOver: TimeInterval?
    /// It took over from another film or episode in the player.
    private let follows: Bool

    @State private var model: PlayerModel
    @State private var companion: Companion
    @State private var after = AfterFilm()
    @State private var fingers: Fingers
    @State private var showsControls: Bool
    /// They go by themselves, and more softly than under a finger.
    @State private var leavesSlowly = false
    @State private var panel: PlayerPanel?
    @State private var importsSubtitles = false
    @State private var importFailed = false
    @State private var asksForLink = false
    /// A picture of the film, to keep or send.
    @State private var picture: FilmPicture?
    /// Into a field in a panel.
    @State private var isWriting = false
    @AppStorage(PlayerButtons.key) private var keptButtons = ""
    @State private var subtitleLink = ""
    /// What to watch next came up before the credits were over.
    @State private var showsAfter = false
    /// The list of the film's other sources.
    @State private var choosesSource = false
    @State private var dragging = false
    /// Where the film was when that began.
    @State private var draggedFrom: TimeInterval?
    /// iOS shows its list of televisions.
    @State private var picksRoute = false
    /// There has been a picture, so the opening screen doesn't come back.
    @State private var hasShown = false
    /// It was opened ahead, so there is a picture in a moment, and the opening screen's words would only flash.
    @State private var isReady: Bool
    @State private var touched = Date()
    /// It has been paused for a while with nobody there, so it says what it is.
    @State private var isResting = false
    /// Someone sent the controls away to look at the picture that stands still.
    @State private var wantsPicture = false
    /// More was opened to see which player has the film.
    @State private var asksPlayer = false
    /// How far the film went up, above a sheet on an upright screen.
    @State private var filmIsUp = 0.0
    @AppStorage("ShowsPlaybackInfo") private var showsStatistics = false
    #if os(macOS)
    @FocusState private var focused: Bool
    #else
    @State private var pointer: CGPoint?
    #endif
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Environment(\.theme) private var theme
    @Environment(Core.self) private var core
    #if os(macOS)
    @Environment(\.closeCover) private var leave
    #else
    @Environment(\.dismiss) private var leave
    #endif

    init(_ play: Showing.Play, of showing: Showing) {
        about = showing.about
        self.showing = showing.hasMore ? showing : nil
        passedOver = play.passedOver
        // SwiftUI makes this view again and again, and only keeps the player of the first one.
        let model = play.model ?? .usual(play.item, wishes: showing.wishes)
        _model = State(initialValue: model)
        follows = play.follows
        // One that is on the device is there as fast, but its artwork is part of how a film begins by hand.
        _isReady = State(initialValue: play.model != nil || play.follows && play.item.url.isFileURL)
        // One that follows by itself begins with a clear picture.
        _showsControls = State(initialValue: showing.alone == 0 || Device.readsScreenAloud)
        _companion = State(initialValue: Companion(model: model, number: play.number, showing: showing.hasMore ? showing : nil,
                                                           sleep: showing.sleep))
        #if os(macOS)
        let levels: Levels? = nil
        #else
        let levels: Levels? = DeviceLevels()
        #endif
        _fingers = State(initialValue: Fingers(model: model, levels: levels, isLocked: showing.isLocked))
        connect = { model, companion in
            model.onVideo = { [weak companion] in
                companion?.plays($0)
                play.onVideo($0)
            }
            model.onProgress = play.onProgress
            model.onRenew = play.onRenew
            model.givesWay = play.givesWay
            model.onTouch = { [weak companion] in companion?.touched() }
            model.reaches = Reach.answers
            model.onAdd = { [weak showing] in showing?.keeps($0) }
            model.onSkip = { [weak companion] in companion?.help.skipped($0) }
            model.mayRepeat = { [weak companion] in companion?.sleep.choice != .atEnd }
            // The core hears about the end before the next episode starts.
            model.onReport = { [weak companion] in
                if companion?.isAboutFilm($0) != false { play.onReport?($0) }
                companion?.hears($0)
            }
        }
    }

    var body: some View {
        ZStack {
            // The next episode's player only opens it once it has a size. Nobody sees it below the black.
            if let coming = showing?.coming?.model?.picture { PlayerSurface(picture: coming).ignoresSafeArea().accessibilityHidden(true) }
            Color.black.ignoresSafeArea()
            TurnedPicture(picture: isElsewhere || isOnScreen ? nil : model.picture, turns: model.turns, shade: shade, fade: leavesSlowly && !showsControls ? Self.slowly : 0.18, held: fingers.picture)
                .offset(y: -filmIsUp)
            // Two films don't meet, and the next one's picture comes up through this.
            Color.black.ignoresSafeArea().opacity(companion.isLeaving || comesThroughBlack && !hasShown ? 1 : 0)
                .animation(fading, value: companion.isLeaving).allowsHitTesting(false).accessibilityHidden(true)
            #if os(iOS)
            // It belongs to the player, so the television is this app's only while a film is open.
            TelevisionLink(picture: isOnScreen && !isElsewhere ? model.picture : nil, isWanted: goesOnScreen).frame(width: 0, height: 0).accessibilityHidden(true)
            #endif
            touchArea.ignoresSafeArea().accessibilityHidden(true)
            if case .failed(let reason) = model.phase {
                FilmFailure(model: model, about: film, reason: reason, hasShown: hasShown, onOtherSource: otherSource) { close() }
            } else {
                if hasShown {
                    PlayerSpace { layout in over(measured(layout)) }.opacity(fingers.isCarried || companion.isLeaving ? 0 : 1)
                        .allowsHitTesting(!companion.isLeaving).accessibilityHidden(companion.isLeaving).animation(fading, value: companion.isLeaving)
                    if companion.isLeaving { NextOnItsWay { close() } }
                } else if !comesThroughBlack {
                    FilmOpening(model: model, about: film, isQuiet: isReady, before: showing?.change?.opening, onOtherSource: otherSource) { close() }.transition(.opacity)
                }
                // One can come while the film still opens. It would lie on the place that a finger moves to, and on a panel.
                if let notice = model.notice, !isDragging, !fingers.isCarried, panel == nil {
                    PlayerSpace { FilmNote(text: notice, layout: $0, button: model.noticeButton, undo: model.undoNotice == nil ? nil : model.undo) }.transition(.opacity)
                }
            }
            SleepScreen(isDark: companion.sleep.isAsleep && !isOnScreen && !model.onTelevision, onTouch: companion.touched)
        }
        .accessibilityIgnoresInvertColors()
        .preferredColorScheme(.dark)        // for menus and the keyboard, which lie over the film
        .persistentSystemOverlays(seesControls ? .automatic : .hidden)
        #if os(macOS)
        .focusable()
        .focusEffectDisabled()
        .focused($focused)
        .onKeyPress(phases: [.down, .repeat], action: pressed)
        .onChange(of: isWriting) { PlayingNow.shared.isWriting = isWriting }
        #else
        .accessibilityAction(.magicTap) { press(.play) }
        .accessibilityAction(.escape) { if !putsCardAway() { press(.close) } }
        .defersSystemGestures(on: fingers.isLocked ? .all : [])
        .onContinuousHover(perform: follow)
        #endif
        .onAppear {
            #if os(macOS)
            focused = true
            PlayingNow.shared.opens(model)
            PlayingNow.shared.press = press
            #endif
            connect(model, companion)
            companion.sleep.model = model
            #if os(macOS)
            // It may have been opened ahead, before the volume was changed.
            model.setVolume(Volume.saved)
            #endif
            if let manner = showing?.manner {
                manner.apply(to: model)
                fingers.loop = manner.loop
            }
            fingers.keeps = { [weak showing, weak model, weak fingers] in
                if let model, let fingers { showing?.manner = Manner(of: model, fingers) }
            }
            model.start()
        }
        .onDisappear {
            companion.close()
            model.close()
        }
        .task {
            guard isReady else { return }
            try? await Task.sleep(for: .seconds(follows ? 2.5 : 1.5))
            if !Task.isCancelled { withAnimation(reducesMotion ? nil : .easeOut(duration: 0.3)) { isReady = false } }
        }
        .task(id: touched) {
            try? await Task.sleep(for: .seconds(4))
            // A pointer that rests on the timeline looks at a picture there.
            var waited = 0.0
            while companion.previews.glance != nil, waited < 10, !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(500))
                waited += 0.5
            }
            guard !Task.isCancelled, canHide else { return }
            show(controls: false, slowly: true)
        }
        .onChange(of: canHide) { touched = Date() }
        .task(id: Rest(isPossible: mayRest, touched: touched)) {
            // The film plays on at once, so nothing fades away over it.
            isResting = false
            guard mayRest else { return }
            try? await Task.sleep(for: .seconds(5))
            if !Task.isCancelled { withAnimation(Motion.fade) { isResting = true } }
        }
        .onChange(of: dragging || fingers.isMoving || fingers.isCarried || panel != nil || hasSheet, initial: true) { companion.isBusy = $1 }
        .onChange(of: dragging) {
            if let draggedFrom, !dragging { fingers.moved(from: draggedFrom) }
            draggedFrom = dragging ? model.time : nil
        }
        .onChange(of: choosesSource) { showing?.listsSources = choosesSource }
        .onChange(of: fingers.isLocked) { showing?.isLocked = fingers.isLocked }
        .onChange(of: Manner(of: model, fingers)) { showing?.manner = $1 }
        // Whatever makes the film play on, it is the film that is there again.
        .onChange(of: model.paused) { if !model.paused { showsAfter = false } }
        // It has buttons that someone has to be able to press.
        .onChange(of: companion.isAsking) { if companion.isAsking { fingers.unlock() } }
        .onChange(of: model.showing) {
            guard model.showing, !hasShown else { return }
            // The film comes up through its artwork.
            withAnimation(.easeOut(duration: 0.4)) { hasShown = true }
            touched = Date()
            if let showing, showing.alone > 0, let detail = film.detail { fingers.say(PlayerWords.episode(detail), for: .seconds(2.5)) }
            showing?.hasPicture()
            if let passedOver { fingers.moved(from: passedOver) }
            #if DEBUG
            // To look at one without touching anything: `-panel picture`.
            if let panel = UserDefaults.standard.string(forKey: "panel").flatMap(PlayerPanel.init) { self.panel = panel }
            // And to see what comes up in a pause: `-pause YES`.
            if UserDefaults.standard.bool(forKey: "pause"), !model.paused { model.togglePlay() }
            // To see what a skip looks like: `-skips back` or `-skips forward` does one again and again, without touching the controls.
            if let skips = UserDefaults.standard.string(forKey: "skips") {
                Task {
                    while model.phase != .ended {
                        if skips != "back", model.time > model.duration / 2 { model.seek(to: 0) }
                        fingers.skip(skips == "back" ? -1 : 1)
                        try? await Task.sleep(for: .milliseconds(800))
                    }
                }
            }
            // Another place in the film, or so much before its end: `-at 20`, `-left 20`. A number below 0 would be taken for a name.
            let left = UserDefaults.standard.double(forKey: "left"), place = left > 0 ? -left : UserDefaults.standard.double(forKey: "at")
            if place != 0 {
                Task {
                    while model.duration <= 0, model.phase != .ended { try? await Task.sleep(for: .milliseconds(100)) }
                    model.seek(to: place < 0 ? model.duration + place : place)
                }
            }
            #endif
        }
        .onChange(of: showing?.offers ?? [], initial: true) { model.offer($1) }
        .onChange(of: Around(film: film, hasNext: showing?.next != nil), initial: true) { model.lockScreen = lockScreen }
        .onChange(of: core.isOffline, initial: true) { model.isOffline = $1 }
        .onChange(of: model.trouble) { if model.trouble != nil, PlaybackSettings.changesSource, !companion.isBusy { leaveSource() } }
        .offers($picture)
        .onChange(of: model.subtitles.count) { companion.help.look() }
        .modifier(SubtitleSeeker(model: model, companion: companion, panel: $panel))
        .onSoundOff(of: model) { companion.help.soundIs(off: $0) }
        .onChange(of: model.phase) {
            if case .failed = model.phase { fingers.unlock() }
            if model.phase == .ended, showing?.next == nil { fingers.unlock() }
            // What comes next has the screen for itself, and so has the question whether anyone is still there.
            if model.phase == .ended, ending == .nothing, !companion.isLeaving { show(controls: true) }
            if case .failed = model.phase { panel = nil }
        }
        .fileImporter(isPresented: $importsSubtitles, allowedContentTypes: Self.subtitleTypes) { result in
            do { try model.addSubtitles(from: result.get()) } catch { importFailed = true }
        }
        .sheet(isPresented: $model.choosesVideo, onDismiss: {
            // Without a video there is nothing to play.
            if model.item.magnet?.file == nil { close() }
        }) { VideoPicker(model: model).themed().preferredColorScheme(theme.isLight ? .light : .dark) }
        .modifier(OtherSources(showing: showing, isPresented: $choosesSource))
        .alert("Subtitles from a link", isPresented: $asksForLink) {
            TextField("https://", text: $subtitleLink).autocorrectionDisabled()
                #if os(iOS)
                .keyboardType(.URL).textInputAutocapitalization(.never)
                #endif
            Button("Add") { if !model.addSubtitles(at: subtitleLink) { importFailed = true }; subtitleLink = "" }
            Button("Cancel", role: .cancel) { subtitleLink = "" }
        }
        .alert("That subtitle file couldn’t be opened.", isPresented: $importFailed) { Button("OK", role: .cancel) {} }
        #if os(macOS)
        .modifier(MacPlayer(model: model, companion: companion, fingers: fingers, showsControls: $showsControls, isFree: panel == nil && !hasSheet && model.phase == .ready,
                            focused: $focused, touch: touch) { close() })
        #endif
    }

    private static let subtitleTypes = ["srt", "ass", "ssa", "vtt", "sub", "sup"].compactMap { UTType(filenameExtension: $0) } + [.plainText]

    private var film: FilmAbout {
        guard let about else { return FilmAbout(title: model.item.title) }
        // A torrent's title changes with the video that is chosen in it.
        guard model.item.magnet != nil, !model.item.keepsTitle else { return about }
        return FilmAbout(title: model.item.title, art: about.art, poster: about.poster, logo: about.logo, source: about.source)
    }

    private var otherSource: (() -> Void)? { showing.map { showing in { [model] in showing.playAnother(hasPlace: model.time >= 10) } } }

    /// For a stream that stalls, or one that is too large for the connection.
    private func leaveSource() {
        guard !model.waitsForInternet else { return }
        showing?.playAnother(isSmaller: model.trouble == .slow, hasPlace: model.time >= 10)
    }

    /// What the lock screen's words and buttons follow from.
    private struct Around: Equatable {
        var film: FilmAbout
        var hasNext: Bool
    }

    private var lockScreen: LockScreen {
        LockScreen(detail: film.detail, art: film.art ?? film.poster, onNext: showing?.next == nil ? nil : { [weak companion] in companion?.playNext() })
    }

    // MARK: Over the film

    /// The sheet with the tracks brings its own, and the film shows through it. Whoever moves the subtitles sees the film as it is.
    private var shade: FilmShade? {
        guard hasShown, seesControls, !fingers.isCarried, !isOnScreen, panel != .tracks, panel != .moveSubtitles else { return nil }
        if case .failed = model.phase { return nil }
        let shade = FilmShade(stops: theme.scrim, turns: model.turns, shape: model.turns % 2 == 0 ? model.shape : 1 / max(0.01, model.shape),
                              fills: model.choices.fills)
        // Nobody can judge a picture through a shade, and most panels change something in it.
        return panel != nil ? shade.atEnds : shade
    }

    /// With how high the picture is, as it stands on the screen.
    private func measured(_ layout: PlayerLayout) -> PlayerLayout {
        guard !isElsewhere, !isOnScreen, !model.onTelevision, model.shape > 0 else { return layout }
        var layout = layout
        layout.picture = SubtitleArea.picture(shape: model.turns % 2 == 0 ? model.shape : 1 / model.shape, in: layout.size, fills: model.choices.fills)
        return layout
    }

    private func over(_ layout: PlayerLayout) -> some View {
        ZStack {
            if model.onTelevision || isOnScreen { TelevisionNote(name: model.airPlayName, layout: layout, ways: fingers.isLocked ? .init() : model.televisionWays, tryAnother: tryTelevision) }
            if model.buffering || !model.showing && !model.choosesVideo {
                FilmWaiting(model: model, layout: layout, showsMiddle: showsMiddle(layout))
            }
            WhileTag(companion: companion, fingers: fingers, layout: layout, showsControls: seesControls)
            TouchNotes(fingers: fingers, model: model, previews: companion.previews, layout: layout, showsControls: seesControls, showsMiddle: showsMiddle(layout))
            LoopKeeper(fingers: fingers, model: model)
            if let showing { AfterFilmFinder(after: after, model: model, showing: showing, isLeaving: companion.isLeaving) }
            if panel == nil, !isOnScreen { SplitLine(model: model, layout: layout, touch: touch) }
            if seesControls, panel != .moveSubtitles { controls(layout).transition(reducesMotion ? .fade : .opacity) }
            if isResting {
                RestingFilm(about: film, details: showing?.details, video: showing?.title?.video, layout: layout).transition(.opacity)
            } else if !isDragging, panel == nil, companion.previews.landing == nil, !companion.isLeaving {
                if companion.upNext.card?.isLarge != true, !fingers.isLocked, !showsAfter { offers(layout) }
                atEnd(layout)
            }
            if fingers.isLocked { LockedScreen(fingers: fingers, layout: layout) }
            if showsStatistics { StatisticsCard(model: model, layout: layout) }
            PlayerPanels(model: model, companion: companion, layout: layout, open: $panel, showsStatistics: $showsStatistics,
                         dragging: Binding(get: { isDragging }, set: { dragging = $0 }),
                         onAddFile: { importsSubtitles = true }, onAddLink: { asksForLink = true }, buttons: row(layout), possible: possible, act: act,
                         download: panel == .more ? download : nil, onPicture: { picture = FilmPicture(url: $0) }, fingers: fingers, isWriting: $isWriting,
                         sourceCount: showing?.sourceCount, asksPlayer: asksPlayer, touch: touch)
        }
        .environment(\.feelsPress, true)
        .onChange(of: covered(layout), initial: true) { model.setCovered($1) }
        // From the start too: these controls are made anew after a film that failed, and by then the panel is gone.
        .onChange(of: panel?.lifts(in: layout) == true ? layout.filmGoesUp : 0, initial: true) { _, up in
            guard filmIsUp != up else { return }
            withAnimation(Motion.quick(reduced: reducesMotion)) { filmIsUp = up }
        }
        .onChange(of: panel?.coversSubtitles(in: layout) == true) { model.coverSubtitles($1 && !isOnScreen) }
        .onChange(of: panel, initial: true) {
            model.laidOver(panel?.rawValue)
            if panel != nil {
                wantsPicture = false
                // Someone opened it by a key or a click on the film. A panel goes with the bar, and with what closes it beside it.
                if !showsControls { show(controls: true) }
            }
            if panel != .more { asksPlayer = false }
        }
        .onChange(of: model.paused) { if !model.paused { wantsPicture = false } }
        // This screen is the remote then, and there is no film on it to cover.
        .onChange(of: model.onTelevision || isOnScreen, initial: true) { if $1 { show(controls: true) } }
    }

    private func tryTelevision(simpler: Bool) {
        model.tryTelevision(simpler: simpler)
        touch()
    }

    /// What can be done with the place where the film is.
    @ViewBuilder private func offers(_ layout: PlayerLayout) -> some View {
        if companion.upNext.card == nil { SkipButton(companion: companion, layout: layout, showsControls: seesControls) }
        // These stand in the same corner.
        if let trouble = model.trouble, showing != nil, model.phase == .ready, !model.waitsForInternet {
            TroubleButton(trouble: trouble, layout: layout, showsControls: seesControls, action: leaveSource)
        } else if fingers.cameFrom == nil, companion.wayBack != .none, showing?.left != nil {
            WayBackButton(companion: companion, layout: layout, showsControls: seesControls)
        } else {
            ReturnButton(fingers: fingers, layout: layout, showsControls: seesControls, touch: touch)
        }
    }

    @ViewBuilder private func atEnd(_ layout: PlayerLayout) -> some View {
        switch ending {
        case .next:
            EndPage(companion: companion, layout: layout, again: { companion.upNext.dismiss(); model.play() }) { close() }.transition(.opacity)
        case .nothing where !showsAfter:
            UpNextCard(companion: companion, layout: layout, showsControls: seesControls, hasMore: !after.titles.isEmpty, onMore: showAfter) { close() }
                .allowsHitTesting(!fingers.isLocked)
        default:
            AfterPage(titles: after.titles, showing: showing, layout: layout, isOver: ending == .after, again: model.play) { close() }.transition(.opacity)
        }
    }

    /// Everything over the film goes with its picture.
    private var fading: Animation? { companion.fade > 0 ? .easeIn(duration: companion.fade) : nil }

    /// The next one was opened ahead, so there is nothing between the two but black. One that was started by hand has its artwork there.
    private var comesThroughBlack: Bool { follows && isReady }

    private var ending: Companion.Over {
        Companion.over(hasEnded: model.phase == .ended, isLeaving: companion.isLeaving, card: companion.upNext.card, hasNext: showing?.next != nil,
                       isKnown: showing?.title.map { !$0.isSeries || showing?.details != nil } ?? false)
    }

    private func showAfter() {
        model.pause()
        withAnimation(Motion.quick(reduced: reducesMotion)) { showsAfter = true }
        touch()
    }

    /// The gesture that goes back closes the film, but whoever listens also uses it to be rid of what just came up.
    private func putsCardAway() -> Bool {
        guard Device.readsScreenAloud, model.phase != .ended, case .next = companion.upNext.card else { return false }
        companion.upNext.dismiss()
        touch()
        return true
    }

    /// What lies over the lower edge of the film, in hundredths of its height.
    private func covered(_ layout: PlayerLayout) -> Int {
        #if os(iOS)
        // The controls stay on this screen.
        if isOnScreen {
            return edge(in: TelevisionScreen.shared.size)
        }
        #endif
        let card: PlayerLayout.Card? = switch companion.upNext.card {
        case _ where isDragging || panel != nil || companion.showing?.next == nil: nil
        case nil, .over: nil
        case .next where companion.upNext.card?.isSmall == true || seesControls && layout.isLow: .pill
        default: .box
        }
        return max(panel == .moveSubtitles ? 0 : edge(in: layout.size), layout.covered(byDock: seesControls && panel != .moveSubtitles, bar: panel, tracks: panel == .tracks, card: card))
    }

    private func edge(in size: CGSize) -> Int {
        let place = model.choices.subtitleLook.sideways
        return model.usesApple && place.isFree ? 0 : SubtitleArea.edge(shape: model.shape, in: size, place: place, fills: model.choices.fills)
    }

    private func controls(_ layout: PlayerLayout) -> some View {
        PlayerControls(model: model, companion: companion, fingers: fingers, about: film, layout: layout, showsMiddle: showsMiddle(layout),
                       buttons: row(layout), panel: $panel,
                       dragging: Binding(get: { isDragging }, set: { dragging = $0 }), touched: touched,
                       touch: touch, onLabels: askPlayer, onClose: { close() }, act: act, hold: hold) {
            #if os(macOS)
            FullScreenButton(isBig: layout.isBig)
            #else
            AirPlayButton(isOpen: $picksRoute).frame(width: 46, height: 46).accessibilityLabel("AirPlay")
            #endif
        } atEnd: {
            #if os(macOS)
            VolumeControl(model: model, touch: touch)
            #endif
        }
    }

    /// The labels at the top open More at the line that says which player has the film.
    private func askPlayer() {
        asksPlayer = panel != .more
        panel = asksPlayer ? .more : nil
        touch()
    }

    // MARK: Buttons

    /// What this film has any use for.
    private var possible: Set<PlayerButton> {
        var all: Set<PlayerButton> = [.speed, .tracks, .picture, .moment, .sleep, .turn]
        if model.chapters.count > 1 { all.insert(.chapters) }
        if showing != nil { all.insert(.sources) }
        if hasEpisodes { all.insert(.episodes) }
        if showing?.next != nil { all.insert(.next) }
        if model.smallWindow != .unavailable { all.insert(.window) }
        all.insert(.fill)
        #if os(iOS)
        all.formUnion([.lock, .airplay])
        #endif
        return all
    }

    private func row(_ layout: PlayerLayout) -> [PlayerButton] { PlayerButtons(keptButtons).row(of: possible, most: layout.mostButtons) }

    private func act(_ button: PlayerButton) {
        switch button {
        case .next: companion.playNext()
        case .sources: (panel, choosesSource) = (nil, true)
        case .fill: fingers.setFills(!model.choices.fills)
        case .turn: model.turnPicture()
        case .window:
            panel = nil
            model.toggleSmallWindow()
        case .lock:
            panel = nil
            onLock?()
        default: break
        }
        touch()
    }

    private func hold(_ button: PlayerButton) {
        fingers.hold(button, sleep: companion.sleep)
        touch()
    }

    /// Keeps what plays on the device. `nil` for a link, and for what is on the device already.
    private var download: (name: String, act: () -> Void)? {
        guard let showing, showing.download != nil || showing.canDownload else { return nil }
        if let download = showing.download { return (DownloadWords.now(download), { panel = nil; fingers.say(DownloadWords.now(download)) }) }
        return (tr("Download it"), {
            panel = nil
            fingers.say(tr("Starting the download"))
            Task { fingers.say(await showing.startDownload() ?? tr("It downloads while you watch")) }
        })
    }

    private var canHide: Bool {
        model.phase == .ready && !model.paused && !isDragging && !fingers.isCarried && (panel == nil || panel == .speed) && !picksRoute && !hasSheet
            && !model.onTelevision && !isOnScreen && !Device.readsScreenAloud && !Device.menuIsOpen && !staysAsItIs
    }

    /// For tests that tap, on Macs where four seconds are over before the finger is there: `-stays YES`.
    private var staysAsItIs: Bool {
        #if DEBUG
        UserDefaults.standard.bool(forKey: "stays")
        #else
        false
        #endif
    }

    private struct Rest: Equatable {
        var isPossible: Bool
        var touched: Date
    }

    private var mayRest: Bool {
        model.phase == .ready && model.paused && hasShown && !wantsPicture && !showsAfter && !companion.sleep.isAsleep && !companion.isLeaving && !isDragging && panel == nil && !hasSheet && !picksRoute && !fingers.isLocked
            && !model.onTelevision && !isOnScreen && !isElsewhere && !companion.isAsking && !Device.readsScreenAloud && !Device.menuIsOpen && !staysAsItIs
    }

    private var seesControls: Bool { showsControls && !fingers.isLocked && !isResting && !showsAfter }
    /// The large buttons. A card would cover some of them and a sheet all, and on an iPhone on its side the question whether anyone is still
    /// there lies over them, and has its own way on.
    private func showsMiddle(_ layout: PlayerLayout) -> Bool {
        seesControls && !isDragging && (panel.map { $0.isBar && $0 != .moveSubtitles && $0 != .sleep } ?? true) && !(companion.isAsking && layout.isLow)
    }
    /// With the timeline or on the picture.
    private var isDragging: Bool { dragging || fingers.isMoving }

    /// Our own small window has the picture. Apple's leaves it here.
    private var isElsewhere: Bool { SmallWindow.isOurs && model.smallWindow == .open }

    /// A television on a cable, or one that this screen is mirrored to, shows the film and nothing else.
    private var isOnScreen: Bool {
        #if os(iOS)
        goesOnScreen && TelevisionScreen.shared.isThere
        #else
        false
        #endif
    }

    /// mpv's picture stays here, and mirrored it is there all the same.
    private var goesOnScreen: Bool { model.usesApple && hasShown && !model.onTelevision }

    private var hasSheet: Bool { importsSubtitles || asksForLink || choosesSource || model.choosesVideo || picture != nil }
    private var hasEpisodes: Bool { showing?.details.map { $0.videos.count > 1 && $0.videos.contains { $0.number != nil } } ?? false }

    /// The viewer did something. What happens by itself only sets `touched`.
    private func touch() {
        touched = Date()
        companion.touched()
    }

    private static let slowly = 0.4

    /// - Parameter slowly: nobody asked for it, and a film that brightens at once draws the eye.
    private func show(controls: Bool, slowly: Bool = false) {
        leavesSlowly = slowly
        if controls { wantsPicture = false }
        withAnimation(slowly && !reducesMotion ? .easeOut(duration: Self.slowly) : Motion.quick(reduced: reducesMotion)) {
            showsControls = controls
            // The speeds went on for as long as somebody tried them.
            if !controls, panel == .speed { panel = nil }
        }
    }

    private func close() {
        #if os(iOS)
        // The curtain is a picture of the screen, and would have the wrong shape over one that turns.
        if Sideways.shared.isHeld {
            Sideways.shared.turnBack()
            Task {
                try? await Task.sleep(for: .milliseconds(350))
                Curtain.fade { leave() }
            }
            return
        }
        #endif
        Curtain.fade { leave() }
    }

    private func escape() {
        if panel != nil {
            panel = nil
            return
        }
        #if os(macOS)
        if putsCardAway() { return }
        if MainWindow.shared.fillsScreen { return MainWindow.shared.toggleFullScreen() }
        #endif
        close()
    }

    // MARK: Keys

    private func press(_ key: FilmKey) {
        if companion.sleep.isAsleep { return touch() }
        if showsAfter {
            // Back to the credits, which stand still behind the page.
            if key == .play || key == .close { model.play() }
            return
        }
        if fingers.isLocked { return key == .close ? fingers.unlock() : fingers.offerUnlock() }
        if case .failed = model.phase, key != .play, key != .close { return }
        // The film stands still for that.
        if panel == .moveSubtitles, key != .close { return }
        switch key {
        case .play where companion.isAsking: companion.playNext()
        case .take:
            switch companion.upNext.card {
            case nil: if companion.skipper.offer != nil { companion.skip() }
            case .over: if !after.titles.isEmpty { showAfter() }
            default: companion.playNext()
            }
        case .skip where companion.skipper.offer != nil: companion.skip()
        case .next: if showing?.next != nil { companion.playNext() } else { fingers.say(showing?.title?.isSeries == false ? tr("Nothing plays after this one.") : tr("No next episode")) }
        case .episodes: if hasEpisodes { panel = panel == .episodes ? nil : .episodes }
        case .statistics: showsStatistics.toggle()
        case .close: escape()
        case .frame, .lastFrame:
            fingers.press(key)
            wantsPicture = true
        default: fingers.press(key)
        }
        touch()
    }

    private func jump(to tenth: Int) {
        guard panel != .moveSubtitles, !showsAfter else { return }
        if companion.sleep.isAsleep { return touch() }
        fingers.isLocked ? fingers.offerUnlock() : fingers.jump(toTenth: tenth)
        touch()
    }

    // MARK: On the picture

    #if os(macOS)
    private var touchArea: some View {
        ClickArea(onClick: { model.togglePlay(); touch() }, onDoubleClick: MainWindow.shared.toggleFullScreen)
            .gesture(MagnifyGesture().onEnded { fingers.setFills($0.magnification > 1) })
    }

    private var onLock: (() -> Void)? { nil }

    /// What the Playback menu has is the menu's.
    private func pressed(_ press: KeyPress) -> KeyPress.Result {
        guard !isWriting, press.modifiers.isDisjoint(with: [.command, .control, .option]) else { return .ignored }
        if let tenth = FilmKey.tenth(press.key) {
            if press.phase == .down { jump(to: tenth) }
            return .handled
        }
        // A key without a meaning would beep over the film. Tab goes from button to button.
        guard let key = FilmKey.of(press.key) else { return press.key == .tab ? .ignored : .handled }
        if press.phase == .down || key.repeats { self.press(key) }
        return .handled
    }
    #else
    private var touchArea: some View {
        FilmTouches(fingers: fingers, takesKeys: !hasSheet && !importFailed && !isWriting, movesPicture: movesPicture) { touched in
            switch touched {
            case .somewhere: return companion.touched()
            case .once:
                if !fingers.isLocked {
                    let shows = isResting || !showsControls
                    show(controls: shows)
                    wantsPicture = model.paused && !shows
                }
            case .did: break
            case .play: if companion.isAsking { companion.playNext() } else { fingers.togglePlay() }
            case .more: if hasShown { panel = .more }
            case .leave: return close()
            case .key(let key): return press(key)
            case .tenth(let tenth): return jump(to: tenth)
            }
            touch()
        }
    }

    /// Fingers can take hold of it: it is here, and nothing but the controls lies over it.
    private var movesPicture: Bool {
        if case .failed = model.phase { return false }
        return hasShown && !dragging && !showsAfter && panel == nil && !hasSheet && !picksRoute && !isElsewhere && !isOnScreen && !model.onTelevision
    }

    private var onLock: (() -> Void)? {
        {
            show(controls: false)
            fingers.lock()
        }
    }

    /// An iPad's pointer brings the controls up, unless it only trembles.
    private func follow(_ phase: HoverPhase) {
        guard case .active(let place) = phase else { return pointer = nil }
        guard let last = pointer else { return pointer = place }
        guard hypot(place.x - last.x, place.y - last.y) >= 12 else { return }
        pointer = place
        if companion.sleep.isAsleep { return touch() }
        guard !fingers.isLocked, !fingers.isMoving else { return }
        if !showsControls { show(controls: true) }
        if Date().timeIntervalSince(touched) > 0.5 { touch() }
    }
    #endif
}

/// The film, turned by quarters. Its subtitles turn along, for someone who watches lying down.
private struct TurnedPicture: View {
    let picture: PlatformView?
    let turns: Int
    let shade: FilmShade?
    let fade: TimeInterval
    let held: HeldPicture

    var body: some View {
        GeometryReader { area in
            let isAcross = turns % 2 == 1, size = area.size
            PlayerSurface(picture: picture, shade: shade, fade: fade, held: held, turns: turns)
                .frame(width: isAcross ? size.height : size.width, height: isAcross ? size.width : size.height)
                .rotationEffect(.degrees(Double(turns) * -90))
                .position(x: size.width / 2, y: size.height / 2)
        }
        .ignoresSafeArea()
    }
}

/// What is different from usual for a while. By itself, so that a finger's every move doesn't draw the whole player again.
private struct WhileTag: View {
    let companion: Companion
    let fingers: Fingers
    let layout: PlayerLayout
    let showsControls: Bool
    /// Why the picture isn't as good as it was promised.
    @State private var excuse: String?

    var body: some View {
        ZStack { tag }
            // This comes with the first picture.
            .task {
                guard excuse == nil, let words = companion.showing?.takeExcuse() else { return }
                withAnimation(.easeOut(duration: 0.2)) { excuse = words }
                try? await Task.sleep(for: .seconds(4))
                withAnimation(.easeOut(duration: 0.2)) { excuse = nil }
            }
    }

    @ViewBuilder private var tag: some View {
        // A finger or a key says something at the same place. A skip doesn't.
        if fingers.shown != nil, fingers.skipped(1) == nil, fingers.skipped(-1) == nil { EmptyView() } else if companion.sleep.isFading {
            FilmTag(text: Device.isClicked ? tr("Good night. Click for 10 more minutes.") : tr("Good night. Tap for 10 more minutes."), layout: layout, showsControls: showsControls).transition(.opacity)
        } else if companion.help.isShort {
            FilmTag(text: tr("Subtitles for \(count: companion.help.seconds) seconds"), layout: layout, showsControls: showsControls).transition(.opacity)
        } else if let excuse, !fingers.isLocked {
            FilmTag(text: excuse, layout: layout, showsControls: showsControls).transition(.opacity)
        }
    }
}

/// The film has stopped for someone who sleeps. A bright page would wake them.
private struct SleepScreen: View {
    let isDark: Bool
    let onTouch: () -> Void

    var body: some View {
        ZStack {
            if isDark {
                Button(action: onTouch) { Color.black.contentShape(Rectangle()) }
                    .buttonStyle(.plain)
                    .ignoresSafeArea()
                    .accessibilityLabel(Device.isClicked ? tr("Good night. Click to go on.") : tr("Good night. Tap to go on."))
                    .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: isDark ? 1.5 : 0.3), value: isDark)
    }
}

/// Every other source of the film, over the player.
private struct OtherSources: ViewModifier {
    let showing: Showing?
    @Binding var isPresented: Bool
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures
    @Environment(\.theme) private var theme

    func body(content: Content) -> some View {
        content.sheet(isPresented: $isPresented) {
            if let showing, let title = showing.title {
                SourceSheet(title: title, video: title.video, about: showing.about, playing: showing.current, givenUp: showing.givenUp)
                    .environment(core).environment(stage).environment(look).environment(\.measures, measures)
                    .preferredColorScheme(theme.isLight ? .light : .dark)
            }
        }
    }
}

extension PlayerModel {
    /// As the viewer has set it up.
    @MainActor static func usual(_ item: PlayerItem, wishes: TrackWishes) -> PlayerModel {
        let model = PlayerModel(item: item, pick: .saved, reader: { AppleFilmReader() }, wishes: wishes)
        #if os(macOS)
        model.setVolume(Volume.saved)
        #endif
        return model
    }
}
