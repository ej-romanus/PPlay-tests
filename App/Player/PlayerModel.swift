import Foundation
import Observation

/// What becomes of the film, for whoever keeps track of what was watched. Times are where the picture is, in seconds.
enum PlayerReport: Equatable {
    /// Several times a second while it plays, and after every skip.
    case moved(to: TimeInterval, of: TimeInterval)
    case paused(Bool)
    case ended, failed
    /// What is in the file, a moment after it began.
    case learned(OpenedFile)
    /// Where its credits begin that run to its end. Only when that is agreed.
    case credits(TimeInterval?)
}

/// Holds what the screen shows, and passes what the viewer does on to the player. Main thread only.
@Observable
final class PlayerModel {
    enum Phase: Equatable { case opening, ready, ended, failed(String) }

    enum Trouble { case stalls, slow }

    static let speeds: [Double] = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2]

    private(set) var item: PlayerItem
    private(set) var phase = Phase.opening {
        didSet {
            stayAwake()
            if phase != .opening && phase != .ready {
                Device.finishesOpening(false)
                isLanding = false
            }
        }
    }
    /// The link failed only because its server couldn't prove who it is.
    private(set) var serverIsUnknown = false
    private(set) var paused = false
    private(set) var buffering = false
    /// The film has been opened and its first picture is on screen.
    private(set) var showing = false
    /// The film was moved, and hasn't shown its new place yet.
    private(set) var isLanding = false
    private(set) var time: TimeInterval
    private(set) var duration: TimeInterval = 0
    private(set) var buffered: TimeInterval = 0
    private(set) var audio: [PlayerTrack] = []
    private(set) var subtitles: [PlayerTrack] = []
    private(set) var chapters: [Chapter] = []
    private(set) var choices = PlayerChoices()
    private(set) var pick: PlayerPick
    private(set) var smallWindow = SmallWindow.isOurs ? .ready : SmallWindow.unavailable
    /// What the sound goes to over AirPlay, and whether the picture is there too.
    private(set) var airPlayName: String?
    private(set) var onTelevision = false
    /// What there is to try when nothing is seen or heard there.
    private(set) var televisionWays = TelevisionWays()
    /// Something to know about this film, for a few seconds.
    private(set) var notice: String?
    /// Takes back what the notice tells of, or does what it offers, if that is possible.
    private(set) var undoNotice: (() -> Void)?
    /// What the button for that says.
    private(set) var noticeButton = ""
    /// Where the film is.
    private(set) var picture: PlatformView?
    /// How wide the picture is for its height.
    private(set) var shape = 16.0 / 9
    /// Only kept up to date while something calls `refreshInfo()`.
    private(set) var info: PlaybackInfo?
    /// Where the line is that divides the film as it was made from the film as it is shown, while the viewer compares.
    private(set) var split: Double?
    /// The film comes too slowly, or not at all any more, and connecting again didn't help. Goes away by itself.
    private(set) var trouble: Trouble?
    /// Starts over at its end, again and again.
    private(set) var repeats = false
    /// False when the sleep timer waits for the end.
    @ObservationIgnored var mayRepeat: () -> Bool = { true }
    /// Quarter turns of the picture against the clock, from 0 to 3.
    private(set) var turns = 0
    /// What became of the picture options.
    private(set) var pictureState = PictureState.plain
    /// What the sound comes out of, whose settings are in `choices`.
    private(set) var soundOutput = SoundOutput.speakers
    private(set) var usesApple = false
    /// A line of ours stands in for the subtitles while the viewer moves it.
    private(set) var movesSubtitles = false
    private(set) var coversSubtitles = false
    /// The torrent's videos, and whether the viewer is choosing one.
    private(set) var videos: [TorrentFile] = []
    var choosesVideo = false { didSet { stayAwake() } }
    /// Only kept up to date while something calls `refreshActivity()` or `refreshInfo()`.
    private(set) var activity: TorrentStats?

    @ObservationIgnored private var waitNotice: Task<Void, Never>?
    @ObservationIgnored private var noticeEnd: Task<Void, Never>?
    /// A panel lies over the film, and nobody sees a notice below it.
    @ObservationIgnored private var isCovered = false
    @ObservationIgnored private var saidAt = ContinuousClock.now
    @ObservationIgnored private var briefly: Task<Void, Never>?
    /// Moves subtitle files to where the film's own lines are.
    let fitter = SubtitleFitter()
    @ObservationIgnored private var stall = Stall()
    @ObservationIgnored private var latePictures = LatePictures()
    /// Of all films since power was last there.
    private static var batteryUse = BatteryUse()
    @ObservationIgnored private var stallWatch: Task<Void, Never>?
    @ObservationIgnored private var troubleEnd: Task<Void, Never>?
    /// Set while the film waits for a new link.
    @ObservationIgnored private var renewing: Task<Void, Never>?
    /// Asks the add-on for the film's address of now, while the film stays open.
    @ObservationIgnored private var relinking: Task<Void, Never>?
    @ObservationIgnored private var renewed: ContinuousClock.Instant?
    /// The same for a link that came while the film stayed open. If it has to be opened again after all, that may bring another one.
    @ObservationIgnored private var relinked: ContinuousClock.Instant?
    /// The link failed while nobody was looking.
    @ObservationIgnored private var renewsOnReturn = false
    /// The same for a film that Apple's player had shown, whose link then said nothing more.
    @ObservationIgnored private var comesBackOnReturn = false
    /// Nothing comes in from the internet, so no source would work now. The film opens by itself as soon as something does.
    private(set) var nothingComes = false
    /// Finds out whether that is so, and later whether it is over.
    @ObservationIgnored private var reaching: Task<Void, Never>?
    @ObservationIgnored private var reached: ContinuousClock.Instant?
    /// There has been a picture, so the link was good once.
    @ObservationIgnored private var hasPlayed = false
    @ObservationIgnored private var hasTold = false
    /// The viewer knows that this device has no hardware for the film. A new link doesn't change that.
    @ObservationIgnored private var saidSlowly = false
    /// What the lock screen says besides the title, and what its button for the next episode does.
    @ObservationIgnored var lockScreen = LockScreen() { didSet { system?.update() } }

    /// Called with the position and length whenever they are worth keeping.
    @ObservationIgnored var onProgress: ((TimeInterval, TimeInterval) -> Void)?
    /// Whether anything comes in from the internet at all. Without it every failure is the source's.
    @ObservationIgnored var reaches: (() async -> Bool)?
    @ObservationIgnored var onReport: ((PlayerReport) -> Void)?
    /// Asks where the film came from for the same file once more, because some links run out. `nil` if it has none.
    @ObservationIgnored var onRenew: (() async -> PlayerItem?)?
    /// Called with the torrent's video that is about to play.
    @ObservationIgnored var onVideo: ((TorrentFile) -> Void)?
    /// Whether another source can take the place of this one, if nothing at all comes from its link.
    @ObservationIgnored var givesWay: () -> Bool = { false }
    /// Runs until the link has had its time.
    @ObservationIgnored private var giving: Task<Void, Never>?
    /// This device has no connection.
    var isOffline = false { didSet { if isOffline != oldValue { connectionChanged() } } }
    /// Runs for a moment once it is back.
    @ObservationIgnored private var backOnline: Task<Void, Never>?
    @ObservationIgnored private let makeMPV: () -> PlayerBackend
    @ObservationIgnored private let makeReader: (() -> FilmReader)?
    /// What the film starts with, and what is kept of the viewer's choices.
    @ObservationIgnored let wishes: TrackWishes
    @ObservationIgnored var screenShowsHDR = { PictureDisplay.showsHDR }
    /// Add-ons found subtitles that nobody has looked at yet.
    @ObservationIgnored private var hasNewSubtitles = false
    /// The numbers of subtitles that couldn't be fetched or read.
    @ObservationIgnored private var missing: Set<Int> = []
    /// What the internet has for this film, and how well each file goes with this copy of it. Empty until someone asked.
    @ObservationIgnored private var online: [SubtitleSearch.Found] = []
    @ObservationIgnored private var matches: [URL: SubtitleMatch] = [:]
    /// Where the film was when it had opened.
    @ObservationIgnored private var readyAt: TimeInterval = 0
    /// The second subtitles couldn't be fetched, and others took their place without a word.
    @ObservationIgnored private var hasReplacedSecond = false
    @ObservationIgnored private var hasToldOfMissing = false
    /// The notice is about subtitles that aren't there, so it goes when some come.
    @ObservationIgnored private var tellsOfMissing = false
    /// The delay that was kept for this title was looked at, and what it was used for.
    @ObservationIgnored private var hasRecalledDelay = false
    @ObservationIgnored private var recalledDelay: KeptTracks.Delay?
    /// A delay is set in many small steps, and only the last is worth keeping.
    @ObservationIgnored private var keepingDelay: Task<Void, Never>?
    /// The viewer added this file before the film had told of its tracks, so nobody knows its number yet.
    @ObservationIgnored private var wantsAdded: URL?
    /// What was shown before others took its place for a while.
    @ObservationIgnored private var lentOver: Int?
    /// They were there when the film had to be opened again, and are still wanted.
    @ObservationIgnored private var lendsAgain = false
    /// Called with the seconds, before the film moves.
    @ObservationIgnored var onSkip: ((TimeInterval) -> Void)?
    /// The viewer brought these along, so they belong to every other source of this film too.
    @ObservationIgnored var onAdd: ((PlayerItem.Subtitle) -> Void)?
    /// Someone used headphones, the lock screen or the small window, which nothing on this screen hears of.
    @ObservationIgnored var onTouch: (() -> Void)?
    @ObservationIgnored private let torrents: TorrentSource
    @ObservationIgnored private let id = UUID()
    /// What the players get: the item, with the address of the torrent's video in it.
    @ObservationIgnored private var film: PlayerItem
    /// Set until the player has a torrent's address.
    @ObservationIgnored private var finding: Task<Void, Never>?
    @ObservationIgnored private var stopping: Task<Void, Never>?
    @ObservationIgnored private(set) var away = false
    /// The app was left while a link was opening.
    @ObservationIgnored private var playsOnReturn = false
    /// The torrent was stopped because the app is away.
    @ObservationIgnored private var asleep = false
    @ObservationIgnored private var backend: PlayerBackend?
    @ObservationIgnored private var reader: FilmReader?
    /// While the reader is busy mpv already opens the film, and waits for the answer.
    @ObservationIgnored private var mpvIsReady = false
    @ObservationIgnored private var playerIsChosen = false
    @ObservationIgnored private var appleGaveUp = false
    /// There has been a picture in Apple's player, so it can play this film.
    @ObservationIgnored private var appleHasShown = false
    /// How often it opened the film again since then, after it had heard nothing more from the link.
    @ObservationIgnored private var comebacks = 0
    /// The film is with mpv only for something that the viewer wants, and goes back when they don't any more.
    private(set) var isLent = false
    /// What Apple's player read of this film, also while mpv has it.
    private var read: Film?
    @ObservationIgnored private var isLentForSound = false
    @ObservationIgnored private var hasReadSettings = false
    /// AirPlay was chosen when the film couldn't move to a television.
    @ObservationIgnored private var movesLater = false
    /// A film came back from the television while nobody could read why.
    @ObservationIgnored private var toldLater: TelevisionProblem?
    @ObservationIgnored private var system: SystemPlayback?
    @ObservationIgnored private var lastSaved: TimeInterval = -1
    /// Where the film last stopped before its end, and whether the player had paused by itself.
    @ObservationIgnored private var cutAt: TimeInterval = -1
    @ObservationIgnored private var pausedByItself = false
    @ObservationIgnored private var seekingUntil = Date.distantPast
    /// Where the player was last asked to open the film, and whether the viewer has gone somewhere else since.
    @ObservationIgnored private var launchedAt: TimeInterval = 0
    @ObservationIgnored private var movedSince = false
    @ObservationIgnored private var landsNearby = false
    /// Runs while mpv opens a link, which can stay silent for good.
    @ObservationIgnored private var silence: Task<Void, Never>?
    /// The link was asked once more, with a new connection.
    @ObservationIgnored private var askedAgain = false
    /// The reader got something from it, so it is slow at most.
    @ObservationIgnored private var linkAnswers = false
    /// The film waits for `start()`, and so does what its reader said.
    @ObservationIgnored private var isPreparing = false
    @ObservationIgnored private var isLight = false
    @ObservationIgnored private var settled: FilmAnswer?
    /// How long the reader took to know the film.
    @ObservationIgnored private var reading = Stopwatch()
    @ObservationIgnored private let patience: Duration
    @ObservationIgnored private var opened = Stopwatch()
    @ObservationIgnored private var skipped = Stopwatch()

    /// Without a reader every film goes to mpv.
    init(item: PlayerItem, pick: PlayerPick = .automatic, mpv: @escaping () -> PlayerBackend = { MPVBackend() },
         reader: (() -> FilmReader)? = nil, torrents: TorrentSource = TorrentEngine.shared, patience: Duration = .seconds(10),
         wishes: TrackWishes = TrackWishes()) {
        self.item = item
        self.wishes = wishes
        self.pick = pick
        makeMPV = mpv
        makeReader = reader
        self.torrents = torrents
        self.patience = patience
        film = item
        time = item.start
    }

    // MARK: Start and stop

    /// The app can be gone before the player is on screen, and then nobody says that it left.
    func start(outOfSight: Bool = Device.appIsAway) {
        guard system == nil else { return }
        system = SystemPlayback(model: self)
        readSettings()
        if isPreparing { goOn() } else {
            use(makeMPV())
            open()
        }
        if outOfSight { left() }
    }

    /// Opens the film and finds its player, without showing or playing any of it. `start()` goes on from there. Not for a
    /// torrent.
    /// - Parameter lightly: it may never be watched, so mpv doesn't open it at the same time, in case the film turns out to be for it.
    func prepare(lightly: Bool = false) {
        guard backend == nil, item.magnet == nil else { return }
        isPreparing = true
        isLight = lightly
        readSettings()
        use(makeMPV())
        open()
    }

    /// Not before the film is wanted, because it asks the system what the sound comes out of.
    private func readSettings() {
        guard !hasReadSettings else { return }
        hasReadSettings = true
        // Not before: SwiftUI makes players that nobody starts.
        wishes.tell(self) { [weak self] in self?.learned() }
        #if os(iOS)
        // Or what was read for this screen would have to be read again for the television.
        if let name = SystemPlayback.recentAirPlay { (airPlayName, choices.airPlays) = (name, true) }
        #endif
        readChoices()
    }

    private func readChoices() {
        soundOutput = .current
        choices.sound = SoundSettings.look(for: soundOutput)
        choices.keepsVoices = SoundSettings.keepsVoices
        choices.subtitleLook = SubtitleSettings.look(isAnime: isAnime)
        choices.picture = wishes.now.kept.picture ?? PictureLook()
    }

    /// While this one waited, the viewer moved the subtitles of the film before it, or changed something in Settings. mpv may have the film
    /// open with what counted then.
    private func readAgain() {
        let before = choices
        readChoices()
        guard let backend else { return }
        if choices.subtitleLook != before.subtitleLook { backend.setSubtitleLook(choices.subtitleLook) }
        if choices.sound != before.sound { backend.setSound(choices.sound) }
        if choices.keepsVoices != before.keepsVoices { backend.setKeepsVoices(choices.keepsVoices) }
        if choices.picture != before.picture { backend.setPicture(choices.picture) } else { backend.pictureSettingsChanged() }
    }

    private func goOn() {
        isPreparing = false
        readAgain()
        stayAwake()
        opened.start()
        if case .failed = phase { return open() }
        if let settled {
            self.settled = nil
            settle(settled)
        } else if reader == nil {
            backend?.waits = false
            listen()
        } else { giveWayLater() }
    }

    /// Closing it once more does nothing.
    func close() {
        noteLate(nil)
        if system != nil {
            noteBattery()
            Self.batteryUse.stop(at: Self.clock)
            tellBattery()
        }
        guard system != nil else {
            // It was only prepared.
            if backend != nil { use(nil) }
            if case .apple(let apple) = settled { apple.close() }
            settled = nil
            return
        }
        save()
        keepDelay()
        backOnline?.cancel()
        system?.stop()
        system = nil
        use(nil)
        if SmallWindow.isOurs { smallWindow = .ready }
        stopTorrent()
        Device.stayAwake(false)
        Device.finishesOpening(false)
    }

    /// Whoever asks for that wants to see the film, whatever stopped or paused it before.
    func retry() {
        choices.playing = true
        renew { [weak self] in self?.open() }
    }

    /// For this link only, and only until the player closes.
    func playFromUnknownServer() {
        choices.trustsServer = true
        open()
    }

    /// Opens the film again in the other player, unless it already has the right one.
    func setPick(_ value: PlayerPick) {
        guard value != pick else { return }
        pick = value
        if usesApple ? value == .apple : reader == nil && (value == .mpv || appleGaveUp) { return }
        playerIsChosen = false
        if reader == nil { use(makeMPV()) }
        open()
    }

    /// The source is shown with it from then on. The sound can start a moment after the picture.
    private func tellWhatIsInIt() {
        guard !hasTold else { return }
        hasTold = true
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(4))
            self?.refreshInfo()
            try? await Task.sleep(for: .milliseconds(200))
            // Services play a short notice in place of a film that they don't have yet.
            guard let self, system != nil, duration > 180, let file = OpenedFile(info?.rows ?? [], sounds: audio.map(\.sound)) else { return }
            onReport?(.learned(file))
        }
    }

    func refreshInfo() {
        backend?.requestInfo()
        if item.magnet != nil { Task { await refreshActivity() } }
    }

    @MainActor func refreshActivity() async {
        guard let magnet = item.magnet else { return }
        activity = await torrents.activity(of: magnet)
    }

    private func use(_ next: PlayerBackend?) {
        reader?.stop()
        reader = nil
        silence?.cancel()
        renewing?.cancel()
        (renewing, comesBackOnReturn) = (nil, false)
        relinking?.cancel()
        relinking = nil
        stopReaching()
        usesApple = false
        (appleHasShown, comebacks) = (false, 0)
        backend?.delegate = nil
        backend?.close()
        backend = next
        backend?.delegate = self
        backend?.wishes = wishes
        picture = backend?.view
        if !SmallWindow.isOurs { smallWindow = .unavailable }
        (onTelevision, isLanding) = (false, false)
        televisionWays = TelevisionWays()
        show(waiting: false)
        info = nil
        pictureState = .plain
        split = nil
    }

    /// Opens the film where it is now, with everything the viewer chose.
    private func open() {
        paused = !choices.playing
        renewing?.cancel()
        (renewing, renewsOnReturn, comesBackOnReturn) = (nil, false, false)
        stopReaching()
        phase = .opening
        onReport?(.paused(paused))
        (showing, isLanding) = (false, false)
        serverIsUnknown = false
        opened.start()
        skipped = Stopwatch()
        reader?.stop()
        reader = nil
        silence?.cancel()
        giving?.cancel()
        askedAgain = false
        linkAnswers = false
        if lentOver != nil { (lendsAgain, lentOver) = (true, nil) }
        missing = []
        movesLater = false
        if let magnet = item.magnet { return find(magnet) }
        film = item
        chooseOpener()
    }

    /// Reads the start of the film to choose its player, unless that is settled.
    private func chooseOpener() {
        guard !playerIsChosen, !appleGaveUp, pick != .mpv, canBeRead, let next = makeReader?() else {
            backend?.waits = isPreparing
            launch()
            return listen()
        }
        reader = next
        next.trusts = choices.trustsServer
        next.onSilence = { [weak self] in
            self?.relink()
            self?.askInternet { self?.waitForInternet() }
        }
        // Only Apple's player can send the picture to a television.
        let pick = pick == .automatic && choices.airPlays ? PlayerPick.apple : pick
        mpvIsReady = pick == .automatic && !(isPreparing && isLight)
        if mpvIsReady {
            backend?.waits = true
            launch()
        }
        reading.start()
        next.wish = FilmWish.now(choices, isAnime: isAnime)
        next.read(film, at: time, pick: pick) { [weak self] in self?.settle($0) }
        giveWayLater()
    }

    /// Nobody has to watch a ring for half a minute while there are other sources. One that has said anything keeps its time.
    private func giveWayLater() {
        giving?.cancel()
        guard !isPreparing, let reader else { return }
        giving = Task { @MainActor [weak self, patience] in
            try? await Task.sleep(for: patience)
            guard !Task.isCancelled, let self, self.reader === reader, !reader.hasAnswered, self.mayGiveWay else { return }
            self.giveWay()
        }
    }

    private var mayGiveWay: Bool { phase == .opening && !away && !isOffline && givesWay() }

    private func giveWay() {
        guard canAsk else { return giveWayNow() }
        askInternet(or: { [weak self] in if self?.mayGiveWay == true { self?.giveWayNow() } }) { [weak self] in self?.waitForInternet() }
    }

    private func giveWayNow() {
        PlayerLog.note("Nothing came from the link, so another source gets its turn")
        reader?.stop()
        reader = nil
        silence?.cancel()
        phase = .failed(PlaybackFailure.silent)
        onReport?(.failed)
    }

    private func settle(_ answer: FilmAnswer) {
        if isPreparing {
            reading.stop()
            settled = answer
            return
        }
        // mpv's connection is as old as the reader's first.
        let hangs = reader?.firstHangs == true && backend?.knowsTracks == false
        reading.stop()
        reader = nil
        read = if case .apple(let apple) = answer { apple.film } else { nil }
        let found = switch answer {
        case .apple: "for Apple’s player\(mustLend ? ", but a shader needs mpv" : "")"
        case .mpv: "for mpv"
        case .unknown: "couldn’t be read"
        case .silent: "didn’t answer"
        }
        PlayerLog.note("Read in \((reading.seconds ?? 0).formatted(.number.precision(.fractionLength(1)))) s with \(pick) chosen: \(found)")
        // A film that couldn't be read gets another look when the viewer tries again.
        switch answer {
        case .unknown, .silent: break
        case .apple, .mpv: playerIsChosen = true
        }
        (isLent, isLentForSound) = (false, false)
        if case .apple(let apple) = answer, !mustLend {
            use(apple)
            usesApple = true
            launch()
        } else {
            if case .apple(let apple) = answer {
                isLent = true
                apple.close()
            }
            backend?.waits = false
            // It was on its way to a television, where it would have been in sight.
            if away, smallWindow != .open, choices.playing {
                hold()
                playsOnReturn = true
            }
            if case .silent = answer, mayGiveWay { giveWay() } else if case .silent = answer { askAgain() } else {
                linkAnswers = true
                if !mpvIsReady || hangs { launch() }
                listen()
            }
            if choices.airPlays { tellAboutMirroring() }
        }
    }

    /// Whether mpv has to play a film that is Apple's, for what the viewer wants with it. On a television it can't.
    private var mustLend: Bool { !choices.airPlays && shadersNeedMPV }

    private var shadersNeedMPV: Bool { choices.picture.needsMPV(isAnime: isAnime, film: read) }

    private func lend(for reason: String) {
        isLent = true
        use(makeMPV())
        open()
        say(reason)
    }

    /// Reads the film again, so Apple's player gets it unless something still speaks against it.
    private func giveBack() {
        guard isLent, !appleGaveUp, pick != .mpv, makeReader != nil else { return }
        playerIsChosen = false
        use(makeMPV())
        open()
    }

    private func launch() {
        launchedAt = time
        backend?.open(film, at: time, with: choices)
    }

    // MARK: Silent links

    /// mpv doesn't say whether anything comes in until it knows the film. A link that takes long is asked once more, because
    /// some hang or take long the first time and answer at once the second time. After that the viewer hears about it, unless
    /// the link is known to answer: a slow one with its index at the end takes a while, and mpv itself notices when it stops.
    /// mpv needs about the same from it as the reader did, so it gets twice the time that took.
    private func listen() {
        silence?.cancel()
        guard phase == .opening, !isPreparing, !usesApple, reader == nil, item.magnet == nil, !film.url.isFileURL,
              !(askedAgain && linkAnswers) else { return }
        let read = Duration.seconds(reading.seconds ?? 0) * 2
        let wait = !linkAnswers ? patience * 2 : read > patience * 3 ? patience * 3 : read > patience / 2 ? read : patience / 2
        silence = Task { @MainActor [weak self, askedAgain] in
            try? await Task.sleep(for: wait)
            guard !Task.isCancelled, let self, !self.away, self.phase == .opening, !self.usesApple, self.reader == nil else { return }
            if self.backend?.knowsTracks == true { return }
            if !askedAgain { return self.askAgain() }
            // If it does come after all, it still plays.
            self.renewOrFail(PlaybackFailure.silent)
        }
    }

    private func askAgain() {
        askedAgain = true
        launch()
        listen()
    }

    /// Apple's player doesn't take a playlist from a server that can't prove who it is, so that is for mpv.
    private var canBeRead: Bool {
        guard let scheme = film.url.scheme?.lowercased() else { return false }
        return ["http", "https", "file", "rtmp", "rtmps", "rtsp", "rtsps"].contains(scheme)
            && !(choices.trustsServer && film.url.pathExtension.lowercased() == "m3u8")
    }

    // MARK: Links that run out

    /// So long after a new link, the next one gets a chance of its own.
    private static let renewalLasts = Duration.seconds(180)
    /// A server that goes quiet can do so again soon, and a new link costs nothing while the film stays open.
    private static let relinkLasts = Duration.seconds(45)

    /// The same file at an address of now. Not again soon after the last, because then the link isn't what is wrong.
    private func freshItem() async -> PlayerItem? {
        guard let onRenew, item.magnet == nil, !item.url.isFileURL, !isPreparing,
              renewed.map({ $0.duration(to: .now) > Self.renewalLasts }) ?? true else { return nil }
        renewed = .now
        let fresh = await onRenew()
        return fresh?.magnet == nil ? fresh : nil
    }

    /// The film's server has gone quiet while the film still plays, or stands still. Where the add-on knows the file at a new address,
    /// it goes on from there without being opened again.
    private func relink() {
        guard let onRenew, relinking == nil, !isPreparing, item.magnet == nil, !item.url.isFileURL,
              [renewed, relinked].allSatisfy({ $0.map { $0.duration(to: .now) > Self.relinkLasts } ?? true }) else { return }
        let old = item.url
        relinking = Task { @MainActor [weak self] in
            let fresh = await onRenew()
            guard let self, !Task.isCancelled else { return }
            self.relinking = nil
            // Without an answer the add-on is as far away as the server, as when the network is gone. Then it may be asked again soon.
            guard let fresh, fresh.magnet == nil, !fresh.url.isFileURL, self.item.url == old, let backend = self.backend else { return }
            self.relinked = .now
            (self.item.url, self.item.headers) = (fresh.url, fresh.headers)
            (self.film.url, self.film.headers) = (fresh.url, fresh.headers)
            // While it is read, the backend is mpv, which opens the new one if it gets the film.
            if let reader = self.reader { reader.renew(fresh) } else { backend.renew(fresh) }
        }
    }

    private func reopen(with fresh: PlayerItem) {
        // The headers belong to the server that the link leads to.
        (item.url, item.headers) = (fresh.url, fresh.headers)
        // It is the same film, which Apple's player has shown already. Reading it again could end with mpv, only because the server is slow.
        if usesApple, appleHasShown { return open() }
        // Apple's player also gives up on a film because its link is dead.
        (appleGaveUp, playerIsChosen) = (false, false)
        use(makeMPV())
        open()
    }

    private func renew(or giveUp: @escaping () -> Void) {
        // A second one would throw away the link that the first one brings.
        guard renewing == nil else { return }
        guard onRenew != nil, item.magnet == nil, !item.url.isFileURL else { return giveUp() }
        silence?.cancel()
        stopReaching()
        phase = .opening
        renewing = Task { @MainActor [weak self] in
            let fresh = await self?.freshItem()
            guard !Task.isCancelled, let self else { return }
            self.renewing = nil
            if let fresh { self.reopen(with: fresh) } else { giveUp() }
        }
    }

    // MARK: Without a connection

    /// It comes from the internet, and not from this device or the network at home.
    private var needsInternet: Bool { item.magnet == nil && Reach.isNeeded(for: film.url) }

    /// Nothing can come in, and that isn't the source's fault: the device has no network, or nothing gets through. What is here already plays on.
    var waitsForInternet: Bool { nothingComes || isOffline && needsInternet }

    /// A film that is paused stays paused.
    private func connectionChanged() {
        backOnline?.cancel()
        guard !isOffline, needsInternet, system != nil else { return }
        backOnline = Task { @MainActor [weak self] in
            // The system says so a little before anything can be reached.
            try? await Task.sleep(for: .seconds(1))
            guard !Task.isCancelled, let self, !self.isOffline else { return }
            if self.phase == .failed(PlaybackFailure.offline) {
                if self.away, self.smallWindow != .open, !self.onTelevision { self.renewsOnReturn = true } else { self.renew { [weak self] in self?.open() } }
            } else if self.phase == .ready, self.buffering, !self.paused, self.backend?.asksAgain != true, !self.away, !self.onTelevision,
                      SmallWindow.isOurs || self.smallWindow != .open {
                // To open it again would close the small window, leave the television, or throw away what is on its way.
                self.open()
            }
        }
    }

    /// A link that has played before gets another chance.
    private func renewOrFail(_ reason: String, unknownServer: Bool = false) {
        let reason = waitsForInternet && !unknownServer ? PlaybackFailure.offline : reason
        let fail = { [weak self] in
            guard let self else { return }
            self.stopReaching()
            self.serverIsUnknown = unknownServer
            self.phase = .failed(reason)
            self.askTorrent()
            self.onReport?(.failed)
            self.system?.update()
        }
        if waitsForInternet, !nothingComes { return fail() }
        guard hasPlayed, !unknownServer else {
            guard !unknownServer, canAsk else { return fail() }
            // Whoever hears of a failure takes the next source, and that would fail as well.
            silence?.cancel()
            return askInternet(or: fail) { [weak self] in self?.waitForInternet() }
        }
        // Nothing starts out of sight.
        guard !away || smallWindow == .open || onTelevision else {
            fail()
            renewsOnReturn = true
            return
        }
        renew { [weak self] in
            guard let self, self.canAsk else { return fail() }
            self.askInternet(or: fail) { [weak self] in self?.waitForInternet() }
        }
    }

    // MARK: With a network that lets nothing through

    private var canAsk: Bool { reaches != nil && needsInternet }

    private func stopReaching() {
        reaching?.cancel()
        reaching = nil
        if nothingComes { nothingComes = false }
    }

    /// - Parameters:
    ///   - otherwise: something does come in, so it is the source.
    ///   - isGone: nothing comes in.
    private func askInternet(or otherwise: (() -> Void)? = nil, isGone: @escaping () -> Void) {
        guard let reaches, canAsk, !isPreparing, !nothingComes else { return }
        // The device knows it already.
        if isOffline {
            if otherwise != nil { isGone() }
            return
        }
        // Whoever has something to do in both cases comes first. A silent link alone asks every few seconds, and it may just be slow.
        guard otherwise != nil || reaching == nil && reached.map({ $0.duration(to: .now) > .seconds(10) }) ?? true else { return }
        reaching?.cancel()
        reaching = Task { @MainActor [weak self] in
            let answers = await reaches()
            guard !Task.isCancelled, let self else { return }
            self.reaching = nil
            if answers { self.reached = .now }
            if answers { otherwise?() } else { isGone() }
        }
    }

    /// The film can't open or go on. Says why, and opens it where it was once something comes in again.
    private func waitForInternet() {
        guard let reaches else { return }
        PlayerLog.note("Nothing comes in from the internet, so the film waits")
        reader?.stop()
        reader = nil
        silence?.cancel()
        nothingComes = true
        phase = .failed(PlaybackFailure.noInternet)
        onReport?(.failed)
        system?.update()
        let since = ContinuousClock.now
        reaching = Task { @MainActor [weak self, pause = patience / 4] in
            while true {
                try? await Task.sleep(for: pause)
                guard !Task.isCancelled, let self else { return }
                // Nothing starts out of sight.
                if self.away { continue }
                let answers = await reaches()
                guard !Task.isCancelled, !self.away else {
                    if Task.isCancelled { return }
                    continue
                }
                guard answers else { continue }
                PlayerLog.note("Something comes in again after \(since.duration(to: .now).components.seconds) s")
                self.reaching = nil
                self.stopReaching()
                return self.renew { [weak self] in self?.open() }
            }
        }
    }

    /// Apple's player has shown this film before, so it isn't the film. In mpv there would be no grain, and no subtitles in the viewer's
    /// own place, until the end of it. So the film opens again where it is, with a new link if there is one, before mpv gets it.
    private func comeBack() {
        guard canAsk, !away else { return comeBackNow() }
        phase = .opening
        askInternet(or: { [weak self] in self?.comeBackNow() }) { [weak self] in self?.waitForInternet() }
    }

    private func comeBackNow() {
        guard appleHasShown else { return handOver() }
        // Nothing starts out of sight, and the link says nothing about the film. So it waits, and stays in Apple's player. On a television or
        // in the small window somebody still watches.
        guard !away || comebacks < 2 && (smallWindow == .open || onTelevision || choices.playing && mayBeOnTelevision) else {
            phase = .opening
            comesBackOnReturn = true
            // It stands still until then, and the app may be ended meanwhile. The account hears of the place when a film pauses.
            save()
            paused = true
            onReport?(.paused(true))
            system?.update()
            Device.finishesOpening(false)
            return
        }
        guard comebacks < 2 else { return handOver() }
        if away { Device.finishesOpening(true) }
        comebacks += 1
        silence?.cancel()
        phase = .opening
        renewing?.cancel()
        renewing = Task { @MainActor [weak self] in
            let fresh = await self?.freshItem()
            guard !Task.isCancelled, let self else { return }
            self.renewing = nil
            if let fresh { self.reopen(with: fresh) } else { self.open() }
        }
    }

    private func handOver() {
        appleGaveUp = true
        // The small window closes with Apple's player.
        if away { choices.playing = false }
        use(makeMPV())
        open()
        if choices.airPlays { tellAboutMirroring() } else if pick == .apple { say(tr("mpv has taken over, because Apple’s player couldn’t open it.")) }
    }

    // MARK: AirPlay

    /// The name of what the sound goes to, or nil when it stays here.
    func setAirPlay(_ name: String?) {
        let isAnother = name != airPlayName
        airPlayName = name
        guard choices.airPlays != (name != nil) else {
            // This one may take what the one before couldn't, or need less.
            guard name != nil, isAnother, usesApple else { return }
            movesLater = false
            backend?.changedTelevision()
            return goToTelevision()
        }
        choices.airPlays = name != nil
        movesLater = false
        backend?.setAirPlays(name != nil)
        if name != nil { goToTelevision() }
    }

    private func goToTelevision() {
        // Whenever the film opens next, it is read again for the player that can send it.
        let looksAgain = !usesApple && (pick == .automatic || isLent) && !appleGaveUp && makeReader != nil
        if looksAgain { playerIsChosen = false }
        // To open it again would close the small window, and out of sight nothing could start.
        guard phase == .opening || phase == .ready, finding == nil, !asleep, !(away && smallWindow == .open), let backend else {
            movesLater = true
            return
        }
        if usesApple {
            if backend.reachesTelevision { return }
            if backend.reopensForTelevision { open() } else { tellAboutMirroring() }
        } else if looksAgain {
            use(makeMPV())
            open()
        } else {
            tellAboutMirroring()
        }
    }

    /// Not if it turns out that only mpv plays it, or if only the sound can go there.
    private var mayBeOnTelevision: Bool { choices.airPlays && pick != .mpv && !appleGaveUp && makeReader != nil }

    /// The film is one that only mpv plays, or a television can't reach it.
    private func tellAboutMirroring() {
        guard let airPlayName, !PictureDisplay.hasTelevision, !Device.isMirrored else { return }
        say(tr("Only the sound can go to \(airPlayName). For the picture, use Screen Mirroring in Control Centre."))
    }

    private func moved(toTelevision there: Bool) {
        onTelevision = there
        if !there { televisionWays = TelevisionWays() }
        stayAwake()
        // Its button for the next episode follows.
        system?.update()
    }

    /// Why the film is on this screen again.
    private func tell(_ problem: TelevisionProblem) {
        toldLater = away ? problem : nil
        guard !away else { return }
        let name = airPlayName ?? tr("The television")
        switch problem {
        case .unreachable: say(tr("\(name) can’t reach this device, so the film stays here. Put both on the same Wi-Fi, not a guest network, and turn off any VPN."))
        case .refused: say(tr("\(name) can’t play this film, so it stays here. For the picture, use Screen Mirroring in Control Centre."))
        }
    }

    /// The viewer sees or hears nothing on the television, or wants everything there again.
    func tryTelevision(simpler: Bool) { backend?.tryTelevision(simpler: simpler) }

    private func say(_ text: String, button: String = tr("Undo"), undo: (() -> Void)? = nil) {
        (notice, saidAt) = (text, .now)
        (undoNotice, noticeButton, tellsOfMissing) = (undo, button, false)
        noticeEnd?.cancel()
        if !isCovered { endNoticeSoon() }
    }

    private func endNoticeSoon() {
        noticeEnd?.cancel()
        noticeEnd = Task { @MainActor [weak self, hasUndo = undoNotice != nil] in
            try? await Task.sleep(for: .seconds(hasUndo ? 10 : 6))
            if !Task.isCancelled { self?.endNotice() }
        }
    }

    /// Takes back what the notice tells of, or does what it offers.
    func undo() {
        let undo = undoNotice
        endNotice()
        undo?()
    }

    private func endNotice() {
        noticeEnd?.cancel()
        (notice, undoNotice, tellsOfMissing) = (nil, nil, false)
    }

    // MARK: Torrents

    private func find(_ magnet: Magnet) {
        asleep = false
        activity = nil
        buffering = false
        finding?.cancel()
        finding = Task { @MainActor in
            // The engine could otherwise hear about the stop last, and end this search too.
            await stopping?.value
            do {
                let torrent = try await torrents.open(magnet, for: id)
                guard !Task.isCancelled else { return }
                videos = torrent.videos
                item.magnet?.file = torrent.chosen?.index
                guard let video = torrent.chosen else {
                    choosesVideo = true
                    return
                }
                if !item.keepsTitle { item.title = video.title }
                onVideo?(video)
                film = item
                film.url = torrent.link(to: video)
                finding = nil
                chooseOpener()
            } catch {
                guard !Task.isCancelled else { return }
                finding = nil
                phase = .failed(error.localizedDescription)
                system?.update()
            }
        }
    }

    func choose(_ video: TorrentFile) {
        choosesVideo = false
        guard video.index != item.magnet?.file else { return }
        playerIsChosen = false
        appleGaveUp = false
        if usesApple { use(makeMPV()) } else { backend?.pause() }
        item.magnet?.file = video.index
        item.keepsTitle = false
        time = 0
        duration = 0
        buffered = 0
        lastSaved = -1
        cutAt = -1
        keepDelay()
        audio = []
        subtitles = []
        wantsAdded = nil
        chapters = []
        _ = fitter.shows(nil)
        (hasRecalledDelay, recalledDelay, saidSlowly) = (false, nil, false)
        choices = PlayerChoices(speed: choices.speed, volume: choices.volume, fills: choices.fills, subtitleLook: choices.subtitleLook,
                                picture: choices.picture, sound: choices.sound, keepsVoices: choices.keepsVoices, airPlays: choices.airPlays)
        open()
    }

    func left() {
        away = true
        // On a television it will be in sight, if it gets the time to start there.
        if phase == .opening, choices.playing, mayBeOnTelevision { return Device.finishesOpening(true) }
        // Nothing starts to play out of sight. A torrent stops, and opens again on return.
        if phase == .opening, item.magnet == nil, smallWindow != .open, choices.playing {
            hold()
            playsOnReturn = true
        }
        if phase == .opening || isIdle { sleep() }
    }

    func returned() {
        away = false
        Device.finishesOpening(false)
        if let problem = toldLater { tell(problem) }
        listen()
        if comesBackOnReturn {
            // What failed out of sight doesn't count, or mpv would get the film now.
            (comesBackOnReturn, comebacks) = (false, 0)
            playsAsBefore()
            return comeBack()
        }
        if renewsOnReturn, case .failed(let reason) = phase {
            renewsOnReturn = false
            playsAsBefore()
            return reason == PlaybackFailure.offline && !isOffline ? renew { [weak self] in self?.open() } : renewOrFail(reason)
        }
        if playsOnReturn { return resume() }
        if asleep { return wake() }
        if movesLater, phase == .ready { return goToTelevision() }
        guard item.magnet != nil else { return }
        Task { @MainActor in
            let answers = await torrents.answers()
            guard !answers, !away, finding == nil, backend != nil else { return }
            wake()
        }
    }

    /// It only stopped because the app was left, and opens again now.
    private func playsAsBefore() {
        if playsOnReturn { (choices.playing, playsOnReturn) = (true, false) }
    }

    private var isIdle: Bool {
        switch phase {
        case .ended, .failed: true
        case .opening, .ready: !choices.playing
        }
    }

    /// iOS cuts the connections of an app that it suspends, so a torrent that isn't playing stops before that.
    private func sleep() {
        guard item.magnet != nil, !asleep, smallWindow != .open else { return }
        asleep = true
        stopTorrent()
    }

    /// Opens the film again where it was. One that ended or failed waits for the viewer.
    private func wake() {
        asleep = true
        if phase == .opening || phase == .ready { open() }
    }

    private func stopTorrent() {
        guard item.magnet != nil else { return }
        reader?.stop()
        reader = nil
        finding?.cancel()
        finding = nil
        stopping = Task { [torrents, id] in await torrents.close(id) }
    }

    // MARK: What the viewer does

    func togglePlay() {
        if case .failed = phase {
            if !away { retry() }        // nothing starts out of sight
            return
        }
        paused || phase == .ended ? play() : pause()
    }

    func play() {
        system?.chosenByViewer()
        if phase == .ended {
            // Without a length it was a channel or the like, and only a new connection plays on.
            if duration <= 0 || movesLater {
                time = 0
                return retry()
            }
            seek(to: 0)
        }
        resume()
    }

    func pause() {
        system?.chosenByViewer()
        hold()
    }

    /// The same without counting as the viewer's own choice.
    func resume() {
        if paused { system?.activate() }
        choices.playing = true
        paused = false
        playsOnReturn = false
        if asleep {
            open()
            // Out of sight the system would let the app sleep before the torrent is back.
            if away, mayBeOnTelevision { Device.finishesOpening(true) }
        } else if finding == nil { backend?.play() }
    }

    func hold() {
        choices.playing = false
        paused = true
        playsOnReturn = false
        backend?.pause()
    }

    /// One picture on, or back with -1. The film stays paused there.
    func step(_ way: Int) {
        guard phase == .ready || phase == .ended && way < 0 && !movesLater, !asleep else { return }
        if phase == .ended { phase = .ready }
        if !paused { pause() }
        backend?.step(way)
    }

    /// Hands out a file in the format that the viewer chose, or nothing if this film has no picture to give.
    func takePicture(_ done: @escaping (URL?) -> Void) {
        guard phase == .ready || phase == .ended, let backend else { return done(nil) }
        let folder = FileManager.default.temporaryDirectory.appending(path: "Pictures of films", directoryHint: .isDirectory)
        // The one before has gone wherever it was sent.
        try? FileManager.default.removeItem(at: folder)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appending(path: Self.pictureName(item.title, at: time))
        backend.takePicture(to: file) { isThere in done(isThere ? file : nil) }
    }

    /// "Dune, 1.02.03.25.png". With the hundredths, because two pictures beside each other shall not have the same name.
    static func pictureName(_ title: String, at time: TimeInterval, as format: PictureFormat = .chosen) -> String {
        let name = title.components(separatedBy: CharacterSet(charactersIn: "/\\:?%*|\"<>").union(.controlCharacters)).joined(separator: " ")
        let hundredths = Int((max(0, time) * 100).rounded(.down)) % 100
        return "\(name.prefix(80).trimmingCharacters(in: .whitespaces)), \(Clock.text(time).replacingOccurrences(of: ":", with: ".")).\(hundredths < 10 ? "0" : "")\(hundredths).\(format.ending)"
    }

    /// What came isn't the film.
    func refuse(_ why: String) {
        hold()
        phase = .failed(why)
        system?.update()
    }

    /// The sound goes to other headphones or speakers.
    func soundMoved() {
        lookAtOutput()
        backend?.soundMoved()
    }

    /// Every output keeps its own settings, so headphones don't change the speakers.
    func lookAtOutput() {
        let next = SoundOutput.current
        guard next != soundOutput else { return }
        soundOutput = next
        choices.sound = SoundSettings.look(for: next)
        backend?.setSound(choices.sound)
    }

    func setSound(_ look: SoundLook) {
        choices.sound = look
        SoundSettings.keep(look, for: soundOutput)
        // What was set before the film began doesn't take it from Apple's player. What is set now has to be heard.
        if usesApple, phase == .ready, backend?.canPlay(look) == false, !choices.airPlays {
            isLentForSound = true
            return lend(for: tr("mpv has taken over, because Apple’s player can’t do that with this sound."))
        }
        backend?.setSound(look)
        if isLentForSound, !look.changesSound, !shadersNeedMPV { giveBack() }
    }

    // MARK: Picture

    func setPicture(_ look: PictureLook) {
        let wasNeeded = isLent && shadersNeedMPV, lifted = lift != .off
        choices.picture = look
        wishes.keepSoon(picture: look)
        if !usesApple, !lifted, lift != .off, movesForHDR() { return }
        if usesApple, mustLend { return lend(for: Self.mpvForShaders) }
        backend?.setPicture(look)
        if wasNeeded, !shadersNeedMPV, !isLentForSound { giveBack() }
    }

    func changePicture(_ change: (inout PictureLook) -> Void) {
        var look = choices.picture
        change(&look)
        setPicture(look)
    }

    /// Shows the film in another way without keeping that, or as it was chosen again with `nil`.
    func tryPicture(_ look: PictureLook?) { backend?.setPicture(look ?? choices.picture) }

    /// As far as `refreshInfo()` has found out.
    var isIn4K: Bool { FilmLabels.all(info?.rows ?? []).contains { $0.text == "4K" || $0.text == "8K" } }

    private static let mpvForShaders = tr("mpv has taken over, because one of your shaders only works there.")

    /// Only Apple's player shows ordinary films in HDR. One that mpv plays for no other reason is read again and opens there, if it can.
    private func movesForHDR() -> Bool {
        guard phase == .ready, pick == .automatic, !isLent, !appleGaveUp, !shadersNeedMPV, makeReader != nil, !asleep else { return false }
        playerIsChosen = false
        use(makeMPV())
        open()
        return true
    }

    /// What this film gets, if it is an ordinary one.
    var lift: HDRLift {
        guard canLift else { return .off }
        return choices.picture.lifted(savesPower: ProcessInfo.processInfo.isLowPowerModeEnabled)
    }

    /// How far it goes then.
    var glow: HDRGlow { choices.picture.glow ?? PictureSettings.glow }

    /// Whether there is something to choose: an ordinary film, on a screen that can do more.
    var canLift: Bool { !isHDR && pictureState != .leftAlone(hdr: true) && screenShowsHDR() }

    /// Whether the contrast can be chosen: an ordinary film in Apple's player. The way of releases brings its own.
    var hasRooms: Bool { !isHDR && usesApple && !isTurned && lift != .release }

    /// Whether grain can be added. What is drawn never had any.
    var hasGrain: Bool { !isHDR && usesApple && !isTurned && !isAnime && wishes.now.isDrawn != true }

    /// The choice for this title becomes the one for all ordinary films.
    /// - Returns: what to say about it, in the panel where it was pressed.
    func useLiftForAll() -> String {
        var look = choices.picture
        PictureSettings.lift = look.lift ?? PictureSettings.lift
        look.lift = nil
        setPicture(look)
        return PictureSettings.lift == .off ? tr("Ordinary films show without HDR now.") : tr("Every ordinary film shows in HDR now.")
    }

    /// How far this title goes in HDR counts for all ordinary films.
    func useGlowForAll() -> String {
        var look = choices.picture
        PictureSettings.glow = look.glow ?? PictureSettings.glow
        look.glow = nil
        setPicture(look)
        return PictureSettings.glow.isPlain ? tr("HDR is as bright as PPlay makes it now, for every film.") : tr("Every ordinary film goes that far in HDR now.")
    }

    /// What kind of film it is, which nobody knew when it opened.
    private func learned() {
        reader?.wish = FilmWish.now(choices, isAnime: isAnime)
        if usesApple { backend?.pictureSettingsChanged() }
        // One of the viewer's shaders kept it in mpv, and PPlay's network for anime goes before that.
        if !usesApple, playerIsChosen, choices.picture.needsMPV(isAnime: false), !shadersNeedMPV, pick == .automatic || isLent, !isLentForSound, !appleGaveUp, makeReader != nil, !asleep {
            playerIsChosen = false
            use(makeMPV())
            open()
        }
        guard hasReadSettings else { return }
        let look = SubtitleSettings.look(isAnime: isAnime)
        guard look != choices.subtitleLook else { return }
        choices.subtitleLook = look
        backend?.setSubtitleLook(look)
    }

    var isAnime: Bool { wishes.now.isAnime == true }

    /// Whether the look of subtitles counts for anime alone here.
    var hasAnimeSubtitles: Bool { isAnime && SubtitleSettings.animeDiffers() }

    func showOriginal(_ on: Bool) { backend?.showOriginal(on) }

    /// The film without its shaders, for three seconds.
    func showOriginalBriefly() {
        briefly?.cancel()
        showOriginal(true)
        briefly = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(3))
            if !Task.isCancelled { self?.showOriginal(false) }
        }
    }

    var canSplit: Bool { backend?.canSplit ?? false }

    /// Shows the film as it was made left of that part of the view, or ends that with `nil`.
    func setSplit(_ place: Double?) {
        split = place.map { min(0.98, max(0.02, $0)) }
        backend?.setSplit(split)
    }

    /// Ask now and then, because nothing says when it changes.
    var pictureLoad: PictureLoad? { backend?.pictureLoad }
    var held: String? { backend?.held }

    /// Which panel lies over the film from now on, or none. A notice counts from when it can be seen, and the log can say where pictures came late.
    func laidOver(_ panel: String?) {
        noteLate(panel.map { "under \($0)" } ?? "without a panel")
        let wasCovered = isCovered
        isCovered = panel != nil
        guard wasCovered, !isCovered, notice != nil else { return }
        // Much later it may no longer be true.
        if saidAt.duration(to: .now) < .seconds(20) { endNoticeSoon() } else { endNotice() }
    }

    private func noteLate(_ next: String?) {
        if let words = latePictures.begins(next, pictureLoad) { PlayerLog.note(words) }
    }

    /// What is done to the picture in a word or two, and how that goes. `nil` for nothing.
    var pictureName: String? {
        if let name = pictureNow.short(isAnime: isAnime) { return name }
        let look = choices.picture
        if usesApple, lift != .off { return "HDR" }
        return look.colours.arePlain ? look.reducesNoise ? tr("Less noise") : look.shape == .own ? nil : look.shape.name : tr("Colours")
    }

    /// What the button for the picture says.
    var pictureWords: String { pictureName ?? PlayerWords.picture(choices.picture) }

    var isHDR: Bool { backend?.film?.isHDR ?? false }
    var isDolbyVision: Bool { (backend?.film?.dolbyProfile ?? 0) > 0 }

    /// Stored on its side, so Apple's own picture shows and nothing that has to be drawn is offered.
    var isTurned: Bool { backend?.film?.isTurned ?? false }

    /// Whether this film can get pictures between its own, in the player that has it.
    var canSmoothMotion: Bool {
        guard usesApple, let film = backend?.film else { return true }
        return !film.isHDR && !film.isTurned && SMPVFrameStage.can(Shaders.betweenPictures, width: Int32(film.width), height: Int32(film.height), bits: Int32(film.bits))
    }

    /// Whether PPlay's network for anime can enlarge this film. A cartoon only gets it if the viewer wants that.
    var canUpscaleAnime: Bool { usesApple && choices.picture.offersUpscaling(wishes.now) && backend?.film.map(Shaders.canUpscaleAnime) == true }
    /// Whether it does that now. It doesn't where a film is shown at almost its own size, or where the device has no time for it.
    var upscalesAnime: Bool { canUpscaleAnime && backend?.upscalesAnime == true }
    /// Whether "Smoother motion" gives way, to that or because it is too much by itself. Nobody is told when that changes.
    var leavesOutBetweens: Bool { backend?.leavesOutBetweens == true }
    /// What is done to the picture, without what has given way since that was said.
    var pictureNow: PictureState { leavesOutBetweens ? pictureState.leavingOutBetweens : pictureState }

    /// For anime that counts for all of it, for a cartoon for this one.
    func setUpscaling(_ on: Bool) {
        var look = choices.picture
        if isAnime { UserDefaults.standard.set(on, forKey: PictureSettings.Key.anime) }
        look.upscales = isAnime || !on ? nil : true
        // Without that, only the switch itself said that it is drawn, and would be gone.
        if !on, !look.offersUpscaling(wishes.now) { look.upscales = false }
        if look != choices.picture { setPicture(look) } else { pictureSettingsChanged() }
    }

    /// The preset or the shaders of this film become the usual ones.
    func usePictureForAll() -> String? {
        var look = choices.picture
        guard let preset = look.preset else { return nil }
        if preset == .own { PictureSettings.shaders = look.shaders ?? PictureSettings.shaders }
        UserDefaults.standard.set(preset.rawValue, forKey: PictureSettings.Key.preset)
        (look.preset, look.shaders) = (nil, nil)
        setPicture(look)
        return preset == .own ? tr("Every film gets these shaders now.") : tr("Every film starts with \(preset.name) now.")
    }

    /// All of the shaders although the film may stutter, or lighter ones again when it is too much.
    func easeOff(_ on: Bool) {
        PictureSettings.easesOff = on
        pictureSettingsChanged()
    }

    /// Something on the Picture page of Settings, which can also be changed in the player.
    func pictureSettingsChanged() {
        if usesApple, mustLend { return lend(for: Self.mpvForShaders) }
        backend?.pictureSettingsChanged()
    }

    /// iOS started its sound and video afresh, and what the players had there is gone.
    func mediaRestarted() {
        guard phase == .opening || phase == .ready, finding == nil, !asleep else { return }
        playerIsChosen = false
        appleGaveUp = false
        if away, choices.playing { hold() }
        use(makeMPV())
        open()
    }

    func skip(_ seconds: TimeInterval) {
        onSkip?(seconds)
        seek(to: time + seconds, isSkip: true)
    }

    /// A long drag doesn't need the exact frame, and the nearest keyframe is there much sooner.
    /// - Parameter isPicked: the place was chosen by its picture.
    func drag(to target: TimeInterval, isPicked: Bool = false) {
        seek(to: target, exact: isPicked || Dragging.needsExactPlace(duration: duration, way: target - time))
    }

    /// Also while a film that is known opens again, such as after a broken connection.
    var takesSkips: Bool { phase == .ready || phase == .ended || phase == .opening && duration > 0 }

    func seek(to target: TimeInterval, exact: Bool = true, isSkip: Bool = false) {
        guard takesSkips else { return }
        let place = max(0, duration > 0 ? min(target, duration) : target)
        if phase == .opening {
            // The player goes there once it can, if it isn't opened there to begin with.
            (time, movedSince) = (place, true)
            return tellPlace()
        }
        time = place
        seekingUntil = Date().addingTimeInterval(1)
        landsNearby = !exact
        if asleep || phase == .ended && movesLater {
            open()
            return tellPlace()
        }
        if phase == .ended { phase = .ready }
        skipped.start()
        isLanding = true
        if isSkip { backend?.skip(to: place) } else { backend?.seek(to: place, exact: exact) }
        system?.update()
        // Last, because whoever hears of it can move the film once more.
        tellPlace()
    }

    /// Another source, or the next evening, goes on from where the viewer went, also if the film never gets there.
    private func tellPlace() {
        if duration > 0 { onReport?(.moved(to: time, of: duration)) }
    }

    func setSpeed(_ value: Double) {
        choices.speed = value
        backend?.setSpeed(value)
        system?.update()
    }

    func setKeepsVoices(_ on: Bool) {
        choices.keepsVoices = on
        SoundSettings.keepsVoices = on
        backend?.setKeepsVoices(on)
    }

    func setVolume(_ value: Double) {
        choices.volume = min(1, max(0, value))
        backend?.setVolume(choices.volume)
    }

    /// For as long as this film is open.
    func setRepeats(_ on: Bool) { repeats = on }

    private func playAgain() {
        guard repeats else { return }
        seek(to: 0)
        resume()
    }

    /// For a film that lies on its side, or for someone who does.
    func turnPicture() { turnPicture(to: turns + 1) }
    func turnPicture(to turns: Int) { self.turns = turns % 4 }

    /// Quieter for a moment, whatever the volume is. 1 is as usual.
    func fade(to part: Double) { backend?.fade(to: part) }

    func setFills(_ on: Bool) {
        choices.fills = on
        backend?.setFills(on)
    }

    /// The viewer chose it, so the title stays with it.
    func selectAudio(_ id: Int) {
        choices.audio = id
        if let track = audio.first(where: { $0.id == id }) { wishes.keep(sound: Self.label(of: track, in: audio)) }
        backend?.selectAudio(id)
    }

    /// In words that find it in the next episode, too.
    private static func label(of track: PlayerTrack, in all: [PlayerTrack]) -> TrackLabel {
        track.label.chosen(at: all.firstIndex { $0.id == track.id } ?? 0, in: all.map(\.label))
    }

    /// The same for subtitles. 0 turns them off.
    func selectSubtitles(_ id: Int) {
        wantsAdded = nil
        choices.subtitles = id
        if id == 0 { choices.secondSubtitles = 0 }
        (lentOver, lendsAgain) = (nil, false)
        if id == 0 { wishes.keep(subtitles: nil) } else if let track = subtitles.first(where: { $0.id == id }) {
            var label = Self.label(of: track, in: subtitles)
            if label.addon == OnlineSubtitle.site { label.address = file(of: track)?.url.absoluteString }
            wishes.keep(subtitles: label)
        }
        backend?.selectSubtitles(id)
    }

    /// Add-ons found these. The first that fits is shown if the film has none that the viewer can read, or if they chose such ones in
    /// an episode before.
    func offer(_ found: [PlayerItem.Subtitle]) {
        var known = Set((item.subtitles + choices.addedSubtitles).map(\.url))
        let new = found.filter { known.insert($0.url).inserted }
        guard !new.isEmpty else { return }
        choices.addedSubtitles += new
        hasNewSubtitles = true
        backend?.addSubtitles(new)
    }

    /// Call it when the player has told of its tracks.
    private func lookAtNewSubtitles() {
        guard hasNewSubtitles, phase == .ready, !subtitles.isEmpty else { return }
        hasNewSubtitles = false
        let shown = subtitles.first(where: \.selected), there = subtitles.filter { !missing.contains($0.id) }
        let wish = wishes.now
        guard choices.subtitles == nil, lentOver == nil, let place = wish.subtitles(among: there.map(\.label), heard: heard), there[place].id != shown?.id,
              shown.map({ $0.label.kind == .signs || wish.isChoice(there[place].label, over: $0.label) }) ?? true else { return }
        let kept = wish.kept.subtitles
        backend?.selectSubtitles((kept == nil || kept?.addon == OnlineSubtitle.site ? closest(to: there[place]) : there[place]).id)
    }

    // MARK: Subtitles that nobody asked for

    /// Whether to ask the internet: the film has none in the viewer's language, or they picked some from there before.
    var seeksSubtitles: Bool {
        guard phase == .ready, choices.subtitles == nil else { return false }
        let wish = wishes.now
        guard let language = wish.reads(heard: heard) else { return false }
        if wish.kept.subtitles?.addon == OnlineSubtitle.site { return true }
        return wish.findsMissing && !subtitles.contains { !$0.label.isAdded && $0.label.language == language && $0.label.hasDialogue }
    }

    /// What the internet has for this film.
    func knows(_ found: [SubtitleSearch.Found]) {
        (online, matches) = (found, Dictionary(found.map { ($0.id, $0.match) }) { first, _ in first })
        useOnline()
    }

    /// Call it when the player has told of its tracks, too. Nothing changes that the viewer chose, or that they have begun to read.
    private func useOnline() {
        guard !online.isEmpty, phase == .ready, choices.subtitles == nil, lentOver == nil else { return }
        let wish = wishes.now, kept = wish.kept.subtitles
        guard let language = wish.reads(heard: heard) else { return }
        if let kept, kept.addon == OnlineSubtitle.site {
            return offer(SubtitleSearch.best(of: online, in: language, variant: kept.variant, forDeaf: kept.kind == .deaf, address: kept.address))
        }
        guard kept == nil, wish.findsMissing else { return }
        guard subtitles.contains(where: { $0.label.language == language && $0.label.hasDialogue }) else {
            return offer(SubtitleSearch.best(of: online, in: language, variant: wish.subtitleVariant, forDeaf: wish.wantsSounds))
        }
        guard abs(time - readyAt) < 8, let shown = subtitles.first(where: \.selected), shown.label.addon != nil else { return }
        let best = closest(to: shown)
        if best.id != shown.id { backend?.selectSubtitles(best.id) }
    }

    /// Of files that say the same about themselves, the one that was made for this copy of the film, as far as anyone knows. What was picked
    /// for this film before goes first.
    private func closest(to track: PlayerTrack) -> PlayerTrack {
        guard track.label.addon != nil, !matches.isEmpty else { return track }
        let files = files, first = subtitles.count - files.count, address = wishes.now.kept.subtitles?.address
        func rank(_ one: PlayerTrack) -> Int {
            guard files.indices.contains(one.id - first - 1) else { return 0 }
            let url = files[one.id - first - 1].url
            return url.absoluteString == address ? 100 : (matches[url] ?? .unknown).rawValue
        }
        var best = track, most = max(rank(track), SubtitleMatch.unknown.rawValue)
        for one in subtitles where one.label.addon != nil && !missing.contains(one.id) && one.label.language == track.label.language
            && one.label.kind == track.label.kind && one.label.variant == track.label.variant {
            let rank = rank(one)
            if rank > most { (best, most) = (one, rank) }
        }
        return best
    }

    /// The film speaks a language that the viewer most likely doesn't know, and has nothing for them to read. Said once.
    /// - Parameter others: opens the list of what the internet has.
    func tellOfMissingSubtitles(others: @escaping () -> Void) {
        let wish = wishes.now, heard = heard
        guard !hasToldOfMissing, phase == .ready, showing, !subtitles.contains(where: \.selected), choices.audio == nil, choices.subtitles == nil,
              wish.kept.sound == nil, wish.reads(heard: heard) != nil, !heard.isEmpty, heard != wish.sound, heard != wish.subtitles,
              let language = Spoken.name(wish.subtitles) else { return }
        hasToldOfMissing = true
        let words = tr("No subtitles in \(language) for this film.")
        if let place = wish.dub(among: audio.map(\.label)), let name = Spoken.name(audio[place].label.language, variant: audio[place].label.variant) {
            let id = audio[place].id
            // For this film only: with subtitles they would rather hear the original.
            say(words, button: tr("Play in \(name)")) { [weak self] in
                self?.choices.audio = id
                self?.backend?.selectAudio(id)
            }
        } else {
            say(words, button: tr("Look for others"), undo: others)
        }
        tellsOfMissing = true
    }

    /// Add-ons list files that are gone. Another in the same language takes the place of one, and the viewer only hears of it if they
    /// had picked that one, or if there is no other.
    private func replaceMissing(_ id: Int, second: Bool) {
        if second {
            missing.insert(id)
            // Its line stands for a language and not for a file, so another does as well.
            if !hasReplacedSecond, let lost = subtitles.first(where: { $0.id == id })?.label, lost.addon != nil,
               let next = subtitles.first(where: { $0.label.addon != nil && !$0.selected && !missing.contains($0.id) && $0.label.language == lost.language && $0.label.hasDialogue }) {
                (hasReplacedSecond, choices.secondSubtitles) = (true, next.id)
                backend?.selectSecondSubtitles(next.id)
                return
            }
            choices.secondSubtitles = 0
            backend?.selectSecondSubtitles(0)
            return say(tr("The second subtitles can’t be loaded."))
        }
        missing.insert(id)
        let lost = subtitles.first { $0.id == id }?.label ?? TrackLabel(), isPicked = choices.subtitles == id
        // If three are missing, their server is probably down.
        let others = missing.count < 3 ? subtitles.filter { !missing.contains($0.id) && lost.fit($0.label) > 0 } : []
        guard let best = others.map({ lost.fit($0.label) }).max(), let next = others.first(where: { lost.fit($0.label) == best }).map(closest) else {
            backend?.selectSubtitles(lentOver.flatMap { missing.contains($0) ? nil : $0 } ?? 0)
            lentOver = nil
            return say(tr("The subtitles can’t be loaded."))
        }
        if isPicked { choices.subtitles = next.id }
        backend?.selectSubtitles(next.id)
        if isPicked { say(tr("Those subtitles can’t be loaded, so these are others in the same language.")) }
    }

    /// The language of the sound that plays.
    var heard: String { audio.first(where: \.selected)?.label.language ?? "" }

    /// The best ones in the viewer's language, or in that of the sound. The film's own that name none are most likely theirs, too.
    var readableSubtitles: PlayerTrack? {
        wishes.now.help(among: subtitles.map(\.label), heard: heard).map { subtitles[$0] }
            ?? subtitles.first { $0.label.language.isEmpty && $0.label.hasDialogue && !$0.label.isAdded }
    }

    /// Subtitles for someone who missed a line or has the sound off. They don't count as a choice.
    /// - Returns: false if there are some already, or none that they can read.
    @discardableResult func lendSubtitles() -> Bool {
        if phase == .ready { lendsAgain = false }
        if lentOver != nil { return true }
        let shown = subtitles.first(where: \.selected)
        guard phase == .ready, shown?.label.hasDialogue != true, let place = wishes.now.help(among: subtitles.map(\.label), heard: heard) else { return false }
        lentOver = shown?.id ?? 0
        backend?.selectSubtitles(subtitles[place].id)
        return true
    }

    /// Goes back to what was there before.
    func takeSubtitlesBack() {
        lendsAgain = false
        guard let lentOver else { return }
        self.lentOver = nil
        backend?.selectSubtitles(lentOver)
    }

    /// The same for every film, or for all anime.
    func setSubtitleLook(_ look: SubtitleLook) {
        choices.subtitleLook = look
        SubtitleSettings.keep(look, isAnime: isAnime)
        backend?.setSubtitleLook(look)
    }

    /// The controls came or went, and lines that nobody can read help nobody.
    func setCovered(_ part: Int) {
        guard part != choices.covered else { return }
        choices.covered = part
        backend?.setCovered(part)
    }

    /// Below the others, as a second language. 0 for none.
    func selectSecondSubtitles(_ id: Int) {
        choices.secondSubtitles = id
        hasReplacedSecond = false
        wishes.keep(second: subtitles.first { $0.id == id }.map { Self.label(of: $0, in: subtitles) })
        backend?.selectSecondSubtitles(id)
    }

    /// The film's own lines come and go, so one of ours takes their place meanwhile.
    func moveSubtitles(_ on: Bool) {
        guard on != movesSubtitles else { return }
        movesSubtitles = on
        backend?.hideSubtitles(on || coversSubtitles)
    }

    /// Something that the film shows through lies over them, and nobody could read either.
    func coverSubtitles(_ on: Bool) {
        guard on != coversSubtitles else { return }
        coversSubtitles = on
        backend?.hideSubtitles(on || movesSubtitles)
    }

    func setSubtitleDelay(_ value: Double) {
        stopFittingSubtitles()
        move(to: SubtitleTiming(delay: value, rate: choices.subtitleRate))
        (hasRecalledDelay, recalledDelay) = (true, nil)
        keepingDelay?.cancel()
        keepingDelay = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(800))
            if !Task.isCancelled { self?.keepDelay() }
        }
    }

    private func keepDelay() {
        guard keepingDelay != nil else { return }
        keepingDelay = nil
        // A file for another frame rate is like no other.
        guard choices.subtitleRate == 1 else { return }
        if let shown = subtitles.first(where: \.selected) { wishes.keep(delay: choices.subtitleDelay, for: shown.label) }
    }

    /// The viewer moved the same subtitles in the episode before.
    private func recallDelay() {
        guard let shown = subtitles.first(where: \.selected) else { return }
        if let recalledDelay, !recalledDelay.fits(shown.label) {
            self.recalledDelay = nil
            return move(to: SubtitleTiming())
        }
        guard !hasRecalledDelay, choices.subtitleTiming == SubtitleTiming() else { return }
        guard let kept = wishes.now.kept.delay, kept.fits(shown.label) else { return }
        (hasRecalledDelay, recalledDelay) = (true, kept)
        move(to: SubtitleTiming(delay: kept.seconds))
    }

    /// The file whose timing can be found out.
    private var fileToFit: PlayerItem.Subtitle? {
        guard phase == .ready, let shown = subtitles.first(where: \.selected), shown.label.isAdded, shown.kind != .pictures else { return nil }
        return file(of: shown)
    }

    private var files: [PlayerItem.Subtitle] { item.subtitles + choices.addedSubtitles }

    /// Of what add-ons found, one for each language that isn't in the film and isn't shown already, for a second language below the first.
    var secondFromAddons: [PlayerTrack] {
        let own = Set(subtitles.filter { $0.label.addon == nil && $0.label.hasDialogue || $0.selected }.map(\.label.language))
        let there = subtitles.filter { $0.label.addon != nil && !$0.selected && ($0.isSecond || !own.contains($0.label.language) && !missing.contains($0.id)) }
        return Dictionary(grouping: there, by: \.label.language).values.compactMap { all in
            all.first(where: \.isSecond) ?? (all.first { $0.label.kind == .dialogue } ?? all.first).map(closest)
        }
    }

    /// Where a track that isn't in the film came from. `nil` for the film's own.
    func file(of track: PlayerTrack) -> PlayerItem.Subtitle? {
        let files = files, place = track.id - (subtitles.count - files.count) - 1
        return files.indices.contains(place) ? files[place] : nil
    }

    /// Whether there is something to compare the shown file with: the film's own subtitles, or its sound.
    var canFitSubtitles: Bool { fileToFit != nil && (backend?.canHear == true || subtitlesToFit != nil) }

    /// The film's own subtitles to compare a file with. In the file's language the lines are the most alike.
    var subtitlesToFit: (file: PlayerItem.Subtitle, own: PlayerTrack)? {
        guard let file = fileToFit, let shown = subtitles.first(where: \.selected) else { return nil }
        let possible = subtitles.filter { !$0.label.isAdded && $0.label.hasDialogue && backend?.canLearnLines(of: $0.id) == true }
        func fits(_ track: PlayerTrack) -> Int {
            (track.label.language == shown.label.language ? 4 : track.label.language == heard ? 2 : 0) + (track.kind == .pictures ? 0 : 1)
        }
        guard let own = possible.max(by: { fits($0) < fits($1) }) else { return nil }
        return (file, own)
    }

    /// Call it when the player has told of its tracks. Other subtitles start where their file says.
    private func fitSubtitles() {
        guard phase == .ready else { return }
        recallDelay()
        let before = fitter.moved, file = fileToFit
        guard fitter.shows(file?.url) else { return }
        stopLearning()
        if before != nil { move(to: SubtitleTiming()) }
        // Never against what the viewer set.
        guard file != nil, SubtitleSettings.fitThemselves(), choices.subtitleTiming == SubtitleTiming() else { return }
        fitSubtitles(asked: false)
    }

    /// Finds out while the film plays, and moves the file.
    func fitSubtitles(asked: Bool) {
        guard let file = fileToFit, let backend else { return }
        // Unasked only where it costs nothing.
        var own = asked || backend.knowsLinesAhead ? subtitlesToFit?.own.id : nil
        guard own != nil || backend.canHear else { return }
        var plan = SubtitleFitter.Plan()
        if asked { (plan.patience, plan.stays) = (300, backend.knowsLinesAhead || SubtitleSettings.fitThemselves() && backend.canHear) }
        if own != nil, !backend.knowsLinesAhead { plan.pause = 0.25 }
        fitter.look(at: file.url, plan: plan) { [weak self, weak backend] tell in
            guard let self else { return tell(SubtitleFit.Clues()) }
            // Another player may count them otherwise, or not know them ahead.
            self.learn(self.backend === backend ? own : nil, tell)
        } current: { [weak self] in
            self?.choices.subtitleTiming ?? SubtitleTiming()
        } placed: { [weak self] places in
            self?.backend?.setSubtitlePlaces(places)
        } done: { [weak self] answer in
            guard let self else { return }
            // mpv follows them in the place of the second language, which is free again from here on.
            if self.backend?.knowsLinesAhead == false {
                own = nil
                self.backend?.stopLearningLines()
            }
            self.use(answer, asked: asked)
        }
    }

    /// Everything that the player can tell about the film by now.
    private func learn(_ own: Int?, _ tell: @escaping (SubtitleFit.Clues) -> Void) {
        guard let backend else { return tell(SubtitleFit.Clues()) }
        let now = time
        func listen(_ lines: [Double]) {
            guard backend.canHear else { return tell(SubtitleFit.Clues(lines: lines, now: now)) }
            backend.learnSound { tell(SubtitleFit.Clues(lines: lines, heard: $0, now: now)) }
        }
        if let own { backend.learnLines(of: own, listen) } else { listen([]) }
    }

    private func use(_ answer: SubtitleFit.Answer?, asked: Bool) {
        guard let answer else {
            guard asked else { return }
            return say(fitter.state == .unreadable ? tr("The subtitle file can’t be read for this.") : tr("Too little was alike, so the subtitles stay where they are."))
        }
        let before = choices.subtitleTiming, step = answer.timing.place(of: before.moment(at: time)) - time
        guard before.distance(to: answer.timing, at: time) > answer.tolerance else { return say(tr("The subtitles fit the film already.")) }
        move(to: answer.timing)
        // One that follows the film from there on needn't be mentioned each time.
        guard asked || abs(step) >= 1 || before == SubtitleTiming() else { return }
        let seconds = abs(step).formatted(.number.precision(.fractionLength(1)))
        say(step < 0 ? tr("Subtitles moved \(seconds) s earlier to fit the film.") : tr("Subtitles moved \(seconds) s later to fit the film."), undo: { [weak self] in self?.putSubtitlesBack() })
    }

    /// As their file has them, and they stay there.
    func putSubtitlesBack() {
        choices.subtitleRate = 1
        setSubtitleDelay(0)
    }

    func stopFittingSubtitles() {
        fitter.leaveAlone()
        stopLearning()
    }

    private func stopLearning() {
        backend?.stopLearningLines()
        backend?.stopLearningSound()
    }

    private func move(to timing: SubtitleTiming) {
        choices.subtitleTiming = SubtitleTiming(delay: (timing.delay * 10).rounded() / 10, rate: timing.rate)
        backend?.setSubtitleTiming(choices.subtitleTiming)
    }

    /// Files from the Files app can only be read for a moment, so the player gets a copy.
    func addSubtitles(from file: URL) throws {
        let allowed = file.startAccessingSecurityScopedResource()
        defer { if allowed { file.stopAccessingSecurityScopedResource() } }
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let copy = folder.appending(path: file.lastPathComponent)
        try FileManager.default.copyItem(at: file, to: copy)
        add(copy)
    }

    /// - Returns: false for something that is no link.
    func addSubtitles(at link: String) -> Bool {
        guard let url = URL(address: link.trimmingCharacters(in: .whitespacesAndNewlines)), ["http", "https"].contains(url.scheme?.lowercased()),
              url.host() != nil else { return false }
        add(url)
        return true
    }

    private func add(_ file: URL) {
        let title = file.deletingPathExtension().lastPathComponent.removingPercentEncoding ?? ""
        add(PlayerItem.Subtitle(url: file, title: title.isEmpty || title == "/" ? file.host() ?? "" : title, language: ""))
    }

    /// Shows these, which the viewer picked. An add-on may have found the same file.
    func add(_ added: PlayerItem.Subtitle) {
        if let there = subtitles.first(where: { self.file(of: $0)?.url == added.url }) { return selectSubtitles(there.id) }
        onAdd?(added)
        // The film's own come before it, and until the player tells of those nobody knows how many there are.
        let number = subtitles.count + 1, isEarly = subtitles.isEmpty && phase != .ready
        if isEarly { wantsAdded = added.url }
        if !isEarly || !(item.subtitles + choices.addedSubtitles).contains(where: { $0.url == added.url }) {
            choices.addedSubtitles.append(added)
            backend?.addSubtitles([added])
        }
        if !isEarly { selectSubtitles(number) }
    }

    func toggleSmallWindow() {
        if SmallWindow.isOurs { smallWindow = smallWindow == .open ? .ready : .open } else { backend?.setSmallWindow(open: smallWindow != .open) }
    }

    private func save() {
        wishes.keepNow()
        guard duration > 0 else { return }
        lastSaved = time
        onProgress?(time, duration)
        #if os(iOS)
        if let airPlayName { SystemPlayback.keepsAirPlay(airPlayName) }
        #endif
    }
}

