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
    /// An add-on that comes first in the viewer's order had its time to answer.
    @State private var hasWaited = false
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
        let open = core.isAt(title) ? core.title : nil
        // Or the page would fill with one add-on's words and pictures, and change to another's a moment later.
        let news = open.flatMap { $0.settled || hasWaited || kept != nil ? $0.details : nil }, details = news ?? kept
        // Worked out here, as putting a thousand episodes in order takes a moment and the page asks for it many times.
        let next = details.flatMap(NextUp.of), opensAt = details.flatMap { next?.opensAt(in: $0) }
        let poster = title.poster ?? details?.poster, known = fetchedTint ?? Pictures.shared.knownTint(of: poster)
        // It goes over from the colour it opened in, and not by way of black.
        let tint = known ?? (hasTint || Pictures.shared.isTinted(poster) ? nil : origin?.tint)
        TitleBody(title: title, details: details, next: next, opensAt: opensAt, state: open?.state, isOnScreen: isOnScreen, origin: origin, openAddons: openAddons)
            .themed(tint: tint)
            .onChange(of: news, initial: true) { _, details in if let details { kept = details } }
            .onChange(of: Shown(isOnScreen: isOnScreen, tint: tint), initial: true) { _, shown in if shown.isOnScreen { look.tint = shown.tint } }
            .task(id: poster) {
                guard let poster, known == nil else { return }
                let found = await Pictures.shared.tint(of: poster)
                guard !Task.isCancelled else { return }
                withAnimation(Motion.page(reduced: reducesMotion)) { (fetchedTint, hasTint) = (found, true) }
            }
            .task {
                try? await Task.sleep(for: .milliseconds(700))
                if !Task.isCancelled { hasWaited = true }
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
    /// What Play starts.
    let next: NextUp?
    /// The episode that the list opens at.
    let opensAt: String?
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
    @Environment(\.isUnderFilm) private var isUnderFilm

    /// How high the words in the artwork are.
    @State private var words = 0.0
    /// The page opened before its details were here, so they come in softly.
    @State private var wasBlank = false
    @State private var sources = TitleSources()
    /// All but IMDb's. Metacritic's stands beside that, after the year, and the others below.
    @State private var ratings: [Rating] = []
    /// There is a key for them, and no answer yet.
    @State private var waitsForRatings = false
    @State private var hasRated = false
    /// Whether to ask what the viewer thought. Only looked at anew after a film, so that nothing moves under a finger. `nil` without details.
    @State private var hasSeen: Bool?
    /// The words nearly fill the artwork.
    @State private var isCrowded = false
    /// The details take long, and a word about it stands where a placeholder was.
    @State private var isSlow = false
    /// How often the viewer asked for them again.
    @State private var round = 0
    @State private var choosing: Choosing?
    @State private var trailer: Trailer?
    /// All of the artwork lies over the page.
    @State private var showsArtwork = false
    /// Someone looks for an episode, and types.
    @State private var hasField = false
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
        /// "Comes out on March 14", for what nobody can have yet.
        var coming: String?

        var id: String { video ?? "" }
    }

    private struct Waits: Equatable {
        var isBlank: Bool
        var round: Int
    }

    // MARK: What is known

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

    /// "Comes out on March 14", for a film that nobody can have yet.
    private var coming: String? { hasEpisodes ? nil : details.flatMap { TitleWords.coming($0.released) } }

    /// The same below the artwork: when a series goes on, and for a film where the artwork doesn't say it.
    private var comingBelow: String? {
        if hasEpisodes { return details.flatMap { TitleWords.coming($0.videos, isUpToDate: opensAt != next?.id) } }
        return hasCallout ? nil : coming
    }

    /// New episodes are told of what is in the library. A film has none.
    private var keepsForNotices: (() -> Void)? { hasEpisodes ? { if details?.inLibrary != true { keep(true) } } : nil }

    /// Something of it can be watched.
    private var isOut: Bool { hasEpisodes ? details?.videos.contains { !$0.upcoming } == true : coming == nil }

    private var isBlank: Bool { details == nil && !isLost }

    private var isLost: Bool { details == nil && (state == .empty || state == .failed) }

    /// The buttons lie in the artwork when there is room beside its subject, and otherwise below it.
    private var isWide: Bool { measures.hasWideHero && measures.hasTopBar && textSize <= .xxLarge }

    /// Low artwork has room for the name and what one does with it. The story is the first thing below, and the ratings stand beside it.
    private var hasStoryBelow: Bool { isWide && measures.titleHero < 440 }

    /// Below upright artwork Play and its source stand on one side, and the story on the other, so that the episodes come sooner.
    private var isInTwo: Bool { !isWide && measures.hasTopBar && textSize <= .xxLarge }

    /// A phone on its side: the artwork fills the screen, so Play lies in it instead of below everything that can be seen.
    private var isLow: Bool { measures.hasWideHero && !measures.hasTopBar && !isWide && textSize <= .xxLarge }

    private var hasCallout: Bool { details != nil && !isLow && !isCrowded }

    // MARK: The page

    private var page: some View {
        HeroPage(hero: measures.titleHero, words: words, name: name, isOnScreen: isOnScreen, goBack: { places.goBack() }, keepsKeys: showsArtwork || hasField, aside: isPlayGone && !measures.hasTopBar ? AnyView(smallPlay()) : nil) {
            hero.pullsToClose(isOnScreen && !showsArtwork, in: places)
            if isLost {
                lost
            } else {
                if !isWide { column } else if hasStoryBelow || hasRatingsBelow { row }
                rest
            }
        }
        .onPreferenceChange(TakesKeys.self) { hasField = $0 }
        .background { if hasKeys { smallPlay(isKey: true) } }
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
        .background { AheadOfPlay(title: ref(video), sources: sources, isOnScreen: isOnScreen && next?.isAgain != true) }
        .modifier(AsksForSources(title: title, video: video, isOnScreen: isOnScreen, isChoosing: isChoosing))
        .task(id: isOnScreen) { if isOnScreen { await rate() } }
        .task(id: isOnScreen) { if isOnScreen { await CalloutFacts.shared.ask(about: title, isEarly: { details == nil && !(core.isAt(title) && core.title?.details != nil) }) } }
        .task(id: Waits(isBlank: isBlank && isOnScreen, round: round)) { await waitLong() }
        .onChange(of: details == nil || isUnderFilm, initial: true) { _, isUnseen in if !isUnseen { hasSeen = seesItSeen } }
        .onChange(of: [words, measures.titleHero]) { measureWords() }
    }

    var body: some View {
        page
        .sheet(item: $choosing, onDismiss: letGo) { choosing in
            SourceSheet(title: title, video: choosing.video, about: choosing.about, openAddons: core.givesSources ? openAddons : { places.findAddons() },
                        isDrawn: AnimeIndex.isDrawn(details?.genres ?? []), coming: choosing.coming) { choice in
                let video = choosing.video ?? title.id
                getter.get(ref(video), about: aboutDownload(of: video, choosing.about), choice: choice, with: core)
            }
                .environment(core).environment(stage).environment(look).environment(\.measures, measures)
        }
        .confirmationDialog(isWatched ? tr("Mark every episode as not watched?") : tr("Mark every episode as watched?"),
                            isPresented: $asksAboutAll, titleVisibility: .visible) {
            Button(isWatched ? tr("Mark all as not watched") : tr("Mark all as watched")) { tell(.setWatched(watched: !isWatched, video: nil, season: nil)) }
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
        let width = measures.heroWords
        return Hero(title: shown, isDecided: details != nil || isLost, height: measures.titleHero, anchor: measures.titleAnchor, before: origin.flatMap { $0.standsIn(measures) ? $0 : nil },
                    onTap: { showsArtwork = true }, spread: measures.titleSpread) {
            VStack(alignment: .leading, spacing: isWide ? 15 : 12) {
                TitleName(name: name, logo: details?.logo, size: isWide && measures.titleHero < 480 ? measures.titleHero < 400 ? 44 : 54 : measures.kind == .phone ? 48 : 64, width: width)
                    .accessibilityAction(named: tr("Show the whole artwork")) { showsArtwork = true }
                if let details { Facts(facts: TitleWords.facts(details, hasEpisodes: hasEpisodes), imdb: Rating.imdb(details.rating)?.value,
                                               metacritic: ratings.metacritic).fadesIn(after: wasBlank) }
                else if !isLost { TitleBlank(width: 190, height: 18).onAppear { wasBlank = true } }
                if hasCallout { CalloutLine(title: title, rating: details?.rating.flatMap(Double.init), episodes: hasEpisodes ? details?.videos ?? [] : [], coming: coming) }
                if isWide, !isLost { besideArtwork }
                if isLow, !isLost {
                    HStack(spacing: 10) { button(isOverHero: true); TitleActionButtons(actions: actions, download: filmDownload, hdrFrames: filmHDRFrames, share: shared, hasNames: false) }
                }
            }
            .padding(.horizontal, measures.margin)
            .padding(.bottom, below)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { words = $0 }
        }
        .environment(\.cardPlace, artwork)
    }

    /// Between the words and the artwork's end. Where the artwork goes over into the page, the column goes on with only its own room.
    private var below: Double {
        if isWide { return 26 }
        return !isLow && !measures.hasTopBar && theme.heroCorner == 0 && !theme.heroIsTorn ? 8 : 24
    }

    @ViewBuilder private var besideArtwork: some View {
        if hasStoryBelow {
        } else if let about = details?.description, !about.isEmpty {
            let lines = measures.titleHero < 480 || textSize > .large ? 2 : 3
            Synopsis(text: about, size: 17, lines: lines, opensAside: true).frame(maxWidth: 420 * measures.letters, alignment: .leading).fadesIn(after: wasBlank)
        } else if details == nil {
            TitleBlankText().frame(maxWidth: 420 * measures.letters)
        }
        // On one line, as the artwork has no room for two.
        HStack(spacing: 14) {
            placeLine(isOverHero: true).fixedSize(horizontal: endsIn != nil, vertical: false)
            if let endsIn { EndsLine(seconds: endsIn).foregroundStyle(theme.heroMuted) }
        }
        Group {
            if details == nil {
                // Without the ⋯, which would be pushed aside by what comes.
                HStack(spacing: 10) {
                    playButton
                    HStack(spacing: 10) { TitleBlank(height: 54).frame(width: 150); TitleBlank(height: 54).frame(width: 118) }.breathes()
                }
            } else { buttonsBeside }
        }
        .padding(.top, 4)
        sourceLine
    }

    private var buttonsBeside: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) { playButton; TitleActionButtons(actions: actions, download: filmDownload, hdrFrames: filmHDRFrames, share: shared, hasNames: true).fadesIn(after: wasBlank) }
            HStack(spacing: 10) { playButton; TitleActionButtons(actions: actions, download: filmDownload, hdrFrames: filmHDRFrames, share: shared, hasNames: false).fadesIn(after: wasBlank) }
        }
    }

    @ViewBuilder private func placeLine(isOverHero: Bool) -> some View {
        if let place = TitleWords.place(next, details) {
            TitlePlaceLine(id: "page/\(title.id)/\(video ?? "")", part: place.part, words: place.words,
                           spoken: TitleWords.place(next, details, isSpoken: true)?.words ?? place.words, isOverHero: isOverHero)
        }
    }

    /// How long the film still takes, in seconds. Of a series only an episode's length would help, which nobody says.
    private var endsIn: Double? { hasEpisodes ? nil : details.flatMap { TitleWords.rest(of: $0) } }

    /// Return plays, as long as nothing else could be meant by it.
    private var hasKeys: Bool {
        isOnScreen && !showsArtwork && !hasField && choosing == nil && trailer == nil && !asksAboutAll && askedDownload == nil && Glances.shared.now == nil
    }

    /// In the strip at the top, so that the film can be started from anywhere on the page.
    private func smallPlay(isKey: Bool = false) -> some View {
        SmallPlay(isKey: isKey, title: ref(video), sources: sources, label: playLabel, spoken: TitleWords.play(next, details, isSpoken: true), play: { play() }, findAddon: { places.findAddons() })
    }

    /// How far one is, and when it ends if it goes on now.
    @ViewBuilder private var timeLine: some View {
        if TitleWords.place(next, details) == nil {
            if let endsIn { EndsLine(seconds: endsIn).foregroundStyle(theme.muted) }
        } else if let endsIn {
            let ends = EndsLine(seconds: endsIn).foregroundStyle(theme.muted)
            ViewThatFits(in: .horizontal) {
                if !textSize.isAccessibilitySize { HStack(spacing: 14) { placeLine(isOverHero: false); ends.fixedSize() } }
                VStack(alignment: .leading, spacing: 8) { placeLine(isOverHero: false); ends }
            }
        } else { placeLine(isOverHero: false) }
    }

    /// Under the artwork, where the page is narrow or the text is large.
    private var column: some View {
        VStack(alignment: .leading, spacing: 14) {
            if isInTwo {
                HStack(alignment: .top, spacing: 32) {
                    VStack(alignment: .leading, spacing: 14) { playing }.frame(maxWidth: .infinity, alignment: .leading)
                    VStack(alignment: .leading, spacing: 14) { telling }.frame(maxWidth: .infinity, alignment: .leading)
                }
                if hasRatingsBelow { Wrap(gap: 28, lineGap: 10) { ratingsBelow } }
            } else {
                playing
                telling
                ratingsBelow
            }
        }
        // Below wide artwork it goes on to the artwork's edge, as long as that isn't far.
        .frame(maxWidth: measures.kind == .phone ? .infinity : isInTwo ? 1100 : measures.hasWideHero ? 760 : 560, alignment: .leading)
        .padding(.horizontal, measures.margin)
        .padding(.top, 18)
    }

    @ViewBuilder private var playing: some View {
        timeLine
        if !isLow {
            // There is no strip below the bar at the top.
            playButton.onGeometryChange(for: Bool.self) { [strip = measures.top + 52, hasTopBar = measures.hasTopBar] in
                !hasTopBar && $0.frame(in: .scrollView).maxY < strip
            } action: { isPlayGone = $0 }
        }
        sourceLine
    }

    @ViewBuilder private var telling: some View {
        if let details {
            Group {
                if let about = details.description, !about.isEmpty { Synopsis(text: about, size: 16, lines: isInTwo ? 3 : 4, opensAside: isInTwo).padding(.top, isInTwo ? 0 : 4) }
                if !isLow { TitleActionRow(actions: actions, download: filmDownload, hdrFrames: filmHDRFrames, share: shared).padding(.horizontal, -8) }
            }
            .fadesIn(after: wasBlank)
        } else {
            // Most stories are longer, and then have a line of their own for "More".
            TitleBlankText().padding(.top, 4).padding(.bottom, isInTwo ? 0 : 36)
            if isSlow, !hasEpisodes { SlowLine(height: 58, askAgain: askOnceMore) } else { TitleBlank(height: 58) }
        }
    }

    /// Films only: Letterboxd has few series.
    private var canRate: Bool {
        details != nil && coming == nil && title.type == "movie" && !hasEpisodes && LetterboxdVisit.Film.isKnown(title.id) && Letterboxd.shared.profile != nil
    }

    /// The line that asks what they thought will be there, which is known before the details are.
    private var expectsThumbs: Bool { isBlank && (core.seen.contains(title.id) || Opinions.shared.of(title.id) != nil) }

    private var hasRatingsBelow: Bool {
        !ratings.below.isEmpty || waitsForRatings || expectsThumbs || details != nil && hasSeen == true || canRate || comingBelow != nil
    }

    /// Below wide artwork all of it stands beside each other, so that the episodes are in view.
    private var row: some View {
        HStack(alignment: .top, spacing: 36) {
            if hasStoryBelow {
                Group {
                    if let about = details?.description, !about.isEmpty { Synopsis(text: about, size: 16, lines: 2, opensAside: true).fadesIn(after: wasBlank) }
                    else if details == nil { TitleBlankText() }
                }
                .frame(maxWidth: hasRatingsBelow ? 560 : 760, alignment: .leading)
            }
            if hasRatingsBelow {
                Wrap(gap: 28, lineGap: 10) {
                    ratingsBelow
                    if let comingBelow { ComingLine(text: comingBelow, hasMargin: false, keep: keepsForNotices) }
                }
                .frame(maxWidth: hasStoryBelow ? .infinity : nil, alignment: .leading)
            }
        }
        .padding(.horizontal, measures.margin)
        .padding(.top, 16)
    }

    @ViewBuilder private var ratingsBelow: some View {
        if !ratings.below.isEmpty { TitleRatings(ratings: ratings.below).transition(.opacity) }
        else if waitsForRatings { TitleBlank(width: 200, height: 38).breathes().transition(.opacity) }
        if let details, hasSeen == true { opinion(details, tr("What did you think?")) }
        else if expectsThumbs { Color.clear.frame(width: 44, height: 44).accessibilityHidden(true) }
        if canRate { LetterboxdLine(id: title.id, name: name, release: details?.release) }
    }

    private func opinion(_ details: Title.Details, _ prompt: String) -> some View {
        OpinionLine(title: Poster(id: title.id, type: title.type, name: name, poster: title.poster ?? details.poster, shape: details.shape,
                                  release: details.release, genres: details.genres), isFilm: !hasEpisodes, prompt: prompt)
    }

    @ViewBuilder private var rest: some View {
        if let details { known(details).fadesIn(after: wasBlank) }
        else if hasEpisodes { EpisodeBlanks(isWide: isWide, askAgain: isSlow ? { askOnceMore() } : nil).padding(.top, isWide ? 18 : 28) }
        else if isWide, isSlow { SlowLine(askAgain: askOnceMore).padding(.horizontal, measures.margin).padding(.top, 20) }
    }

    @ViewBuilder private func known(_ details: Title.Details) -> some View {
        // "New episode tomorrow" is wrong once that day has come.
        let _ = Today.shared.start
        if !isWide, let comingBelow { ComingLine(text: comingBelow, keep: keepsForNotices).padding(.top, 26) }
        if hasEpisodes {
            EpisodeList(title: title, details: details, next: opensAt, isWide: isWide, play: { play($0) }, choose: { choose($0) }, tell: { tell($0) },
                        download: { download($0) },
                        seasonDownload: { SeasonDownloadButton(season: $0, next: opensAt, title: title.id, getter: getter, download: download) },
                        pictures: { pictures($0) })
                .padding(.top, isWide ? 18 : 28)
        }
        FilmOrderRow(title: title)
        MoreLikeThis(title: title, details: details)
        TitleAbout(title: title, details: details).padding(.top, 30)
        // Up there it would read as if they had.
        if hasSeen == false, isOut { opinion(details, tr("Seen it before?")).padding(.horizontal, measures.margin).padding(.top, 26) }
    }

    @ViewBuilder private var lost: some View {
        Group {
            if hasEpisodes {
                HereAnyway(title: title) { notice(hasOthers: $0) }
            } else {
                VStack(spacing: 28) {
                    LostPlay(title: ref(video), sources: sources) { VStack(spacing: 14) { columnPlayButton; columnSourceLine } }
                    notice(hasOthers: false)
                }
            }
        }
        .padding(.top, 28)
    }

    /// - Parameter hasOthers: some episodes are on the device.
    @ViewBuilder private func notice(hasOthers: Bool) -> some View {
        Group {
            if state == .empty {
                Notice(icon: .search, title: tr("No add-on knows this title"), text: tr("An add-on that covers more may have its details.")) {
                    if core.givesSources { Button("Add an add-on", action: openAddons).buttonStyle(.theme(.main, height: 50, fills: true)) }
                    else { Button("Find an add-on") { places.findAddons() }.buttonStyle(.theme(.main, height: 50, fills: true)) }
                    Button("Try again", action: askAgain).buttonStyle(.theme(.quiet, height: 50, fills: true))
                }
            } else {
                Notice(icon: .cloud, title: core.isOffline ? tr("You’re offline") : tr("This page didn’t load"),
                       text: !core.isOffline ? tr("The add-on with its details didn’t answer.")
                           : hasOthers ? tr("The other episodes come in as soon as you’re online again.") : tr("It comes in as soon as you’re online again.")) {
                    Button("Try again", action: askAgain).buttonStyle(.theme(hasOthers ? .quiet : .main, height: 50, fills: true))
                }
            }
        }
        .padding(.horizontal, measures.margin)
    }

    // MARK: The parts that are in two places

    private var playLabel: String { TitleWords.play(next, details) }
    private var playButton: some View { button(isOverHero: isWide) }
    private var sourceLine: some View { line(isOverHero: isWide) }
    private var columnPlayButton: some View { button(isOverHero: false) }
    private var columnSourceLine: some View { line(isOverHero: false) }

    private func button(isOverHero: Bool) -> some View {
        TitlePlayButton(title: ref(video), sources: sources, label: playLabel, spoken: TitleWords.play(next, details, isSpoken: true), isOverHero: isOverHero, play: { play() }, findAddon: { places.findAddons() })
    }

    private func line(isOverHero: Bool) -> some View {
        TitleSourceLine(title: ref(video), sources: sources, episode: next?.short, spoken: next?.spoken, coming: coming, isOverHero: isOverHero, choose: { choose() },
                        askAgain: askAgain)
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
        let isIn = FilmQueue.shared.holds(title.id)
        if core.givesSources, !hasEpisodes, FilmQueue.takes(type: title.type), isIn || coming == nil {
            actions.append(TitleAction(name: isIn ? tr("In queue") : tr("Add to queue"), icon: isIn ? .check : .rows, isOn: isIn,
                                       hint: isIn ? tr("Removes it from your queue") : tr("It plays after what you are watching"), slot: 3) {
                FilmQueue.shared.toggle(ref(video))
            })
        }
        if core.givesSources, TitleWords.place(next, details) != nil {
            actions.append(TitleAction(name: tr("Play from the start"), icon: .refresh, slot: 4) { stage.play(ref(video), about: about(next?.episode), fromStart: true, with: core) })
        }
        // A film has a button of its own for that.
        if hasEpisodes, HDRFrameCollector.shared.isWanted {
            let seasons = Season.all(of: details.videos), season = seasons.first { $0.episodes.contains { $0.id == opensAt } } ?? seasons.first
            let samples = (season?.episodes ?? []).prefix(3).compactMap { pictures($0) }
            if !samples.isEmpty { actions.append(TitleAction(name: "Save pictures of 3 episodes", icon: .picture, slot: 6) { for sample in samples { sample.save() } }) }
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

    /// Single pictures of an episode, for the training.
    private func pictures(_ episode: Episode) -> HDRPicturesButton? {
        guard HDRFrameCollector.shared.isWanted, core.givesSources, !episode.upcoming else { return nil }
        return HDRPicturesButton(title: ref(episode.id), id: episode.id, name: HDRFrameCollector.picturesName(name, episode), core: core)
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

    private func choose() { choose(video, about(next?.episode), coming ?? TitleWords.coming(next?.episode?.released)) }
    private func choose(_ episode: Episode) { choose(episode.id, about(episode), TitleWords.coming(episode.released)) }

    private func choose(_ video: String?, _ about: FilmAbout, _ coming: String?) {
        // Downloads that still need a source wait until the list is gone.
        getter.holder = title.id
        isChoosing = true
        choosing = Choosing(video: video, about: about, coming: coming)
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

    private func askOnceMore() {
        askAgain()
        round += 1
    }

    // MARK: What it waits for

    private func rate() async {
        // The keychain takes a moment.
        if !hasRated, await Task.detached(operation: { RatingsLibrary.hasKey }).value { waitsForRatings = true }
        let found = await RatingsLibrary.shared.ratings(for: title)
        guard !Task.isCancelled else { return }
        hasRated = true
        withAnimation(HandingOver.motion) { (ratings, waitsForRatings) = (found, false) }
    }

    private func waitLong() async {
        isSlow = false
        guard isBlank, isOnScreen else { return }
        try? await Task.sleep(for: .seconds(7))
        if !Task.isCancelled { withAnimation(HandingOver.motion) { isSlow = true } }
    }

    private var seesItSeen: Bool {
        guard let details else { return false }
        if details.watched || details.progress > 0 || details.lastVideo != nil || details.videos.contains(where: \.watched) { return true }
        return Opinions.shared.of(title.id) != nil || !hasEpisodes && Letterboxd.shared.films.film(name, release: details.release) != nil
    }

    /// The line that speaks for the title makes way before the name goes up to the bar. It only comes back once there is room for it too, or
    /// it would come and go for ever.
    private func measureWords() {
        let callout = 42.0, isFull = isWide && details != nil && words + (isCrowded ? callout : 0) > measures.titleHero - 8
        if isFull != isCrowded { isCrowded = isFull }
    }
}

/// In the strip at the top. Only this follows the sources and the downloads there, and not the page that is just being moved.
private struct SmallPlay: View {
    /// Only the key for it, without anything to see.
    let isKey: Bool
    let title: TitleRef
    let sources: TitleSources
    let label: String
    /// The same in full words.
    let spoken: String
    let play: () -> Void
    let findAddon: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let isHere = Downloads.shared.items.finished(title) != nil, lacks = sources.lacksAddons && !isHere, label = lacks ? tr("Find an add-on") : label
        let act = lacks ? findAddon : play, isOff = sources.isHopeless && !isHere && !lacks
        if isKey { HiddenKey(.return, act: act).disabled(isOff) } else { button(label, lacks, act).disabled(isOff) }
    }

    private func button(_ label: String, _ lacks: Bool, _ act: @escaping () -> Void) -> some View {
        Button(action: act) {
            IconView(lacks ? .plus : .play, size: 18).foregroundStyle(theme.onMain)
                .frame(width: 36, height: 36)
                .background(theme.mainBack, in: .circle)
                .overlay { if let edge = theme.mainEdge { Circle().strokeBorder(edge, lineWidth: 2) } }
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityLabel(lacks ? label : spoken)
        .accessibilityShowsLargeContentViewer { Label { Text(label) } icon: { Image(lacks ? "icon-plus" : "icon-play") } }
    }
}

/// An add-on can have sources for a film that none can describe, and it can be on the device.
private struct LostPlay<Content: View>: View {
    let title: TitleRef
    let sources: TitleSources
    @ViewBuilder let content: Content
    @Environment(\.measures) private var measures

    var body: some View {
        if sources.best != nil || Downloads.shared.items.finished(title) != nil { content.padding(.horizontal, measures.margin) }
    }
}

/// The episodes of a series that are on the device, while its page has nothing else to show.
private struct HereAnyway<Rest: View>: View {
    let title: TitleRef
    /// Gets whether there are some.
    @ViewBuilder let rest: (Bool) -> Rest
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    private static var most: Int { 6 }

    var body: some View {
        let group = DownloadGroup.all(of: Downloads.shared.items.filter { $0.isPlayable && $0.isEpisode && $0.title.id == title.id && $0.title.type == title.type }).first
        VStack(alignment: .leading, spacing: 28) {
            if let group, let next = group.next(after: title.video ?? core.continueWatching.first { $0.id == title.id }?.video) {
                VStack(alignment: .leading, spacing: 14) {
                    RowHead(tr("On this device"))
                    VStack(alignment: .leading, spacing: 14) {
                        let name = next.episode.map { AnimeCounts.number($0.season, $0.episode, overall: $0.overall) } ?? next.title.name
                        Button { play(next) } label: { Caption(tr("Play \(name)"), .play) }
                            .buttonStyle(.theme(.main, height: 54, fills: true))
                            .frame(maxWidth: measures.kind == .phone ? .infinity : 320)
                        ForEach(group.items.prefix(Self.most)) { item in
                            Button { play(item) } label: {
                                DownloadFace(title: item.pictured, name: item.episode?.line ?? item.title.name, notes: [DownloadWords.size(item.bytes)])
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                            .buttonStyle(.press)
                            .accessibilityHint(tr("Plays it"))
                        }
                        if group.items.count > Self.most { WordButton(tr("All \(count: group.items.count) downloads")) { places.open(.downloads) } }
                    }
                    .padding(.horizontal, measures.margin)
                }
            }
            rest(group != nil)
        }
    }

    private func play(_ item: Download) { stage.play(item.title, about: item.about, with: core) }
}

/// Sees to it that the core has this page's title open, with the sources of what plays next.
private struct AsksForSources: ViewModifier {
    let title: TitleRef
    let video: String?
    let isOnScreen: Bool
    /// The list of an episode's sources is over the page.
    let isChoosing: Bool
    /// There was no connection since it last asked.
    @State private var wasOffline = false
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage

    private struct Now: Equatable {
        var isFree: Bool
        var id: String?
        var type: String?
    }

    private struct Back: Equatable {
        var isOffline: Bool
        var isFree: Bool
    }

    func body(content: Content) -> some View {
        // The core is needed for another episode: one was picked, or is about to download. Asked here, so that a row of downloads doesn't
        // draw the page again.
        let isBusy = isChoosing || DownloadGetter.shared.current?.title.id == title.id || HDRFrameCollector.shared.isResolvingTitle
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
            // What failed without a connection comes in by itself. A new one needs a moment until it carries something.
            .task(id: Back(isOffline: core.isOffline, isFree: isFree)) {
                if core.isOffline { return wasOffline = true }
                guard wasOffline, isFree else { return }
                try? await Task.sleep(for: .milliseconds(600))
                guard !Task.isCancelled else { return }
                wasOffline = false
                ask()
            }
    }

    private var isRight: Bool { core.isAt(title) && (video == nil || core.sources?.video == video) }

    private func ask() { core.send(.openTitle(type: title.type, id: title.id, video: video)) }
}
