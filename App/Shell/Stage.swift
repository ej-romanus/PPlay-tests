import Observation
import SwiftUI

/// The film on screen. Only `StartView` shows it, over everything else, so a link from outside can replace what is playing.
@MainActor @Observable
final class Stage {
    private(set) var showing: Showing?
    /// What the page below would play.
    @ObservationIgnored let ahead: FilmAhead
    /// What the viewer has lined up.
    @ObservationIgnored let waiting: FilmQueue

    init(ahead: FilmAhead? = nil, waiting: FilmQueue? = nil) { (self.ahead, self.waiting) = (ahead ?? FilmAhead(), waiting ?? .shared) }

    private func show(_ next: Showing?) { Curtain.fade { showing = next } }

    /// Nothing below the film can be seen. On the Mac it can be in the small window.
    var covers: Bool {
        #if os(macOS)
        showing != nil && !PlayingNow.shared.isAside
        #else
        showing != nil
        #endif
    }

    /// Plays a link that didn't come from an add-on.
    func play(_ item: PlayerItem, onVideo: @escaping (TorrentFile) -> Void, onProgress: @escaping (TimeInterval, TimeInterval) -> Void) {
        close()
        var item = item
        item.start = Resume.earlier(item.start, by: PlaybackSettings.goesBack)
        show(Showing(Showing.Play(item: item, onVideo: onVideo, onProgress: onProgress), about: FilmAbout(title: item.title), waiting: waiting))
    }

    /// Plays a film or episode from its download, or else from its best source as soon as the add-ons have one. For a series
    /// without a video, the episode that comes next.
    func play(_ title: TitleRef, about: FilmAbout? = nil, with core: Core) {
        Keeping.shared.settle(with: core)
        let ready = ahead.take(title)
        close()
        let showing = Showing(title, about: about ?? FilmAbout(title: title.name, art: title.background, poster: title.poster), core, wishes: ready?.wishes, waiting: waiting)
        show(showing)
        if let ready { showing.start(ready.choice, ahead: ready.coming) } else { showing.ask() }
    }

    /// Plays this source, even if the film is on the device. The title is open already.
    /// - Parameters:
    ///   - isPicked: the viewer picked it from the list, so the title stays with it.
    ///   - keeps: false for one that is the best anyway. Then the best leads the next time too, whichever that is.
    func play(_ choice: SourceChoice, of title: TitleRef, about: FilmAbout, isPicked: Bool = false, keeps: Bool = true, with core: Core) {
        Keeping.shared.settle(with: core)
        let ready = ahead.take(title, choice: choice)
        let manner = self.showing.flatMap { $0.title?.playedID == title.playedID ? $0.manner : nil }
        close()
        let showing = Showing(title, about: about, core, wishes: ready?.wishes, waiting: waiting)
        if let manner { showing.manner = manner }
        show(showing)
        showing.start(choice, isPicked: isPicked, keeps: keeps, ahead: ready?.coming)
    }

    func close() {
        ahead.close()
        guard let showing else { return }
        showing.end()
        show(nil)
    }
}

/// How the viewer watches, whatever plays. It goes along to the next film or episode, and to another source.
struct Manner: Equatable {
    var speed = 1.0
    var fills = false
}

extension Manner {
    @MainActor init(of model: PlayerModel, _ fingers: Fingers) { (speed, fills) = (fingers.chosenSpeed, model.choices.fills) }

    @MainActor func apply(to model: PlayerModel) {
        if model.choices.speed != speed { model.setSpeed(speed) }
        if model.choices.fills != fills { model.setFills(fills) }
    }
}

/// One film or episode from the moment it was asked for, through every source that is tried, until it is closed.
@MainActor @Observable
final class Showing: Identifiable {
    enum Step {
        /// The add-ons are being asked.
        case asking
        /// None of them has it, or every source was tried.
        case nothing(tried: Int)
        case playing(Play)
    }

