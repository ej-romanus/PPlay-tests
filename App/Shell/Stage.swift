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

    /// Closes what is open for something else, which takes the sound over.
    private func makeRoom() {
        let isOpen = showing != nil
        close()
        if isOpen { SystemPlayback.expectMore() }
    }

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
        makeRoom()
        var item = item
        item.start = Resume.earlier(item.start, by: PlaybackSettings.goesBack)
        show(Showing(Showing.Play(item: item, onVideo: onVideo, onProgress: onProgress), about: FilmAbout(title: item.title), waiting: waiting))
    }

    /// Plays a film or episode from its download, or else from its best source as soon as the add-ons have one. For a series
    /// without a video, the episode that comes next.
    /// - Parameter fromStart: whatever place is kept in it.
    func play(_ title: TitleRef, about: FilmAbout? = nil, fromStart: Bool = false, with core: Core) {
        Keeping.shared.settle(with: core)
        let headStart = ahead.waited(for: title), ready = ahead.take(title)
        makeRoom()
        let showing = Showing(title, about: about ?? FilmAbout(title: title.name, art: title.background, poster: title.poster), core, wishes: ready?.wishes, waiting: waiting)
        if ready == nil, let headStart { showing.headStart = headStart }
        show(showing)
        if fromStart { showing.place = 0 }
        if let ready { showing.start(ready.choice, ahead: ready.coming) } else { showing.ask() }
    }

    /// Plays this source, even if the film is on the device. The title is open already.
    /// - Parameters:
    ///   - isPicked: the viewer picked it from the list, so the title stays with it.
    ///   - keeps: false for one that is the best anyway. Then the best leads the next time too, whichever that is.
    func play(_ choice: SourceChoice, of title: TitleRef, about: FilmAbout, isPicked: Bool = false, keeps: Bool = true, with core: Core) {
        Keeping.shared.settle(with: core)
        // Another source of what plays. The sleep timer, the queue and everything else that is set for this evening stay.
        if let showing, showing.hasMore, showing.title?.playedID == title.playedID {
            ahead.close()
            return showing.change(to: choice, isPicked: isPicked)
        }
        let ready = ahead.take(title, choice: choice)
        makeRoom()
        let showing = Showing(title, about: about, core, wishes: ready?.wishes, waiting: waiting)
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
    /// The picture was turned for someone who lies down.
    var turns = 0
    /// The film's own volume, for the M key on an iPad. The Mac keeps its volume by itself.
    var volume = 1.0
    /// It starts over at its end. That goes to another source, but not to another film.
    var repeats = false
    /// The part that repeats, or only its start. It goes to another source of the same film, too.
    var loop: Fingers.Loop?
}

extension Manner {
    @MainActor init(of model: PlayerModel, _ fingers: Fingers) {
        (speed, fills, turns) = (fingers.chosenSpeed, model.choices.fills, model.turns)
        (volume, repeats, loop) = (model.choices.volume, model.repeats, fingers.loop)
    }

    @MainActor func apply(to model: PlayerModel) {
        if model.choices.speed != speed { model.setSpeed(speed) }
        if model.choices.fills != fills { model.setFills(fills) }
        if model.turns != turns { model.turnPicture(to: turns) }
        if model.repeats != repeats { model.setRepeats(repeats) }
        #if os(iOS)
        if model.choices.volume != volume { model.setVolume(volume) }
        #endif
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
        /// Another source can take its place.
        var givesWay: () -> Bool = { false }
        /// It took over from another film or episode in the player.
        var follows = false
        /// Where the viewer had stopped before, for one that starts at its beginning all the same.
        var passedOver: TimeInterval?
    }

    struct Left {
        var episode: Episode
        var place: TimeInterval
        var queue: [Episode]?