// MARK: - What the player reports

extension PlayerModel: PlayerBackendDelegate {
    func backend(_ backend: PlayerBackend, _ event: PlayerEvent) {
        guard backend === self.backend else { return }
        if case .smallWindow(let state) = event { smallWindow = state }
        // Also while a torrent sleeps, or this screen would stay the remote of a television that is off.
        if case .television(let there) = event { moved(toTelevision: there) }
        // The television's own remote wakes a torrent that stopped while the film was paused there.
        if asleep, onTelevision, case .paused(false) = event { return play() }
        // The rest would be about the last film, or about a torrent that was stopped.
        guard finding == nil, renewing == nil, !asleep else { return }
        if nothingComes {
            switch event {
            case .failed, .lostTouch, .handsOver, .wantsLink: return
            default: break
            }
        }
        defer { if away && isIdle { sleep() } }
        switch event {
        case .time where reader != nil: break       // not from where the film starts
        case .failed where reader != nil: mpvIsReady = false        // some servers take only one connection at a time
        case .failed(PlaybackFailure.notOpened, unknownServer: false) where phase == .opening && !askedAgain && !usesApple && item.magnet == nil:
            askAgain()
        case .ready:
            silence?.cancel()
            stopReaching()
            phase = .ready
            readyAt = time
            let moves = movedSince && abs(time - launchedAt) > 0.5
            movedSince = false
            if moves { seek(to: time) }
            if coversSubtitles || movesSubtitles { backend.hideSubtitles(true) }
            fitSubtitles()
            system?.update()
        case .paused(let paused):
            pausedByItself = paused && !self.paused
            self.paused = paused
            if !paused, phase == .ended { phase = .ready }      // played again from the small window
            // The small window and the end of a film pause without asking.
            if phase == .ready { choices.playing = !paused }
            if paused { save() }
            noteBattery()
            stayAwake()
            onReport?(.paused(paused))
            system?.update()
        case .waiting(let waiting):
            show(waiting: waiting)
        case .picture:
            showing = true
            hasPlayed = true
            if usesApple { (appleHasShown, comebacks) = (true, 0) }
            isLanding = false
            if trouble == .stalls { trouble = nil }
            Device.finishesOpening(false)
            if opened.seconds == nil {
                opened.stop()
                if let seconds = opened.seconds {
                    PlayerLog.note("First picture after \(seconds.formatted(.number.precision(.fractionLength(1)))) s in all, by \(usesApple ? "Apple’s player" : "mpv")")
                }
            }
            skipped.stop()
            // The next report is where it really landed, and while paused there is only that one.
            if landsNearby || usesApple && paused { seekingUntil = .distantPast }
            tellWhatIsInIt()
        case .time(let seconds, let duration, let buffered):
            moved(to: seconds, duration: duration, buffered: buffered)
            if phase == .ready { onReport?(.moved(to: time, of: duration)) }
        case .tracks(let audio, let subtitles):
            self.audio = audio
            self.subtitles = subtitles
            renumber()
            if tellsOfMissing, subtitles.contains(where: \.selected) { endNotice() }
            if let wantsAdded, let track = subtitles.first(where: { $0.label.isAdded && file(of: $0)?.url == wantsAdded }) { selectSubtitles(track.id) }
            if lendsAgain, phase == .ready, !subtitles.isEmpty { lendSubtitles() }
            lookAtNewSubtitles()
            useOnline()
            fitSubtitles()
        case .missedSubtitles(let id, let second):
            replaceMissing(id, second: second)
        case .chapters(let chapters):
            if chapters != self.chapters { self.chapters = chapters }
        case .smallWindow, .television:
            break
        case .shape(let shape):
            self.shape = shape
        case .televisionWays(let ways):
            televisionWays = ways
        case .pictureState(let state):
            if state != pictureState { pictureState = state }
        case .notice(let words):
            say(words)
        case .staysHere:
            tellAboutMirroring()
        case .leavesTelevision(let problem):
            tell(problem)
        case .decodesSlowly where !saidSlowly:
            saidSlowly = true
            say(tr("This device has no hardware for this film’s format, so it uses more battery and can get warm."))
        case .decodesSlowly:
            break
        case .info(let rows):
            info = PlaybackInfo(rows: rows + (activity?.rows ?? []), opened: opened.seconds, skipped: skipped.seconds, battery: Self.batteryUse.words)
        case .ended where !Resume.isEnd(position: time, duration: duration):
            save()
            cutOff()
            system?.update()
        case .ended where repeats && duration > 0 && mayRepeat():
            phase = .ended
            // The player still has to say that it stopped.
            Task { @MainActor [weak self] in self?.playAgain() }
        case .ended:
            if duration > 0 { time = duration }
            // mpv says that it stopped only after this, when it no longer counts.
            choices.playing = false
            paused = true
            phase = .ended
            save()
            onReport?(.ended)
            system?.update()
        case .failed(let message, let unknownServer):
            silence?.cancel()
            renewOrFail(message, unknownServer: unknownServer)
        case .handsOver where waitsForInternet, .lostTouch where waitsForInternet:
            renewOrFail(PlaybackFailure.offline)
        case .handsOver:
            handOver()
        case .lostTouch:
            comeBack()
        case .wantsLink:
            relink()
        }
    }

