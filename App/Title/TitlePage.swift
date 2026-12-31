import SwiftUI

/// A film with its sources, or a series with its episodes.
struct TitlePage: View {
    let title: TitleRef
    /// This page is the one that can be seen, and not one below it or in another tab.
    let isOnScreen: Bool
    let openAddons: () -> Void

    /// What the page grew out of.
    @State private var origin: PageOrigin?
    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    /// Stays when the core opens another title.
    @State private var kept: Title.Details?
    @State private var fetchedTint: Tone?
    /// Its colour is known now, or that it has none.
    @State private var hasTint = false

    init(title: TitleRef, isOnScreen: Bool, origin: PageOrigin? = nil, openAddons: @escaping () -> Void) {
        (self.title, self.isOnScreen, self.openAddons) = (title, isOnScreen, openAddons)
        // Only the first one counts.
        _origin = State(initialValue: origin)
    }

    private struct Shown: Equatable {
        var isOnScreen: Bool
        var tint: Tone?
    }

    var body: some View {
        let open = core.isAt(title) ? core.title : nil, details = open?.details ?? kept
        let poster = title.poster ?? details?.poster, known = fetchedTint ?? Pictures.shared.knownTint(of: poster)
        // It goes over from the colour it opened in, and not by way of black.
        let tint = known ?? (hasTint || Pictures.shared.isTinted(poster) ? nil : origin?.tint)
        TitleBody(title: title, details: details, state: open?.state, isOnScreen: isOnScreen, origin: origin, openAddons: openAddons)
            .themed(tint: tint)
            .onChange(of: open?.details, initial: true) { _, details in if let details { kept = details } }
            .onChange(of: Shown(isOnScreen: isOnScreen, tint: tint), initial: true) { _, shown in if shown.isOnScreen { look.tint = shown.tint } }
            .task(id: poster) {
                guard let poster, known == nil else { return }
                let found = await Pictures.shared.tint(of: poster)
                guard !Task.isCancelled else { return }
                withAnimation(Motion.page(reduced: reducesMotion)) { (fetchedTint, hasTint) = (found, true) }
            }
            #if os(iOS)
            .toolbar(.hidden, for: .navigationBar)
            #endif
            .navigationBarBackButtonHidden()
    }
}

private struct TitleBody: View {
    let title: TitleRef
    let details: Title.Details?
    /// `nil` while the core has another title open.
    let state: LoadState?
    let isOnScreen: Bool
    let origin: PageOrigin?
    let openAddons: () -> Void

    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(Look.self) private var look
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize
    @Environment(Places.self) private var places
    @Environment(\.openURL) private var openURL

    /// How high the words in the artwork are.
    @State private var words = 0.0
    /// The page opened before its details were here, so they come in softly.
    @State private var wasBlank = false
    @State private var sources = TitleSources()
    /// All but IMDb's. Metacritic's stands beside that, after the year, and the others below.
    @State private var ratings: [Rating] = []
    @State private var choosing: Choosing?
    @State private var trailer: Trailer?
    /// All of the artwork lies over the page.
    @State private var showsArtwork = false
    @State private var artwork = CardPlace()
    /// From the tap until the sheet has gone all the way down.
    @State private var isChoosing = false
    @State private var asksAboutAll = false
    private let getter = DownloadGetter.shared
    /// Play has gone under the strip at the top.
    @State private var isPlayGone = false
    /// The download that the viewer is asked about.
    @State private var askedDownload: Download?
    /// Confirms stopping an active HDR frame collection for this movie.
    @State private var asksStopHDRFrames = false
    /// Asks what to do when tapping HDR frames on an already-collected movie.
    @State private var askedSavedHDRFrames: HDRFrameCollector.Saved?

    private struct Choosing: Identifiable {
        var video: String?
        var about: FilmAbout

        var id: String { video ?? "" }
    }

    // MARK: What is known

    private var next: NextUp? { details.flatMap(NextUp.of) }
    private var video: String? { next?.id ?? title.video ?? details?.defaultVideo }
    private var name: String { details?.name ?? title.name }

    /// A film can list itself as its only video.
    private var hasEpisodes: Bool {
        guard let details else { return title.isSeries }
        return details.videos.count > 1 || details.videos.first?.number != nil || title.isSeries
    }