    /// One source of it.
    struct Play: Identifiable {
        let id = UUID()
        var item: PlayerItem
        /// The player that has opened it already.
        var model: PlayerModel?
        /// How the lists of skip times know it.
        var number: VideoNumber?
        var onVideo: (TorrentFile) -> Void = { _ in }
        var onProgress: ((TimeInterval, TimeInterval) -> Void)?
        var onReport: ((PlayerReport) -> Void)?
        /// Asks the add-on for the same file once more.
        var onRenew: (() async -> PlayerItem?)?
    }

    let id = UUID()
    private(set) var step: Step
    private(set) var about: FilmAbout
    /// Another source can take over.
    var hasMore: Bool { core != nil }

    /// The film, or the series with the episode that plays.
    private(set) var title: TitleRef?
    /// The series with its episodes, once it is known.
    private(set) var details: Title.Details?
    /// The episode after this one, or the first film in the queue when there is none.
    private(set) var next: Episode?
    /// The viewer's queue of films, which goes on from one title to another.
    @ObservationIgnored let waiting: FilmQueue
    /// What the viewer put in an order of their own, or `nil` for one after the other. An empty one stops after this episode.
    private(set) var queue: [Episode]?
    /// For as long as this is open, nothing starts by itself.
    var staysHere = false
    /// How many episodes began by themselves since the viewer last did something.
    @ObservationIgnored var alone = 0
    /// The viewer locked the player's screen, which goes on for the next episode.
    @ObservationIgnored var isLocked = false
    @ObservationIgnored var manner = Manner()
    /// The next episode's source, from a while before this one ends.
    private(set) var coming: Coming?
    /// What its file is called, as far as the add-on told.
    @ObservationIgnored private(set) var file: String?
    /// What add-ons have found for what plays.
    private(set) var found = FoundSubtitles()
    /// The languages to start with, which every episode shares.
    @ObservationIgnored private(set) var wishes: TrackWishes
    /// The next season, where it is listed as a series of its own.
    @ObservationIgnored private var sequel: Title?
    /// For the title after this one, by its id.
    @ObservationIgnored private var laterWishes: (title: String, wishes: TrackWishes)?
    /// The series whose next season was looked for, and what that is called.
    @ObservationIgnored private var followed: (title: String, by: String?)?
    /// It goes on through every episode.
    @ObservationIgnored let sleep = SleepTimer()
    @ObservationIgnored private let core: Core?
    @ObservationIgnored private var tried: Set<String> = []
    /// The same by their files, for when an add-on calls one something else the next time.
    @ObservationIgnored private(set) var givenUp = GivenUp()
    /// The source that plays or opens now. `nil` for a download.
    @ObservationIgnored private(set) var current: SourceChoice?
    /// The first one that didn't open, until the viewer has heard of it.
    @ObservationIgnored private var missed: SourceFacts?
    @ObservationIgnored private var watching: Watching?
    @ObservationIgnored private var starting: Task<Void, Never>?
    @ObservationIgnored private var looking: Task<Void, Never>?
    /// How patient the viewer was already, from 0 to 3. The longer it takes, the less will do.
    private(set) var waited = 0
    @ObservationIgnored private var firstAnswer: ContinuousClock.Instant?
    /// What it asked for advice about.
    @ObservationIgnored private var advised: [String] = []
    /// A download comes before every source, but only once.
    @ObservationIgnored private var mayUseDownload = true
    @ObservationIgnored private var preparing: Task<Void, Never>?
    @ObservationIgnored private var hasGenres = false
    /// The source before came too slowly, so the next one is a smaller one.
    @ObservationIgnored private var wantsSmaller = false
    /// How large that one was, and the one that plays now, as far as anyone says.
    @ObservationIgnored private var tooLarge: Int64?
    @ObservationIgnored private var size: Int64?
    /// The viewer left a source, so the title stays with what comes instead. One that only didn't open is no reason for that.
    @ObservationIgnored private var hasLeft = false
    /// The viewer picked the source, so nothing takes its place without them.
    @ObservationIgnored private var isPicked = false
    /// How many sources in a row gave way by themselves.
    @ObservationIgnored private var replaced = 0

    fileprivate init(_ play: Play, about: FilmAbout, waiting: FilmQueue) {
        (step, self.about, core, wishes, self.waiting) = (.playing(play), about, nil, TrackWishes(), waiting)
    }