    /// The converter lists an MP4's subtitles in another way than Apple's player, so what was picked can have another number once it has
    /// taken over. The film opens with that the next time.
    private func renumber() {
        guard usesApple, phase == .ready, lentOver == nil, wantsAdded == nil else { return }
        if choices.subtitles ?? 0 > 0, let shown = subtitles.first(where: \.selected) { choices.subtitles = shown.id }
        if choices.secondSubtitles ?? 0 > 0, let below = subtitles.first(where: \.isSecond) { choices.secondSubtitles = below.id }
    }

    /// The first time at a place the film opens again there, because the connection may be back.
    private func cutOff() {
        if pausedByItself { choices.playing = true }
        if waitsForInternet { return renewOrFail(PlaybackFailure.offline) }
        if abs(time - cutAt) < 10 {
            renewOrFail(PlaybackFailure.cutOff)
        } else {
            cutAt = time
            open()
        }
    }

    /// The torrent engine can know better what went wrong than the player, such as that the device is full.
    private func askTorrent() {
        guard let magnet = item.magnet else { return }
        let failure = phase
        Task { @MainActor [weak self, torrents] in
            guard let why = await torrents.activity(of: magnet)?.error, let self, self.phase == failure else { return }
            self.phase = .failed(tr(known: why))
        }
    }