    private var isWatched: Bool {
        guard let details else { return false }
        guard hasEpisodes, !details.videos.isEmpty else { return details.watched }
        let usual = details.videos.filter { $0.season != 0 }
        return Season.isWatched(usual.isEmpty ? details.videos : usual)
    }

    private var isLost: Bool { details == nil && (state == .empty || state == .failed) }

    /// The buttons lie in the artwork when there is room beside its subject, and otherwise below it.
    private var isWide: Bool { measures.hasWideHero && measures.titleHero >= 440 && textSize <= .xxLarge }

    /// A phone on its side: the artwork fills the screen, so Play lies in it instead of below everything that can be seen.
    private var isLow: Bool { measures.hasWideHero && !measures.hasTopBar && !isWide && textSize <= .xxLarge }

    // MARK: The page

    var body: some View {
        HeroPage(hero: measures.titleHero, words: words, name: name, isOnScreen: isOnScreen, goBack: { places.goBack() }, aside: isPlayGone ? AnyView(smallPlay) : nil) {
            hero.pullsToClose(isOnScreen && !showsArtwork, in: places)
            if isLost {
                lost
            } else {
                if !isWide { column }
                else if !ratings.below.isEmpty || details != nil {
                    VStack(alignment: .leading, spacing: 14) { ratingsBelow }.padding(.horizontal, measures.margin).padding(.top, 20)
                }
                rest
            }
        }
        .scrollDisabled(showsArtwork)
        .accessibilityHidden(showsArtwork)
        .overlay {
            if showsArtwork {
                WholeArtwork(title: details?.pictured(title) ?? title, name: name, isDecided: details != nil || isLost, place: artwork, anchor: measures.titleAnchor) { showsArtwork = false }
            }
        }
        .onChange(of: isOnScreen) { if !isOnScreen { showsArtwork = false } }
        #if DEBUG
        .onAppear { Showcase.artwork = { showsArtwork = true } }
        #endif
        .background { SourcesReader(title: title, video: video, waits: details == nil && hasEpisodes && video == nil, found: sources) }
        .background { AheadOfPlay(title: ref(video), sources: sources, isOnScreen: isOnScreen) }
        .modifier(Asking(title: title, video: video, isOnScreen: isOnScreen,
                         isBusy: isChoosing || getter.current?.title.id == title.id || HDRFrameCollector.shared.isResolvingTitle))
        .task(id: isOnScreen) { if isOnScreen { ratings = await RatingsLibrary.shared.ratings(for: title) } }
        .task(id: isOnScreen) { if isOnScreen { await CalloutFacts.shared.ask(about: title, isEarly: { details == nil && !(core.isAt(title) && core.title?.details != nil) }) } }
        .sheet(item: $choosing, onDismiss: letGo) { choosing in
            SourceSheet(title: title, video: choosing.video, about: choosing.about, openAddons: openAddons,
                        isDrawn: AnimeIndex.isDrawn(details?.genres ?? [])) { choice in
                let video = choosing.video ?? title.id
                getter.get(ref(video), about: aboutDownload(of: video, choosing.about), choice: choice, with: core)
            }
                .environment(core).environment(stage).environment(look).environment(\.measures, measures)
        }
        .confirmationDialog(isWatched ? tr("Mark every episode as not watched?") : tr("Mark every episode as watched?"),
                            isPresented: $asksAboutAll, titleVisibility: .visible) {
            Button(isWatched ? tr("Mark all not watched") : tr("Mark all watched")) { tell(.setWatched(watched: !isWatched, video: nil, season: nil)) }
            Button("Cancel", role: .cancel) {}
        } message: { Text(tr("This goes for all seasons of \(name).")) }
        .shows($trailer)
        .asksAbout($askedDownload)
        .onDisappear(perform: letGo)
        .confirmationDialog("Stop collecting HDR frames?", isPresented: $asksStopHDRFrames, titleVisibility: .visible) {
            Button(HDRFrameCollector.shared.queue.isEmpty ? "Stop" : "Skip this movie", role: .destructive) {
                if HDRFrameCollector.shared.queue.isEmpty { HDRFrameCollector.shared.cancel() }
                else { HDRFrameCollector.shared.skipCurrent() }
            }
            if !HDRFrameCollector.shared.queue.isEmpty {
                Button("Stop all queued movies", role: .destructive) { HDRFrameCollector.shared.cancel() }
            }
            Button("View progress") { places.open(.hdrFrames) }
            Button("Cancel", role: .cancel) {}
        } message: { Text("PPlay is collecting matched SDR and HDR10 frames for \(name).") }
        .confirmationDialog("HDR frames already saved",
                            isPresented: Binding { askedSavedHDRFrames != nil } set: { if !$0 { askedSavedHDRFrames = nil } },
                            titleVisibility: .visible, presenting: askedSavedHDRFrames) { saved in
            Button("Collect again") {
                let year = details?.release.flatMap(HomeWords.year)
                HDRFrameCollector.shared.collect(title: ref(video), video: video, name: name, year: year,
                                                 drawn: AnimeIndex.isDrawn(details?.genres ?? []), with: core)
            }
            Button("View collected frames") { places.open(.hdrFrames) }
            Button("Cancel", role: .cancel) {}
        } message: { saved in
            Text("\(saved.film).npz has \(saved.pairs) matched pairs (\(Int((saved.meanLike * 100).rounded()))% match).")
        }
    }