    fileprivate init(_ title: TitleRef, about: FilmAbout, _ core: Core, wishes: TrackWishes? = nil, waiting: FilmQueue) {
        (step, self.about, self.title, self.core, self.wishes, self.waiting) = (.asking, about, title, core, wishes ?? TrackWishes(title: title.id, isSeries: title.isSeries), waiting)
        learnLanguage(genres: [])
        listenToWishes()
    }

    /// The next episode may have opened with what was wished before.
    private func listenToWishes() {
        wishes.onKeep = { [weak self] in
            MainActor.assumeIsolated {
                self?.stopPreparing()
                // What goes along to the next season isn't the same any more.
                self?.laterWishes = nil
            }
        }
    }

    // MARK: Finding a source

    fileprivate func ask() {
        guard let core, let title else { return }
        step = .asking
        if playsDownload() { return }
        core.send(.openTitle(type: title.type, id: title.id, video: title.video))
    }

    /// Asks every add-on again, and forgets what was tried.
    func askAgain() {
        forget()
        core?.refresh()
        // The core keeps its answers for as long as the title is open.
        core?.send(.closeTitle)
        ask()
    }

    /// Call this whenever the core's title, sources or account change, for as long as the step is `asking`.
    func look() {
        guard case .asking = step, starting == nil, let core, var title, core.isAt(title) else { return }
        if let details = core.title?.details {
            learn()
            dress(with: details)
            if title.video == nil, let next = NextUp.of(details) {
                title.video = next.id
                about.detail = next.label
                guard aim(at: title) else { return }
            }
            // The core would wait for every add-on with details before it finds this out.
            if title.video == nil, let video = details.defaultVideo {
                title.video = video
                guard aim(at: title) else { return }
            }
        } else if title.video == nil, let state = core.title?.state, state == .failed || state == .empty {
            // Nobody can say which episode comes next, but a film may have sources all the same.
            guard !title.isSeries else { return step = .nothing(tried: tried.count) }
            title.video = title.id
            guard aim(at: title) else { return }
        }
        // A series has no sources until it is known which episode comes next.
        if title.isSeries, title.video == nil, core.title?.state == .loading { return }
        guard let sources = core.sources(of: title, video: title.video) else { return }
        looking?.cancel()
        seekAdvice(about: title, with: core)
        var taste = SourceTaste.saved(for: title, aim: wantsSmaller && tooLarge == nil ? .compatibility : .saved, details: core.title?.details)
        taste.tooLarge = [tooLarge, taste.tooLarge].compactMap { $0 }.min()
        taste.givenUp = givenUp
        looking = Task {
            let ranked = await SourceChooser.rankedAway(sources, taste: taste, without: tried)
            guard !Task.isCancelled, case .asking = step, starting == nil else { return }
            guard let best = ranked.first else {
                // Signing in brings the account's add-ons, and those haven't been asked yet.
                if core.account.state != .signingIn, SourceChooser.hasAnswered(sources) { step = .nothing(tried: tried.count) }
                return
            }
            if SourceChooser.isSettled(sources, with: best, taste: taste) { return start(best) }
            let answered = firstAnswer ?? .now
            firstAnswer = answered
            guard SourceChooser.mayStart(best, patience: waited, taste: taste) else { return }
            // Where nothing came for long, the first answer is seldom the only one of that moment.
            try? await Task.sleep(until: answered.advanced(by: .milliseconds(600)), clock: .continuous)
            guard !Task.isCancelled, case .asking = step, starting == nil else { return }
            start(best)
        }
    }

    private func dress(with details: Title.Details) {
        if about.art == nil { about.art = details.background }
        if about.logo == nil { about.logo = details.logo }
    }

    /// Which copies of an anime are the best. The film doesn't wait for it.
    private func seekAdvice(about title: TitleRef, with core: Core) {
        let video = title.video ?? title.id, genres = core.genres(of: title)
        guard advised != [video] + genres else { return }
        advised = [video] + genres
        Task { if await AnimeAdvice.shared.ask(video, genres: genres) { look() } }
    }