        /// Not one that had hardly begun, or that was as good as over.
        static func isWorth(_ place: TimeInterval, of length: TimeInterval) -> Bool { place > 60 && place <= length * 0.9 }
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
    /// When that was.
    @ObservationIgnored private var lastTouch = ProcessInfo.processInfo.systemUptime
    var untouched: TimeInterval { ProcessInfo.processInfo.systemUptime - lastTouch }
    /// The episode that was left in its middle for this one, maybe by a slip.
    private(set) var left: Left?
    /// When the player began to leave for what plays now, to know how long that takes.
    @ObservationIgnored var leftAt: ContinuousClock.Instant?
    /// The viewer locked the player's screen, which goes on for the next episode.
    @ObservationIgnored var isLocked = false
    @ObservationIgnored var manner = Manner()
    /// The next episode's source, from a while before this one ends.
    private(set) var coming: Coming?
    /// What its file is called, as far as the add-on told.
    @ObservationIgnored private(set) var file: String?
    /// What add-ons have found for what plays.
    private(set) var found = FoundSubtitles()
    /// The viewer's own files and links for it, which every other source gets too.
    private(set) var added: [PlayerItem.Subtitle] = []
    var offers: [PlayerItem.Subtitle] { added + found.subtitles }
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
    /// For how long the page below had asked already. It counts once.
    @ObservationIgnored fileprivate var headStart = Duration.zero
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
    /// Another source plays without trouble, as far as one can say beforehand.
    @ObservationIgnored private var hasSpare = false
    /// Why the source before is gone, until there is a picture again.
    enum Change: Equatable { case left(hasPlace: Bool), smaller(hasPlace: Bool), dead }
    private(set) var change: Change?
    /// How many sources in a row gave way by themselves.
    @ObservationIgnored private var replaced = 0
    /// Where the next source starts, in place of what the core has kept.
    @ObservationIgnored fileprivate var place: TimeInterval?
    /// What plays next took over from another film or episode.
    @ObservationIgnored private var follows = false
    /// How often the core was sent back to this title, after something else was opened there.
    @ObservationIgnored private var returns = 0
    /// What none of the add-ons has. It waits for the viewer, and a film of the queue lets the next one go first.
    private(set) var lacksSource: Set<String> = []
    /// How often looking for the next one's source came to nothing, and when it is tried again.
    @ObservationIgnored private var failures = 0
    @ObservationIgnored private var triesAgain: ContinuousClock.Instant?
    @ObservationIgnored private var memoryWarning: NSObjectProtocol?
    /// The player has closed, and nothing starts here any more.
    @ObservationIgnored private var isOver = false
    /// The viewer has the list of sources open, which needs the core for what plays now.
    @ObservationIgnored var listsSources = false { didSet { if listsSources, coming == nil { stopPreparing() } } }

    fileprivate init(_ play: Play, about: FilmAbout, waiting: FilmQueue) {
        (step, self.about, core, wishes, self.waiting) = (.playing(play), about, nil, TrackWishes(), waiting)
    }