    private var hero: some View {
        // Until the details are here nobody knows whether there is better artwork than the poster.
        let shown = details?.pictured(title) ?? title
        let width = measures.hasWideHero ? min(460, measures.heroColumn) : measures.heroColumn
        return Hero(title: shown, isDecided: details != nil || isLost, height: measures.titleHero, anchor: measures.titleAnchor, before: origin.flatMap { $0.standsIn(measures) ? $0 : nil },
                    onTap: { showsArtwork = true }, spread: measures.titleSpread) {
            VStack(alignment: .leading, spacing: isWide ? 15 : 12) {
                TitleName(name: name, logo: details?.logo, size: measures.kind == .phone ? 48 : 64, width: width)
                    .accessibilityAction(named: tr("Show the whole artwork")) { showsArtwork = true }
                if let details { Facts(facts: TitleWords.facts(details, hasEpisodes: hasEpisodes), imdb: Rating.imdb(details.rating)?.value,
                                               metacritic: ratings.metacritic).fadesIn(after: wasBlank) }
                else if !isLost { TitleBlank(width: 190, height: 18).onAppear { wasBlank = true } }
                if details != nil, !isLow { CalloutLine(title: title, rating: details?.rating.flatMap(Double.init), episodes: hasEpisodes ? details?.videos ?? [] : []) }
                if isWide, !isLost { besideArtwork }
                if isLow, !isLost {
                    HStack(spacing: 10) { button(isOverHero: true); TitleActionButtons(actions: actions, download: filmDownload, hdrFrames: filmHDRFrames, share: shared, hasNames: false) }
                }
            }
            .padding(.horizontal, measures.margin)
            .padding(.bottom, isWide ? 26 : 24)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { words = $0 }
        }
        .environment(\.cardPlace, artwork)
    }