    /// Now it is known what to ask for. False if there is nothing to read yet.
    private func aim(at title: TitleRef) -> Bool {
        self.title = title
        // The core often guessed the same, and then it has nothing new to say when it is asked again.
        if core?.sources(of: title, video: title.video) != nil, !playsDownload() { return true }
        if starting == nil { ask() }
        return false
    }

    /// Slow add-ons get this long. After that the best source so far plays, if it is a good one.
    static let patience = Duration.seconds(2.5)
    /// After the second any that plays without trouble will do, and after the third a heavy one too.
    static let waits = [patience, .seconds(5), .seconds(8)]

    func hasWaited(_ level: Int) {
        waited = max(waited, level)
        look()
    }

    // MARK: Playing

    /// - Parameter ahead: the same source, if it is open already.
    func start(_ choice: SourceChoice, isPicked: Bool = false, keeps: Bool = true, ahead: Coming? = nil) {
        guard let core else { return }
        if let title {
            // After one that the viewer didn't want, the title stays with the next one too. After one that didn't open, only today
            // and only this film or episode: the next one's best source is most likely fine. And a slow connection is no reason to
            // see a small file tomorrow.
            if isPicked {
                if keeps { KeptSources.set(title.id, true) } else { KeptSources.free(title.id, video: title.playedID) }
                if let slow = SlowSizes.of(title.id), choice.facts.size ?? 0 >= slow { SlowSizes.set(title.id, nil) }
            } else if wantsSmaller {
                KeptSources.set(title.id, false)
                KeptSources.setLately(title.playedID)
                if let tooLarge { SlowSizes.set(title.id, tooLarge) }
            } else if hasLeft { KeptSources.set(title.id, true) }
            else if !tried.isEmpty { KeptSources.setLately(title.video ?? title.id) }
            else if choice.id != core.sources?.last { KeptSources.set(title.id, false) }
        }
        self.isPicked = isPicked
        current = choice
        size = choice.facts.size
        tried.insert(choice.id)
        about.source = choice.summary
        file = choice.source.file
        mayUseDownload = false
        if let title, core.isAt(title), let details = core.title?.details { dress(with: details) }
        guard let ahead, let resolved = ahead.source?.resolved else { return begin { try await Watching.start(choice.source, with: core) } }
        begin(ahead) { try await Watching.start(resolved, with: core) }
    }

    /// Plays it from the device, if it is there.
    fileprivate func playsDownload() -> Bool {
        guard mayUseDownload, starting == nil, let core, let title,
              let download = Downloads.shared.items.finished(title) else { return false }
        mayUseDownload = false
        current = nil
        // The page that it was opened from may still be there to ask.
        if download.countries == nil { learn() }
        // It starts in the same language as the stream does, also without a connection.
        if let countries = download.countries, !countries.isEmpty { wishes.learn(countries: countries) }
        if let genres = download.genres, !genres.isEmpty { learnLanguage(genres: genres) }
        about.source = tr("Downloaded")
        file = download.origin.file
        if about.detail == nil { about.detail = download.about.detail }
        if about.art == nil { about.art = download.about.art }
        // Another one would need a connection.
        isPicked = true
        begin { try await Watching.start(download, with: core) }
        return true
    }

    /// - Parameter coming: with a player that may have opened it already.
    private func begin(_ coming: Coming? = nil, _ start: @escaping @MainActor () async throws -> Watching?) {
        starting = Task {
            do {
                var started: Watching?
                while started == nil {
                    try Task.checkCancellation()
                    started = try await start()
                    // The film before this one was closed while it still started.
                    if started == nil { try await Task.sleep(for: .milliseconds(50)) }
                }
                guard let watching = started, !Task.isCancelled else {
                    coming?.model?.close()
                    started?.close()
                    return
                }
                starting = nil
                self.watching = watching
                // Until here it stays in the queue, because it may have no source.
                if let title { waiting.remove(title.id) }
                found = FoundSubtitles()
                // It can have a place in it by now, or another address.
                let model = coming?.model.flatMap { $0.item == watching.item ? $0 : nil }
                if model == nil { coming?.model?.close() }
                step = .playing(Play(item: watching.item, model: model, number: number, onVideo: { watching.plays($0) },
                                     onReport: { watching.report($0) }, onRenew: { [core] in await core?.renew(watching.source) }))
            } catch {
                coming?.model?.close()
                guard !Task.isCancelled else { return }
                starting = nil
                didNotOpen()
                playNext()
            }
        }
    }