    fileprivate init(_ title: TitleRef, about: FilmAbout, _ core: Core, wishes: TrackWishes? = nil, waiting: FilmQueue) {
        (step, self.about, self.title, self.core, self.wishes, self.waiting) = (.asking, about, title, core, wishes ?? TrackWishes(title: title.id, isSeries: title.isSeries), waiting)
        learnLanguage(genres: [])
        listenToWishes()
        #if os(iOS)
        memoryWarning = NotificationCenter.default.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.makeSpace() }
        }
        #endif
    }

    /// What plays goes first. The next one is opened when its turn comes, or a while from now.
    private func makeSpace() {
        guard coming != nil || preparing != nil else { return }
        PlayerLog.note("Memory was short, so the next one was closed")
        stopPreparing()
        triesAgain = .now + .seconds(120)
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
        returns = 0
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
            guard !title.isSeries else { return giveUp() }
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
                if core.account.state != .signingIn, SourceChooser.hasAnswered(sources) { giveUp() }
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

    private func giveUp() {
        step = .nothing(tried: tried.count)
        SystemPlayback.letGo()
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

    func takeHeadStart() -> Duration {
        defer { headStart = .zero }
        return headStart
    }

    func hasWaited(_ level: Int) {
        waited = max(waited, level)
        // The core was asked for something else meanwhile, and nothing would ever come in.
        if case .asking = step, starting == nil, returns < 2, let core, let title, title.video != nil,
           !core.isAt(title) || core.sources.map({ $0.video != title.video }) ?? false {
            returns += 1
            core.send(.openTitle(type: title.type, id: title.id, video: title.video))
        }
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
        guard let ahead, let resolved = ahead.source?.resolved else { return begin { [place] in try await Watching.start(choice.source, at: place, with: core) } }
        begin(ahead) { [place] in try await Watching.start(resolved, at: place, with: core) }
    }

    /// Plays it from the device, if it is there.
    /// - Parameter ahead: with the player that may have opened it already.
    fileprivate func playsDownload(ahead: Coming? = nil) -> Bool {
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
        begin(ahead) { [place] in try await Watching.start(download, at: place, with: core) }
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
                let startsAfresh = place == 0
                place = nil
                step = .playing(Play(item: watching.item, model: model, number: number, onVideo: { watching.plays($0) },
                                     onReport: { watching.report($0) }, onRenew: { [core] in await core?.renew(watching.source) },
                                     givesWay: { [weak self] in self?.mayGiveWay ?? false }, follows: follows,
                                     passedOver: startsAfresh ? watching.kept : nil))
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
    func playAnother(isSmaller: Bool = false, hasPlace: Bool = false) {
        change = isSmaller ? .smaller(hasPlace: hasPlace) : .left(hasPlace: hasPlace)
        if isSmaller {
            wantsSmaller = true
            tooLarge = [tooLarge, size].compactMap { $0 }.min()
        } else { hasLeft = true }
        if let current { givenUp.wasLeft(current) }
        playNext()
    }

    private func playNext() {
        let wasPlaying = if case .playing = step { true } else { false }
        SystemPlayback.expectMore()
        letGo()
        step = .asking
        guard let core, let title else { return }
        // Near its end the core is at the next episode, and has to be asked for this one again.
        let isThere = core.sources(of: title, video: title.video) != nil
        if isThere {
            // The add-ons had their time.
            waited = max(waited, 2)
            firstAnswer = firstAnswer ?? .now.advanced(by: .seconds(-1))
            return look()
        }
        // They are asked from the beginning. A new opening screen counts the time again, and one that was there already doesn't.
        (waited, firstAnswer) = (wasPlaying ? 0 : 2, nil)
        if coming == nil { stopPreparing() }
        ask()
    }

    /// Closes the source that plays. The next one starts exactly where it was.
    private func letGo() {
        place = watching?.reached ?? place
        (follows, listsSources) = (false, false)
        watching?.close()
        watching = nil
    }

    /// Only a file counts, not a connection that is gone.
    private func didNotOpen() {
        guard let current, core?.isOffline != true else { return }
        givenUp.died(current)
        missed = missed ?? current.facts
    }

    /// The viewer picked another source for what plays. Everything else stays as it is.
    fileprivate func change(to choice: SourceChoice, isPicked: Bool) {
        if coming == nil { stopPreparing() }
        looking?.cancel()
        starting?.cancel()
        starting = nil
        change = nil
        SystemPlayback.expectMore()
        letGo()
        (waited, firstAnswer, missed) = (0, nil, nil)
        (wantsSmaller, tooLarge, replaced) = (false, nil, 0)
        step = .asking
        start(choice, isPicked: isPicked)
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
        change = .dead
        playNext()
        return true
    }

    /// Only for one that nobody picked, and while there is another that plays without trouble.
    private var mayGiveWay: Bool { hasSpare && !isPicked && current != nil && replaced < 3 && core?.isOffline == false }

    /// Looks whether there is one. Call it whenever the core's sources change while a film plays.
    func lookForSpare() async {
        guard let core, let title, current != nil, let sources = core.sources(of: title, video: title.video) else { return hasSpare = false }
        var taste = SourceTaste.saved(for: title, details: core.details(of: title))
        taste.givenUp = givenUp
        let next = await SourceChooser.rankedAway(sources, taste: taste, without: tried).first
        if !Task.isCancelled { hasSpare = next.map(SourceChooser.isEasy) ?? false }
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
        (waited, firstAnswer, headStart) = (0, nil, .zero)
        (mayUseDownload, isPicked, replaced) = (true, false, 0)
        (wantsSmaller, tooLarge, size, hasLeft) = (false, nil, nil, false)
        (place, follows, listsSources, change) = (nil, false, false, nil)
    }

    fileprivate func end() {
        isOver = true
        if let memoryWarning { NotificationCenter.default.removeObserver(memoryWarning) }
        SystemPlayback.letGo()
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
        var made = ContinuousClock.now

        /// Servers close what nobody reads, and links run out. Such a source would count as one that doesn't work. What is on the device stays good.
        func isOld(at now: ContinuousClock.Instant = .now) -> Bool { source != nil && made.duration(to: now) > .seconds(600) }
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
        if next == nil, let title, !title.isSeries || details != nil { next = waiting.first(after: title.id, unlike: lacksSource).map(Episode.init) }
        guard next != self.next else { return }
        // What was being looked for is about the one before.
        if next?.id != self.next?.id { stopPreparing() }
        self.next = next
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
    var nextName: String { goesToFilm ? tr("Next film") : beginsSeason ? tr("Next season") : tr("Next episode") }

    private var beginsSeason: Bool {
        guard let next else { return false }
        if isOfSequel(next) { return next.id == sequel?.details?.opening?.id }
        guard let season = next.season, let now = details?.videos.first(where: { $0.id == title?.video })?.season else { return false }
        return now > 0 && season > now
    }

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
        (self.queue, lacksSource) = (queue, [])
        findNext()
    }

    /// Before everything else that was coming.
    func playNext(_ episode: Episode) { setQueue([episode] + upcoming.filter { $0.id != episode.id }) }

    /// What Settings says, unless the viewer wants something else now.
    var nextWishes: UpNext.Wishes {
        var wishes = UpNext.Wishes.saved
        if staysHere || lacksNext { wishes.playsNext = false }
        return wishes
    }

    /// Every add-on was asked, and none has what comes next.
    var lacksNext: Bool { next.map { lacksSource.contains($0.id) } ?? false }

    /// The viewer brought subtitles along.
    func keeps(_ subtitles: PlayerItem.Subtitle) {
        if !added.contains(where: { $0.url == subtitles.url }) { added.append(subtitles) }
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
        // Too old to start with, so another one has to be ready by then.
        if coming?.isOld() == true { stopPreparing() }
        guard preparing == nil, coming == nil, starting == nil, !listsSources, failures < 4, triesAgain.map({ .now >= $0 }) ?? true,
              let core, let next, !lacksNext, let title = ref(to: next) else { return }
        let wishes = tracks(for: title)
        if let download = Downloads.shared.items.finished(title) {
            coming = Coming(video: next.id, model: Downloads.shared.item(for: download).map { Self.opened($0, wishes) })
            return
        }
        // The core keeps the answers it has for as long as the title is open, and silent add-ons stay silent.
        if failures > 0 { core.send(.closeTitle) }
        core.send(.openTitle(type: title.type, id: title.id, video: title.video))
        if let number = VideoNumber(title: title, video: next.id, episodes: details?.videos ?? []) { Task.detached(priority: .utility) { await SkipFinder().learn(number) } }
        preparing = Task {
            let (coming, problem) = await Self.ready(title, wishes, core)
            guard !Task.isCancelled else { coming?.model?.close(); return }
            preparing = nil
            self.coming = coming
            guard let problem else { return }
            PlayerLog.note("Next episode not ready: \(problem.rawValue)")
            if problem == .noSource {
                lacksSource.insert(next.id)
                return findNext()
            }
            // It is called again all the time.
            triesAgain = .now + .seconds([10, 20, 40][min(failures, 2)])
            failures += 1
        }
    }

    private enum Problem: String { case noSource = "no source", silent = "no answer", refused = "link refused" }

    private static func ready(_ title: TitleRef, _ wishes: TrackWishes, _ core: Core) async -> (Coming?, Problem?) {
        var refused: Set<String> = []
        while refused.count < 3 {
            switch await best(of: title, core, without: refused) {
            case .best(let best):
                if let resolved = try? await core.resolve(best.source), let item = PlayerItem(resolved.playback) {
                    // Two torrents at once would take from each other.
                    return (Coming(video: title.playedID, source: (best, resolved), model: item.magnet == nil ? opened(item, wishes) : nil), nil)
                }
                refused.insert(best.id)
            case .none: return (nil, refused.isEmpty ? .noSource : .refused)
            case .unknown: return (nil, .silent)
            }
            if Task.isCancelled { break }
        }
        return (nil, .refused)
    }

    private static func opened(_ item: PlayerItem, _ wishes: TrackWishes) -> PlayerModel {
        var item = item
        item.start = Resume.earlier(item.start, by: PlaybackSettings.goesBack)
        let model = PlayerModel.usual(item, wishes: wishes)
        model.prepare()
        return model
    }

    /// What asking for the best source came to.
    enum Found {
        case best(SourceChoice)
        /// Every add-on has answered, and there is nothing to play.
        case none
        /// Not all of them did, so there may be something.
        case unknown

        var choice: SourceChoice? { if case .best(let choice) = self { choice } else { nil } }
    }

    /// There is time, so every add-on may answer first.
    /// - Parameters:
    ///   - tried: the ids of sources that can't be opened.
    ///   - patience: after so many seconds one that is easy to play will do.
    static func best(of title: TitleRef, _ core: Core, without tried: Set<String> = [], patience: Double = 15) async -> Found {
        let began = ContinuousClock.now
        var hasAdvice = false
        while !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(400))
            let waited = began.duration(to: .now) / .seconds(1)
            guard waited < 60 else { return .unknown }
            guard let sources = core.sources(of: title, video: title.video) else { continue }
            if !hasAdvice {
                hasAdvice = true
                await AnimeAdvice.shared.ask(title.video ?? title.id, genres: core.genres(of: title))
            }
            let taste = SourceTaste.saved(for: title, details: core.details(of: title))
            let best = await SourceChooser.rankedAway(sources, taste: taste, without: tried).first
            if let best, SourceChooser.isSettled(sources, with: best, taste: taste) || waited > patience && SourceChooser.isEasy(best) { return .best(best) }
            if best == nil, SourceChooser.hasAnswered(sources) {
                // Without a connection they all fail at once.
                return core.isOffline || sources.groups.isEmpty || sources.groups.contains { $0.state == .failed } ? .unknown : .none
            }
        }
        return .unknown
    }

    private func stopPreparing() {
        preparing?.cancel()
        preparing = nil
        coming?.model?.close()
        coming = nil
        (failures, triesAgain) = (0, nil)
    }

    /// Someone is there.
    func touched() {
        alone = 0
        lastTouch = ProcessInfo.processInfo.systemUptime
    }

    /// The new one has a picture.
    func hasPicture() {
        if let leftAt { PlayerLog.note("Next episode after \(((leftAt.duration(to: .now) / .seconds(1)) * 10).rounded() / 10) s") }
        leftAt = nil
        if change != nil { change = nil }
    }

    /// Takes back the step to this episode.
    func goBack() {
        guard let left else { return }
        goOn(to: left.episode, at: Resume.earlier(left.place, by: PlaybackSettings.goesBack))
        setQueue(left.queue)
    }

    /// Another episode takes over. The one before has to be closed first, or the two would share the sound.
    /// - Parameters:
    ///   - start: where it starts, in place of what the core has kept.
    ///   - from: how far the one before was, for one that was left by hand.
    func goOn(to episode: Episode, byItself: Bool = false, at start: TimeInterval? = nil, from: (place: TimeInterval, length: TimeInterval)? = nil) {
        // Closed while one was fading into the next. The player before this has kept the sound for it.
        guard !isOver else { return SystemPlayback.letGo() }
        guard let core, let title = ref(to: episode) else { return }
        // Only within a series, where the next one is a slip away and the account keeps one place for all of them.
        let before = details?.videos.first { $0.id == self.title?.video }
        if !byItself, title.id == self.title?.id, let before, let from, Left.isWorth(from.place, of: from.length) {
            left = Left(episode: before, place: from.place, queue: queue)
        } else { left = nil }
        let ready = coming.flatMap { $0.video == episode.id && !$0.isOld() ? $0 : nil }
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
        // Whoever starts it all the same wants the add-ons to look again.
        if lacksSource.contains(episode.id) { core.send(.closeTitle) }
        lacksSource = []
        forget()
        (follows, place) = (true, start)
        (added, manner.repeats, manner.loop) = ([], false, nil)
        findNext()
        if playsDownload(ahead: ready) { return }
        guard let ready, let source = ready.source else {
            ready?.model?.close()
            return ask()
        }
        tried.insert(source.resolved.playback.source)
        (current, size) = (source.choice, source.choice.facts.size)
        if isFilm, core.isAt(title) {
            // Its page was opened to find the source, so what is known of it is here already.
            if title.video == nil { self.title?.video = core.sources?.video }
            learn()
            if let details = core.title?.details { dress(with: details) }
        }
        begin(ready) { [place] in try await Watching.start(source.resolved, at: place, with: core) }
    }
}