    @ViewBuilder private var besideArtwork: some View {
        if let about = details?.description, !about.isEmpty {
            let lines = measures.titleHero < 480 || textSize > .large ? 2 : 3
            Synopsis(text: about, size: 17, lines: lines, opensAside: true).frame(maxWidth: 420, alignment: .leading).fadesIn(after: wasBlank)
        } else if details == nil {
            TitleBlankText().frame(maxWidth: 420)
        }
        // On one line, as the artwork has no room for two.
        HStack(spacing: 14) {
            placeLine(isOverHero: true).fixedSize(horizontal: endsIn != nil, vertical: false)
            if let endsIn { EndsLine(seconds: endsIn).foregroundStyle(theme.heroMuted) }
        }
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) { playButton; TitleActionButtons(actions: actions, download: filmDownload, hdrFrames: filmHDRFrames, share: shared, hasNames: true).fadesIn(after: wasBlank) }
            HStack(spacing: 10) { playButton; TitleActionButtons(actions: actions, download: filmDownload, hdrFrames: filmHDRFrames, share: shared, hasNames: false).fadesIn(after: wasBlank) }
        }
        .padding(.top, 4)
        sourceLine
    }

    @ViewBuilder private func placeLine(isOverHero: Bool) -> some View {
        if let place = TitleWords.place(next, details) {
            TitlePlaceLine(id: "page/\(title.id)/\(video ?? "")", part: place.part, words: place.words,
                           spoken: TitleWords.place(next, details, isSpoken: true)?.words ?? place.words, isOverHero: isOverHero)
        }
    }

    /// How long the film still takes, in seconds. Of a series only an episode's length would help, which nobody says.
    private var endsIn: Double? { hasEpisodes ? nil : details.flatMap { TitleWords.rest(of: $0) } }

    /// In the strip at the top, so that the film can be started from anywhere on the page.
    private var smallPlay: some View {
        Button { play() } label: {
            IconView(.play, size: 18).foregroundStyle(theme.onHeroMain)
                .frame(width: 36, height: 36)
                .background(theme.heroMain, in: .circle)
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .disabled(sources.isHopeless && Downloads.shared.items.finished(ref(video)) == nil)
        .accessibilityLabel(TitleWords.play(next, details, isSpoken: true))
        .accessibilityShowsLargeContentViewer { Label { Text(playLabel) } icon: { Image("icon-play") } }
    }

    /// Under the artwork, where the page is narrow or the text is large.
    private var column: some View {
        VStack(alignment: .leading, spacing: 14) {
            placeLine(isOverHero: false)
            if !isLow {
                playButton.onGeometryChange(for: Bool.self) { [strip = measures.top + 52] in $0.frame(in: .scrollView).maxY < strip } action: { isPlayGone = $0 }
            }
            sourceLine
            if let endsIn { EndsLine(seconds: endsIn).foregroundStyle(theme.muted) }
            if let details {
                Group {
                    if let about = details.description, !about.isEmpty { Synopsis(text: about, size: 16, lines: 4, opensAside: false).padding(.top, 4) }
                    if !isLow { TitleActionRow(actions: actions, download: filmDownload, hdrFrames: filmHDRFrames, share: shared).padding(.horizontal, -8) }
                }
                .fadesIn(after: wasBlank)
            } else {
                // Most stories are longer, and then have a line of their own for "More".
                TitleBlankText().padding(.top, 4).padding(.bottom, 36)
                TitleBlank(height: 58)
            }
            ratingsBelow
        }
        // Below wide artwork it goes on to the artwork's edge, as long as that isn't far.
        .frame(maxWidth: measures.kind == .phone ? .infinity : measures.hasWideHero ? 760 : 560, alignment: .leading)
        .padding(.horizontal, measures.margin)
        .padding(.top, 18)
    }

    /// Films only: Letterboxd has few series.
    private var canRate: Bool {
        details != nil && title.type == "movie" && !hasEpisodes && LetterboxdVisit.Film.isKnown(title.id) && Letterboxd.shared.profile != nil
    }

    @ViewBuilder private var ratingsBelow: some View {
        if !ratings.below.isEmpty { TitleRatings(ratings: ratings.below) }
        if let details {
            OpinionLine(title: Poster(id: title.id, type: title.type, name: name, poster: title.poster ?? details.poster, shape: details.shape,
                                      release: details.release, genres: details.genres), isFilm: !hasEpisodes)
        }
        if canRate { LetterboxdLine(id: title.id, name: name, release: details?.release) }
    }

    @ViewBuilder private var rest: some View {
        if let details { known(details).fadesIn(after: wasBlank) }
        else if hasEpisodes { EpisodeBlanks(isWide: isWide).padding(.top, isWide ? 24 : 28) }
    }

    @ViewBuilder private func known(_ details: Title.Details) -> some View {
        if hasEpisodes {
            if let coming = TitleWords.coming(details.videos) { ComingLine(text: coming).padding(.top, isWide ? 24 : 26) }
            EpisodeList(title: title, details: details, next: next?.id, isWide: isWide, play: { play($0) }, choose: { choose($0) }, tell: { tell($0) },
                        download: { download($0) },
                        seasonDownload: { SeasonDownloadButton(season: $0, next: next?.id, title: title.id, getter: getter, download: download) })
                .padding(.top, isWide ? 24 : 28)
        } else if let coming = TitleWords.coming(details.released) {
            ComingLine(text: coming).padding(.top, isWide ? 24 : 26)
        }
        FilmOrderRow(title: title)
        MoreLikeThis(title: title, details: details)
        TitleAbout(title: title, details: details).padding(.top, 30)
    }

    private var lost: some View {
        VStack(spacing: 28) {
            // An add-on can have sources for a title that none can describe, and it can be on the device.
            if !hasEpisodes && sources.best != nil || Downloads.shared.items.finished(ref(video)) != nil { VStack(spacing: 14) { columnPlayButton; columnSourceLine } }
            if state == .empty {
                Notice(icon: .search, title: tr("No add-on knows this title"), text: tr("An add-on that covers more may have its details.")) {
                    Button("Add an add-on", action: openAddons).buttonStyle(.theme(.main, height: 50, fills: true))
                    Button("Try again", action: askAgain).buttonStyle(.theme(.quiet, height: 50, fills: true))
                }
            } else {
                Notice(icon: .cloud, title: core.isOffline ? tr("You’re offline") : tr("This page didn’t load"),
                       text: core.isOffline ? tr("Connect to the internet, then try again.") : tr("The add-on with its details didn’t answer.")) {
                    Button("Try again", action: askAgain).buttonStyle(.theme(.main, height: 50, fills: true))
                }
            }
        }
        .padding(.horizontal, measures.margin)
        .padding(.top, 28)
    }

    // MARK: The parts that are in two places

    private var playLabel: String { TitleWords.play(next, details) }
    private var playButton: some View { button(isOverHero: isWide) }
    private var sourceLine: some View { line(isOverHero: isWide) }
    private var columnPlayButton: some View { button(isOverHero: false) }
    private var columnSourceLine: some View { line(isOverHero: false) }

    private func button(isOverHero: Bool) -> some View {
        TitlePlayButton(title: ref(video), sources: sources, label: playLabel, spoken: TitleWords.play(next, details, isSpoken: true), isOverHero: isOverHero) { play() }
    }

    private func line(isOverHero: Bool) -> some View {
        TitleSourceLine(title: ref(video), sources: sources, episode: next?.short, spoken: next?.spoken, isOverHero: isOverHero, choose: { choose() },
                        askAgain: askAgain, openAddons: openAddons)
    }

    private var actions: [TitleAction] {
        guard let details else { return [] }
        var actions = [details.inLibrary
            ? TitleAction(name: tr("In library"), icon: .saved, isOn: true, hint: tr("Removes it from your library")) { keep(false) }
            : TitleAction(name: tr("Add to library"), icon: .library) { keep(true) }]
        if let trailer = details.trailer { actions.append(TitleAction(name: tr("Trailer"), icon: .film, slot: 1) { watch(trailer) }) }
        actions.append(TitleAction(name: isWatched ? tr("Watched", "single") : tr("Mark watched", "button"), icon: isWatched ? .check : .eye, isOn: isWatched,
                                   hint: isWatched ? tr("Marks it as not watched") : "", slot: 2) {
            if hasEpisodes { asksAboutAll = true } else { tell(.setWatched(watched: !isWatched, video: nil, season: nil)) }
        })
        if core.givesSources, !hasEpisodes, FilmQueue.takes(type: title.type) {
            let isIn = FilmQueue.shared.holds(title.id)
            actions.append(TitleAction(name: isIn ? tr("In queue") : tr("Add to queue"), icon: isIn ? .check : .rows, isOn: isIn,
                                       hint: isIn ? tr("Removes it from your queue") : tr("It plays after what you are watching"), slot: 3) {
                FilmQueue.shared.toggle(ref(video))
            })
        }
        return actions
    }

    /// With the name that its page has.
    private var shared: TitleRef {
        var shared = title
        shared.name = name
        return shared
    }

    // MARK: Downloads

    /// A series has one for each of its episodes instead.
    private var filmDownload: TitleDownload? {
        guard details != nil, !hasEpisodes else { return nil }
        return download(video ?? title.id, about(nil))
    }

    /// One-click HDR frame collection directly from a movie's page without opening Sources.
    private var filmHDRFrames: TitleHDRFrames? {
        guard HDRFrameCollector.shared.isWanted, let details, !hasEpisodes, core.givesSources else { return nil }
        return TitleHDRFrames(
            title: ref(video),
            video: video,
            name: name,
            year: details.release.flatMap(HomeWords.year),
            drawn: AnimeIndex.isDrawn(details.genres),
            core: core,
            onActiveTap: { asksStopHDRFrames = true },
            onSavedTap: { askedSavedHDRFrames = $0 }
        )
    }

    private func download(_ episode: Episode) -> TitleDownload? {
        guard !episode.upcoming else { return nil }
        return download(episode.id, aboutDownload(of: episode.id, about(episode)))
    }

    private func download(_ episodes: [Episode]) {
        getter.get(episodes.map { (ref($0.id), aboutDownload(of: $0.id, about($0))) }, with: core)
    }

    /// What is on the way and what is here are told apart by their pictures.
    private func aboutDownload(of video: String, _ about: FilmAbout) -> FilmAbout {
        var about = about
        if hasEpisodes, let details, let episode = details.videos.first(where: { $0.id == video }),
           let still = EpisodeStills.shared.search(for: WantedStill(episode, genres: details.genres)).address { about.art = still }
        return about
    }

    private func download(_ video: String, _ about: FilmAbout) -> TitleDownload {
        TitleDownload(title: ref(video), about: about, getter: getter, core: core) { askedDownload = $0 }
    }

    // MARK: What the buttons do

    private func about(_ episode: Episode?) -> FilmAbout {
        let detail = episode.map { NextUp(id: $0.id, episode: $0, isContinued: false).label } ?? details?.release.flatMap(HomeWords.year)
        return FilmAbout(title: name, detail: detail, art: details?.background ?? title.background, poster: title.poster ?? details?.poster,
                         logo: details?.logo)
    }

    private func ref(_ video: String?) -> TitleRef {
        TitleRef(type: title.type, id: title.id, name: name, poster: title.poster ?? details?.poster,
                 background: details?.background ?? title.background, video: video)
    }

    private func watch(_ page: URL) {
        if let inside = Trailer(page: page, name: name) { trailer = inside } else { openURL(page) }
    }

    private func play() {
        if let best = sources.ready, Downloads.shared.items.finished(ref(video)) == nil { stage.play(best, of: ref(video), about: about(next?.episode), with: core) }
        else { stage.play(ref(video), about: about(next?.episode), with: core) }
    }

    private func play(_ episode: Episode) {
        guard episode.id != video else { return play() }
        stage.play(ref(episode.id), about: about(episode), with: core)
    }

    private func choose() { choose(video, about(next?.episode)) }
    private func choose(_ episode: Episode) { choose(episode.id, about(episode)) }

    private func choose(_ video: String?, _ about: FilmAbout) {
        // Downloads that still need a source wait until the list is gone.
        getter.holder = title.id
        isChoosing = true
        choosing = Choosing(video: video, about: about)
    }

    private func letGo() {
        isChoosing = false
        if getter.holder == title.id { getter.holder = nil }
    }

    private func keep(_ isKept: Bool) {
        let command = isKept ? CoreCommand.addToLibrary(id: nil) : .removeFromLibrary(id: nil)
        guard core.isAt(title) else { return tell(command) }
        let listed = Listed(ref(nil), shape: details?.shape ?? .poster)
        if isKept { Keeping.shared.keep(listed, from: measures.titleArt, by: command, with: core) } else { Keeping.shared.remove(listed, by: command, with: core) }
    }

    /// These commands are about the title that is open, so they wait until that is this one.
    private func tell(_ command: CoreCommand) {
        guard core.isAt(title) else { return core.send(.openTitle(type: title.type, id: title.id, video: video)) }
        core.send(command)
    }

    private func askAgain() {
        // The core keeps the answers it has for as long as the title is open.
        core.send(.closeTitle)
        core.send(.openTitle(type: title.type, id: title.id, video: video))
    }
}