    private var number: VideoNumber? {
        guard let title else { return nil }
        let isOpen = core?.isAt(title) ?? false
        return VideoNumber(title: title, video: title.video, episodes: isOpen ? core?.title?.details?.videos ?? [] : [])
    }

    /// How many sources there are for what plays, if the core still has them.
    var sourceCount: Int? {
        guard let title, let sources = core?.sources(of: title, video: title.video) else { return nil }
        return sources.groups.reduce(0) { $0 + $1.items.filter { $0.kind == .link || $0.kind == .torrent }.count }
    }

    /// The viewer leaves this source, or had it left as soon as it stalls. The next best one takes over at the same place.
    func playAnother(isSmaller: Bool = false) {
        if isSmaller {
            wantsSmaller = true
            tooLarge = [tooLarge, size].compactMap { $0 }.min()
        } else { hasLeft = true }
        if let current { givenUp.wasLeft(current) }
        playNext()
    }

    private func playNext() {
        watching?.close()
        watching = nil
        let wasPlaying = if case .playing = step { true } else { false }
        step = .asking
        guard let core, let title else { return }
        if core.isAt(title), !title.isSeries || core.sources(of: title, video: title.video) != nil {
            // The add-ons had their time.
            waited = max(waited, 2)
            firstAnswer = firstAnswer ?? .now.advanced(by: .seconds(-1))
            look()
        } else {
            // They are asked from the beginning. A new opening screen counts the time again, and one that was there already doesn't.
            (waited, firstAnswer) = (wasPlaying ? 0 : 2, nil)
            // The core has one title open at a time, and what looks for the next episode would wait for it in vain.
            if coming == nil { stopPreparing() }
            ask()
        }
    }

    /// Only a file counts, not a connection that is gone.
    private func didNotOpen() {
        guard let current, core?.isOffline != true else { return }
        givenUp.died(current)
        missed = missed ?? current.facts
    }

    /// The source never showed anything. The next best one takes its place, unless the viewer has to decide.
    /// - Returns: false if they have to.
    func replaceDead() -> Bool {
        guard let core, !core.isOffline else { return false }
        // The same file from another add-on doesn't count as another one.
        let files = givenUp.dead
        didNotOpen()
        guard !isPicked, files < 3, replaced < 5 else { return false }
        replaced += 1
        playNext()
        return true
    }

    /// "The 4K source didn’t open. This one is 1080p." Ask once there is a picture. It is only said once.
    func takeExcuse() -> String? {
        defer { missed = nil }
        guard let missed, let now = current?.facts, now.quality != .unknown, now.quality < missed.quality else { return nil }
        return tr("The \(missed.qualityName) source didn’t open. This one is \(now.qualityName).")
    }

    /// How long the film should be, in seconds. `nil` for an episode, whose catalogue only says what is usual, and for what the
    /// viewer picked by hand.
    var expectedLength: TimeInterval? {
        guard !isPicked, let title, title.type == "movie" else { return nil }
        return (core?.details(of: title) ?? details)?.runtime.flatMap(HomeWords.minutes).map { Double($0) * 60 }
    }

    /// Starts over with what is known about sources.
    private func forget() {
        (tried, givenUp, current, missed) = ([], GivenUp(), nil, nil)
        (waited, firstAnswer) = (0, nil)
        (mayUseDownload, isPicked, replaced) = (true, false, 0)
        (wantsSmaller, tooLarge, size, hasLeft) = (false, nil, nil, false)
    }

    fileprivate func end() {
        sleep.set(nil)
        #if os(iOS)
        ScreenLight.shared.giveBack()
        #endif
        stopPreparing()
        looking?.cancel()
        starting?.cancel()
        watching?.close()
        watching = nil
        if followed?.by != nil { core?.send(.follow(type: "", id: nil)) }
    }
}