    /// The screen may turn off when there is nothing to watch on it, such as when a season waits for a choice.
    private func stayAwake() {
        guard !isPreparing else { return }        // the film before it decides
        let watches = phase == .ready || phase == .opening && !choosesVideo
        Device.stayAwake(watches && !paused && !onTelevision)
    }

    /// Most skips land at once, and a spinner that only flashes looks like a fault.
    private func show(waiting: Bool) {
        waitNotice?.cancel()
        stallWatch?.cancel()
        if !waiting, trouble == .stalls { trouble = nil }
        guard waiting, phase != .opening else { buffering = waiting; return }
        watchStall()
        waitNotice = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            if !Task.isCancelled { self?.buffering = true }
        }
    }

    // MARK: Streams that stall

    /// mpv and Apple's player wait for up to a minute before they say that a connection is dead. Most dead ones are alive again
    /// when the film is opened once more. Not for a torrent, where people come and go.
    private func watchStall() {
        guard phase == .ready, !paused, item.magnet == nil, !film.url.isFileURL, !isPreparing else { return }
        let isAfterSkip = isLanding
        stallWatch = Task { @MainActor [weak self] in
            var last = self?.buffered ?? 0, quiet = 0.0, waited = 0.0
            while true {
                try? await Task.sleep(for: .seconds(1))
                guard !Task.isCancelled, let self else { return }
                // Opening the film again would close the small window and leave the television.
                guard !self.paused, !self.away, !self.onTelevision, SmallWindow.isOurs || self.smallWindow != .open else { continue }
                // Opening it again would only throw away the picture.
                if self.waitsForInternet || self.backend?.opensForTelevision == true { (quiet, waited) = (0, 0); continue }
                waited += 1
                // A short wait is over before anyone minds.
                if waited == 2, !isAfterSkip, self.stall.ranDry(at: Self.clock) == .otherSource { self.tell(.slow) }
                if abs(self.buffered - last) > 0.2 { (last, quiet) = (self.buffered, 0) } else { quiet += 1 }
                if self.backend?.asksAgain == true {
                    if quiet == Stall.patience, !isAfterSkip { self.say(tr("The stream stopped. Connecting again.")) }
                    // It may go on any moment. Until then the viewer can take another source.
                    if waited == Stall.afterSkip { self.tellItStalls() }
                    continue
                }
                switch self.stall.waits(quiet: quiet, isAfterSkip: isAfterSkip, at: Self.clock) {
                case .wait: continue
                case .reconnect:
                    self.say(tr("The stream stopped. Connecting again."))
                    self.buffering = false
                    return self.open()
                case .otherSource:
                    // The connection was new already, so it may be the link.
                    let fresh = await self.freshItem()
                    guard !Task.isCancelled else { return }
                    if let fresh { return self.reopen(with: fresh) }
                    return self.tellItStalls()
                }
            }
        }
    }

    private static var clock: TimeInterval { ProcessInfo.processInfo.systemUptime }

    /// The film stands still. Another source only helps if anything comes in at all.
    private func tellItStalls() {
        guard canAsk else { return tell(.stalls) }
        askInternet(or: { [weak self] in if self?.buffering == true { self?.tell(.stalls) } }) { [weak self] in
            guard let self, self.buffering else { return }
            PlayerLog.note("Nothing comes in from the internet, so the film stands still")
            self.say(PlaybackFailure.noInternet)
            // The next look is after the same time again.
            self.stallWatch?.cancel()
            self.watchStall()
        }
    }

    private func tell(_ trouble: Trouble) {
        self.trouble = trouble
        troubleEnd?.cancel()
        // A film that stands still keeps the way out on the screen. It goes when there is a picture again.
        guard trouble == .slow else { return }
        troubleEnd = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(20))
            if !Task.isCancelled { self?.trouble = nil }
        }
    }

    private func moved(to seconds: TimeInterval, duration: TimeInterval, buffered: TimeInterval) {
        // Reports from before a seek would make the timeline jump back.
        // Never `>=` or `<=` between two dates: the SDK takes those from the system on iOS 27.2, and its beta doesn't have
        // them yet, so the app would crash. package.sh looks for them.
        if !movedSince, !(Date() < seekingUntil) || abs(seconds - time) < 2 { time = seconds }
        self.buffered = buffered
        if duration != self.duration {
            self.duration = duration
            system?.update()
        } else {
            system?.follow()
        }
        if abs(time - lastSaved) >= 10 {
            save()
            noteBattery()
        }
    }

    private func noteBattery() {
        guard let battery = Device.battery else { return }
        // It begins again with that.
        if battery.isCharging { tellBattery() }
        Self.batteryUse.note(level: battery.level, isCharging: battery.isCharging, isPlaying: !paused && phase == .ready,
                             heat: ProcessInfo.processInfo.thermalState, speed: choices.speed, drawn: backend?.drawn ?? pictureNow.short(), at: Self.clock)
    }

    private func tellBattery() {
        if let words = Self.batteryUse.tell() { PlayerLog.note(words) }
    }
}

enum TrackName {
    static func text(title: String, language: String, codec: String, number: Int) -> String {
        // "en-GB" says more than the language.
        let region = language.contains("-") ? Locale.current.localizedString(forIdentifier: language) : nil
        let code = Spoken.code(language)
        let plain = Spoken.name(code, variant: Spoken.variant(of: code, in: language)), known = region ?? plain ?? (["", "und"].contains(language) ? nil : language)
        // "English (SDH)" doesn't need it twice.
        if [known, plain].contains(where: { $0.map { title.lowercased().hasPrefix($0.lowercased()) } ?? false }) { return title }
        let parts = [known, title.isEmpty ? nil : title].compactMap { $0 }
        guard !parts.isEmpty else { return codec.isEmpty ? tr("Track \(number)") : tr("Track \(number) (\(codec.uppercased()))") }
        return parts.joined(separator: ", ")
    }
}