/// Sees to it that the core has this page's title open, with the sources of what plays next.
private struct Asking: ViewModifier {
    let title: TitleRef
    let video: String?
    let isOnScreen: Bool
    /// The core is needed for another episode: the list of its sources is over the page, or it is about to download.
    let isBusy: Bool
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage

    private struct Now: Equatable {
        var isFree: Bool
        var id: String?
        var type: String?
    }

    func body(content: Content) -> some View {
        // A film that is showing needs the title it belongs to.
        let isFree = isOnScreen && !isBusy && !stage.covers
        content
            // The core answers at once for what it has, and tries again what failed.
            .onChange(of: isOnScreen, initial: true) { if isFree { ask() } }
            .onChange(of: video) { if isFree, !isRight { ask() } }
            // Not at once: another page can still be on its way out and ask for its own, and a source that was picked is about
            // to play when its list has gone.
            .task(id: Now(isFree: isFree, id: core.title?.id, type: core.title?.type)) {
                try? await Task.sleep(for: .milliseconds(400))
                if !Task.isCancelled, isFree, !isRight { ask() }
            }
    }

    private var isRight: Bool { core.isAt(title) && (video == nil || core.sources?.video == video) }

    private func ask() { core.send(.openTitle(type: title.type, id: title.id, video: video)) }
}