// MARK: - The next episode

extension Showing {
    /// What is ready for the next episode.
    struct Coming {
        var video: String
        /// The best source and how to play it. `nil` for one that is on the device.
        var source: (choice: SourceChoice, resolved: Resolved)?
        /// It has opened the source, and waits.
        var model: PlayerModel?
    }
    /// Reads the episodes from the core. Call it whenever the core's title changes.
    func learn() {
        guard let core, let title, core.isAt(title), let details = core.title?.details else { return }
        // The place in the episode that plays moves all the time, and isn't worth drawing the player again.
        if details.videos != self.details?.videos { self.details = details }
        findNext()
        wishes.learn(countries: details.countries)
        Downloads.shared.learn(countries: details.countries, genres: details.genres, of: title)
        if !details.genres.isEmpty { learnLanguage(genres: details.genres) }
    }

    /// Anime starts in Japanese, so it has to be known what is anime.
    private func learnLanguage(genres: [String]) {
        guard let title, !hasGenres else { return }
        hasGenres = !genres.isEmpty
        let video = title.video ?? title.id, genres = genres.map { $0.lowercased() }
        wishes.learn(isAnime: title.type == "anime" || genres.contains("anime") ? true : nil,
                     isDrawn: genres.isEmpty ? nil : genres.contains("animation"))
        Task { [wishes] in
            let isAnime = await AnimeIndex.shared.isAnime(video: video, genres: genres)
            // Without genres a "no" only says that nobody was asked.
            if isAnime || !genres.isEmpty && !genres.contains("anime") { wishes.learn(isAnime: isAnime, isDrawn: nil) }
            if wishes.now.imdb == nil, let imdb = await AnimeIndex.shared.entries(for: video, genres: genres)?.lazy.compactMap(\.imdb).first { wishes.learn(imdb: imdb) }
        }
    }

    /// Reads what the add-ons found from the core. Call it whenever what plays there changes.
    func learnSubtitles() {
        guard let playback = core?.playback, playback.source == watching?.source else { return }
        let found = FoundSubtitles(playback)
        if found != self.found { self.found = found }
    }

    /// A download plays without the core having its series open.
    func getToKnow() {
        guard let core, let title, title.isSeries, title.video != nil else { return }
        if core.isAt(title) { return learn() }
        core.send(.openTitle(type: title.type, id: title.id, video: title.video))
        findNext()
    }

    /// Call it whenever the queue of films changes.
    func findNext() {
        guard core != nil else { return }
        var next: Episode?
        if let queue { next = queue.first } else if let title, let video = title.video {
            next = details?.episode(after: video) ?? (details == nil ? Self.downloaded(after: title) : nil)
            if next == nil, details?.isLast(video) == true {
                next = sequel?.details?.opening
                if next == nil { seekSequel(of: title) }
            }
        }
        // Not before it is known which episodes there are.
        if next == nil, let title, !title.isSeries || details != nil { next = waiting.first(after: title.id).map(Episode.init) }
        guard next != self.next else { return }
        self.next = next
        if let coming, coming.video != next?.id { stopPreparing() }
    }

    // MARK: The next season, as a series of its own

    private func seekSequel(of title: TitleRef) {
        guard let core, followed?.title != title.id, AnimeSequel.canFollow(title.id) else { return }
        followed = (title.id, nil)
        Task { [weak self] in
            guard let id = await AnimeSequel.shared.after(title.id), let self, followed?.title == title.id else { return }
            followed?.by = id
            core.send(.follow(type: title.type, id: id))
            // The core may have had it already.
            learnSequel()
        }
    }

    /// Call it whenever what follows changes in the core.
    func learnSequel() {
        guard let found = core?.following, found.id == followed?.by, found.id != title?.id, found.details?.opening != nil else { return }
        sequel = found
        findNext()
    }

    /// The name of the series that an episode is from, if that is another one than now.
    func series(of episode: Episode) -> String? { isOfSequel(episode) ? sequel?.details?.name : nil }

    private func isOfSequel(_ episode: Episode) -> Bool { sequel?.details?.videos.contains { $0.id == episode.id } ?? false }

    /// The film that stands in the place of an episode, or `nil` for a real one.
    func film(of episode: Episode) -> TitleRef? { waiting.films.first { $0.playedID == episode.id } }

    /// What comes next is a film of the queue.
    var goesToFilm: Bool { next.flatMap(film) != nil }
    var nextName: String { goesToFilm ? tr("Next film") : tr("Next episode") }

    /// The title with this episode, which can be the next season, or a film.
    private func ref(to episode: Episode) -> TitleRef? {
        if let film = film(of: episode) { return film }
        guard isOfSequel(episode), let sequel, let details = sequel.details else {
            var title = self.title
            title?.video = episode.id
            return title
        }
        return TitleRef(type: sequel.type, id: sequel.id, name: details.name, poster: details.poster, background: details.background,
                        video: episode.id)
    }

    private func isSequel(_ title: TitleRef) -> Bool { title.id == sequel?.id }

    /// What was chosen by hand goes along to the next season, but not to another film.
    private func tracks(for title: TitleRef) -> TrackWishes {
        guard title.id != self.title?.id else { return wishes }
        if let laterWishes, laterWishes.title == title.id { return laterWishes.wishes }
        let next = isSequel(title) ? wishes.handed(to: title.id) : TrackWishes(title: title.id, isSeries: title.isSeries)
        laterWishes = (title.id, next)
        return next
    }

    /// From here on it is about the next season, or about another film.
    private func move(to title: TitleRef) {
        wishes.onKeep = nil
        wishes = tracks(for: title)
        wishes.keepWhatWasHanded()
        listenToWishes()
        if isSequel(title) {
            details = sequel?.details
            about.title = title.name
            (about.poster, about.art) = (title.poster ?? about.poster, title.background ?? about.art)
        } else {
            details = nil
            about = FilmAbout(title: title.name, art: title.background, poster: title.poster)
            if followed?.by != nil { core?.send(.follow(type: "", id: nil)) }
        }
        (sequel, laterWishes, followed, queue, hasGenres) = (nil, nil, nil, nil, false)
    }

    // MARK: An order of the viewer's own

    /// The episodes that come after this one, as far as it is worth showing. The queue's films come after them.
    var upcoming: [Episode] {
        if let queue { return queue }
        guard let details, let video = title?.video else { return next.flatMap { film(of: $0) == nil ? [$0] : nil } ?? [] }
        var list = details.episodes(after: video, 30)
        if list.count < 30, details.isLast(list.last?.id ?? video), let first = sequel?.details?.opening { list.append(first) }
        return list
    }

    /// `nil` goes back to one after the other.
    func setQueue(_ queue: [Episode]?) {
        self.queue = queue
        findNext()
    }

    /// Before everything else that was coming.
    func playNext(_ episode: Episode) { setQueue([episode] + upcoming.filter { $0.id != episode.id }) }

    /// What Settings says, unless the viewer wants something else now.
    var nextWishes: UpNext.Wishes {
        var wishes = UpNext.Wishes.saved
        if staysHere { wishes.playsNext = false }
        return wishes
    }

    // MARK: Keeping it

    /// What plays, as the add-on offered it. `nil` for a download, and once the core has let go of the list.
    private var source: Source? {
        guard let title, let id = watching?.source else { return nil }
        return core?.sources(of: title, video: title.video)?.groups.lazy.flatMap(\.items).first { $0.id == id }
    }

    /// The download of what plays, or `nil` if there is none.
    var download: Download? { title.flatMap { Downloads.shared.find(title: $0.id, video: $0.video) } }
    var canDownload: Bool { source != nil }

    /// - Returns: what went wrong.
    func startDownload() async -> String? {
        guard let core, let title, let source else { return tr("This source isn’t there any more.") }
        do {
            try await Downloads.shared.add(source, title: title, about: about, with: core)
            return nil
        } catch { return error.localizedDescription }
    }

    /// Without a connection, what is on the device says which episodes there are.
    private static func downloaded(after title: TitleRef) -> Episode? {
        let here = DownloadGroup.all(of: Downloads.shared.items.filter { $0.isPlayable && $0.title.id == title.id }).first?.items ?? []
        guard let at = here.firstIndex(where: { $0.title.video == title.video }), here.indices.contains(at + 1),
              let last = here[at].episode, let name = here[at + 1].episode, let video = here[at + 1].title.video,
              name.season == last.season ? name.episode == last.episode + 1 : name.season == last.season + 1 && name.episode == 1 else { return nil }
        return Episode(id: video, title: name.name ?? "", season: name.season, episode: name.episode, thumbnail: here[at + 1].about.art,
                       watched: false, upcoming: false, overall: name.overall)
    }

    /// Finds the best source of what comes next and opens it, so that it starts at once. Call it a while before this one ends, as
    /// often as you like.
    func prepareNext() {
        guard preparing == nil, coming == nil, starting == nil, let core, let next, let title = ref(to: next) else { return }
        let wishes = tracks(for: title)
        if Downloads.shared.items.finished(title) != nil { return coming = Coming(video: next.id) }
        core.send(.openTitle(type: title.type, id: title.id, video: title.video))
        preparing = Task {
            guard let best = await Self.best(of: title, core), let resolved = try? await core.resolve(best.source), !Task.isCancelled,
                  var item = PlayerItem(resolved.playback) else { return }
            item.start = Resume.earlier(item.start, by: PlaybackSettings.goesBack)
            var coming = Coming(video: next.id, source: (best, resolved))
            // Two torrents at once would take from each other.
            if item.magnet == nil {
                coming.model = .usual(item, wishes: wishes)
                coming.model?.prepare()
            }
            self.coming = coming
        }
    }

    /// There is time, so every add-on may answer first.
    static func best(of title: TitleRef, _ core: Core) async -> SourceChoice? {
        let began = ContinuousClock.now
        var hasAdvice = false
        while !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(400))
            let waited = began.duration(to: .now) / .seconds(1)
            guard waited < 60 else { return nil }
            guard let sources = core.sources(of: title, video: title.video) else { continue }
            if !hasAdvice {
                hasAdvice = true
                await AnimeAdvice.shared.ask(title.video ?? title.id, genres: core.genres(of: title))
            }
            let taste = SourceTaste.saved(for: title, details: core.details(of: title))
            let best = await SourceChooser.rankedAway(sources, taste: taste).first
            if let best, SourceChooser.isSettled(sources, with: best, taste: taste) || waited > 15 && SourceChooser.isEasy(best) { return best }
            if best == nil, SourceChooser.hasAnswered(sources) { return nil }
        }
        return nil
    }

    private func stopPreparing() {
        preparing?.cancel()
        preparing = nil
        coming?.model?.close()
        coming = nil
    }

    /// Another episode takes over. The one before has to be closed first, or the two would share the sound.
    func goOn(to episode: Episode, byItself: Bool = false) {
        guard let core, let title = ref(to: episode) else { return }
        let ready = coming.flatMap { $0.video == episode.id ? $0 : nil }
        if ready != nil { coming = nil }
        stopPreparing()
        looking?.cancel()
        watching?.close()
        watching = nil
        let isFilm = film(of: episode) != nil
        if title.id != self.title?.id { move(to: title) }
        self.title = title
        if isFilm { learnLanguage(genres: []) }
        // The end of the list goes back to one after the other.
        if let queue, let at = queue.firstIndex(where: { $0.id == episode.id }) { self.queue = at + 1 < queue.count ? Array(queue[(at + 1)...]) : nil }
        alone = byItself ? alone + 1 : 0
        about.detail = isFilm ? nil : episode.covered().label
        about.source = ready?.source?.choice.summary
        forget()
        findNext()
        if playsDownload() { return }
        guard let ready, let source = ready.source else { return ask() }
        tried.insert(source.resolved.playback.source)
        (current, size) = (source.choice, source.choice.facts.size)
        if isFilm, core.isAt(title) {
            // Its page was opened to find the source, so what is known of it is here already.
            if title.video == nil { self.title?.video = core.sources?.video }
            learn()
            if let details = core.title?.details { dress(with: details) }
        }
        begin(ready) { try await Watching.start(source.resolved, with: core) }
    }
}
