import AVFoundation
import CoreImage
import SwiftUI

/// One of a film's own sound tracks or subtitles.
struct FilmTrack {
    var name = ""
    var language: String
    var codec = ""
    /// The file asks players to start with it.
    var usual = false
    /// Only for what isn't in the film's own language.
    var forced = false
    /// What it is for, as far as the file marks that.
    var marked = TrackLabel.Kind.dialogue
    /// In the language that the film was made in.
    var original = false
    var channels = 0
    /// Only an MP4's. PPRemux knows it of an MKV's.
    var hasHeight = false
}

extension FilmTrack {
    /// One of an MP4's sound tracks.
    init(language: String, sound: CMFormatDescription?) {
        self.init(language: language)
        guard let sound else { return }
        let kind = CMFormatDescriptionGetMediaSubType(sound)
        codec = String(decoding: [24, 16, 8, 0].map { UInt8(truncatingIfNeeded: kind >> $0) }, as: UTF8.self)
        channels = sound.audioStreamBasicDescription.map { Int($0.mChannelsPerFrame) } ?? 0
        hasHeight = PPRemux.hasHeight(inSound: sound)
    }

    init(_ track: PPRemuxTrack) {
        self.init(name: track.name, language: track.language, codec: track.codec, usual: track.usual, forced: track.forced,
                  marked: track.commentary ? .commentary : track.described ? .described : track.deaf ? .deaf : .dialogue, original: track.original, channels: track.channels)
    }

    var label: TrackLabel { TrackLabel(language: language, title: name, isForced: forced, isUsual: usual, channels: channels, marked: marked, isOriginal: original) }
}

/// Apple's player. It opens MP4s and playlists by itself, and PPRemux repackages everything else for it while it plays.
final class AppleBackend: NSObject, PlayerBackend {
    weak var delegate: PlayerBackendDelegate?
    var view: PlatformView { surface }

    var wishes: TrackWishes?
    private var wish: TrackWish { (wishes ?? TrackWishes()).now }

    private let surface = AppleSurface()
    private let player = AVPlayer()
    private var reading: Film
    var film: Film? { reading }
    var upscalesAnime: Bool { effects?.upscales == true }
    var leavesOutBetweens: Bool { effects?.leavesOutBetweens == true }
    var drawn: String? { effects?.drawn }
    /// PPRemux reads the film. That is an MKV, or something it treats like one.
    private var isMKV: Bool
    /// An MP4 that Apple's player couldn't open, or not with all of its sound, so PPRemux reads that too.
    private var repacks = false
    /// Nor could it play the pictures as they are stored, so they are stored again.
    private var redraws = false
    /// Its tracks have to be read again then.
    private var tracksRead = true
    /// The viewer asked for this player, so it may take its time.
    private let patient: Bool
    /// What was read to choose this player. The first opening goes on with it.
    private var inspected: PPRemux?

    private var item: PlayerItem?
    private var choices = PlayerChoices()
    private var place: TimeInterval = 0
    /// The viewer went there while the film was opening again.
    private var isMoved = false
    /// Without the height that Apple's player refused.
    private var flat = false
    private var unnamed = false

    private var remux: PPRemux?
    private var captions: SMPVSubtitles?
    /// For a television, which can't reach the servers in this app.
    private var door: Doorway?
    /// Where the film was when it last had to open again because that door may have closed.
    private var doorClosedAt: TimeInterval = -.infinity
    /// Where Apple's player last stood still although the film was there.
    private var stoodStillAt: TimeInterval = -.infinity
    /// There has been a picture, so it isn't the film's fault when it doesn't open again.
    private var hasShown = false
    /// The link was asked once more since then. Some hang, and answer at once the second time.
    private var askedAgain = false
    /// The subtitle files that Apple's player got with the film.
    private var offered = 0
    private var window: PictureInPicture?
    private var inWindow = false
    private var onTelevision = false
    /// What a television gets of this film, and what the open list was made for: 0 for this device's own player.
    private var step = TelevisionStep.full, served = 0
    /// Whether the converter can make the simplest version, as far as that is known.
    private var simplifies = false
    /// A television couldn't have this film, so it plays here until the viewer chooses one again.
    private var staysHome = false
    /// Since a television has the film, or since it could begin to play there.
    private var there: There?
    private var thereWatch: Timer?
    /// When a television was asked to take it, for PlayerLog.
    private var sentAt: TimeInterval = 0
    /// When a television let go of a film that hadn't begun to move there.
    private var letGoAt: TimeInterval = -.infinity
    /// Where the film was when it went to a television or came back.
    private var landing: (place: TimeInterval, at: TimeInterval)?
    /// The television didn't take this MP4 as it is, which is worth keeping once it plays there from the converter.
    private var refusedFile = false
    /// The television has shown itself to be an Apple TV.
    private var isAppleTV = false
    /// Apple's player has a television, and the sound session hasn't said yet which one.
    private var isNameless = false
    private var toldWays = TelevisionWays()
    /// Nothing of ours can be drawn over the picture there.
    private var isElsewhere: Bool { inWindow || onTelevision }
    private var sounds: [FilmTrack]
    private var texts: [FilmTrack]
    private var audible: AVMediaSelectionGroup?
    private var legible: AVMediaSelectionGroup?
    private var sound = 0
    private var subtitles = 0
    /// The number of the shown ones while their file is still on its way.
    private var loading: Int?
    /// The number of the second language, or 0.
    private var second = 0
    private var hidesSubtitles = false
    /// Where the shown file's lines were put one by one.
    private var places = SubtitlePlaces()
    /// The film's subtitles as Apple's player had them, when the converter took over in the middle.
    private var textsBefore: [FilmTrack]?
    /// The viewer has seen that list, so what they picked goes by it.
    private var hasListed = false
    /// What was heard of this film, and whether an MP4's sound has to pass by it.
    private var ear = PPEar(), listens = false
    /// Which way the screen was held when the subtitles last got their look.
    private var isUpright: Bool?
    /// Between which heights the subtitles are kept, where they can be anywhere.
    private var subtitlesBetween: ClosedRange<Double>?
    private var subtitlesScale = 1.0
    private var soundTurn = 0, timingTurn = 0
    private var framesPerSecond = 0.0
    /// What is done to the film's pictures so that they stand upright, with y downwards.
    private var turn = CGAffineTransform.identity
    private var megabits = 0.0
    /// Shaders and colours, from when the film is open.
    private var effects: FilmEffects?
    /// What it learned about pictures in between, for when the film is opened once more.
    private var ownOnly: (film: Int, screen: Double, isHot: Bool)?
    private var split: Double?
    /// Black that is part of the film's pictures.
    private var bars: BarsWatch?
    private var toldShape: Double?

    /// Changes with every opening, so that late answers to an earlier one don't count.
    private var attempt = 0
    private var examined = false
    private var isReady = false
    /// How long each step of opening took, for PlayerLog.
    private var opening = StepWatch()
    private var smoothness = Smoothness()
    private var inHand = InHand()
    private var hasPicture = false
    private var hasEnded = false
    private var isSeeking = false
    /// Steps of one picture that were asked for faster than pictures come, and where the last one went.
    private var stepsLeft = 0
    private var steppedTo: TimeInterval?
    private var seekTicket = 0
    private var isWaiting = false
    private var watchdog: Timer?
    private var lastMove: TimeInterval = 0
    private var lastPlay: TimeInterval = 0
    /// When the film was last opened, moved or let play again, after which it loads for a while.
    private var lastTurn: TimeInterval = 0
    /// When it last asked for a new link.
    private var wantedLink: TimeInterval = -.infinity
    private var stoodSince: TimeInterval?
    /// Where the film was opened once more because nothing else had helped, or Apple's player had given it up, and how often.
    private var beganAnewAt: TimeInterval = -.infinity
    private var beganAnew = 0

    /// A film on a television.
    private struct There {
        var since: TimeInterval
        /// When this was last looked at. While the system lets the app sleep, no time passes for the television.
        var seen: TimeInterval
        /// How many seconds of the film have gone by there, and whether its step was kept for the next film.
        var played: TimeInterval = 0, isKept = false
        /// Until then only Apple's player says that the film is there.
        var moves: Bool { played >= 1 }
    }

    private var clock: Any?
    private var watchers: [NSKeyValueObservation] = []
    private var observers: [NSObjectProtocol] = []

    init(remux: PPRemux, patient: Bool) {
        reading = Film(remux.film)
        isMKV = remux.matroska
        sounds = remux.audioTracks.map { FilmTrack($0) }
        texts = remux.subtitleTracks.map { FilmTrack($0) }
        self.patient = patient
        super.init()
        if isMKV { (inspected, simplifies) = (remux, remux.canSimplify) } else {
            remux.lookForForeignTracks { [weak self] found in
                remux.close()
                if found { self?.convertSoon() }
            }
        }
        #if DEBUG
        player.isMuted = UserDefaults.standard.bool(forKey: "silent")
        #endif
        player.audiovisualBackgroundPlaybackPolicy = .continuesIfPossible       // for the small window
        player.appliesMediaSelectionCriteriaAutomatically = false
        surface.video.player = player
        surface.onLayout = { [weak self] in self?.placed(from: $0) }
    }

    // MARK: Open and close

    func open(_ item: PlayerItem, at start: TimeInterval, with choices: PlayerChoices) {
        stop()
        if self.item?.url != item.url {
            ear = PPEar()
            (step, staysHome, refusedFile) = (rememberedStep, false, false)
            // Once it has shown, choices counts its tracks as Apple's player does.
            if isMP4, choices.airPlays, !hasShown, takesNoFiles { (isMKV, repacks, tracksRead) = (true, true, false) }
        }
        self.item = item
        self.choices = choices
        (place, isMoved) = (start, false)
        (askedAgain, beganAnew) = (false, 0)
        if isMP4, needsConverter {
            if hasListed { textsBefore = texts }
            (isMKV, repacks, tracksRead) = (true, true, false)
        }
        // A television asks for the film itself. It sends no headers, and only reaches this device through a door.
        player.allowsExternalPlayback = mayLeave
        setVolume(choices.volume)
        setFills(choices.fills)
        surface.shape = choices.picture.shape.ratio
        begin()
        // A playlist that wants headers.
        if choices.airPlays, !player.allowsExternalPlayback, !isLocal, !staysHome { report(.staysHere) }
    }

    func close() {
        stop()
        inspected?.close()
        inspected = nil
        surface.video.player = nil
    }

    /// The film comes from a server in this app.
    private var isLocal: Bool { isMKV || item?.url.host() == "127.0.0.1" }

    /// One file that Apple's player opens by itself.
    private var isMP4: Bool { !isMKV && !reading.isPlaylist }

    /// What Apple's player can't do with an MP4 of its own, and the converter can: put the sound somewhere else, repair pictures in two
    /// halves, and fetch a film that wants to be asked in a certain way, which a television doesn't know.
    private var needsConverter: Bool {
        reading.isHalved || movesSound(choices.sound) || choices.airPlays && item?.headers.isEmpty == false
    }

    private var mayLeave: Bool { !staysHome && (isLocal ? choices.airPlays : item?.headers.isEmpty != false) }

    /// Not if the open list was made for another television, or if there is none.
    var reachesTelevision: Bool { player.allowsExternalPlayback && (!isMKV || served == step.rawValue) }

    /// Not in a film that is stored on its side: Apple's player turns MP4s, and nothing that comes in pieces.
    private func movesSound(_ look: SoundLook) -> Bool { look.delay != 0 && !reading.isTurned }

    var reopensForTelevision: Bool { isLocal || isMP4 }

    /// Opens a door for the television first, if one is wanted.
    private func enter(_ link: URL) {
        guard isLocal, player.allowsExternalPlayback else { return load(AVURLAsset(url: link)) }
        guard let door = Doorway(to: link) else { return stayHere(link) }
        self.door = door
        door.onAppleTV = { [weak remux] in remux?.receiverIsApple = true }
        let attempt = self.attempt
        door.open(link) { [weak self] outside in
            guard let self, self.attempt == attempt else { return }
            if let outside { self.load(AVURLAsset(url: outside)) } else { self.stayHere(link) }
        }
    }

    private func stayHere(_ link: URL) {
        door?.close()
        door = nil
        player.allowsExternalPlayback = false
        report(.staysHere)
        load(AVURLAsset(url: link))
    }

    private func begin() {
        guard let item else { return }
        opening.start()
        lastTurn = Self.now
        updateWaiting()
        guard isMKV else {
            if isLocal { return enter(item.url) }
            load(AVURLAsset(url: item.url, options: item.headers.isEmpty ? nil : ["AVURLAssetHTTPHeaderFieldsKey": item.headers]))
            return
        }
        let remux = inspected ?? PPRemux(url: item.url, headers: item.headers)
        remux.near = place
        remux.warms = true
        remux.trusts = choices.trustsServer
        remux.repacks = repacks
        remux.redraws = redraws
        if tracksRead, step == .simple, !simplifies { step = .plain }
        served = choices.airPlays && !staysHome ? step.rawValue : 0
        remux.receiver = served
        remux.receiverIsApple = isAppleTV
        guard tracksRead else { return learnTracks(remux) }
        inspected = nil
        self.remux = remux
        remux.flat = flat
        remux.unnamed = unnamed
        remux.captionDelay = choices.subtitleDelay
        remux.captionRate = choices.subtitleRate
        remux.hidesSounds = SubtitleSettings.hidesSounds()
        if PictureSettings.addsSecondLayer { remux.keepSecondLayer() }
        remux.setSound(choices.sound.engine, delay: choices.sound.delay)
        let attempt = self.attempt
        sound = firstSound
        offered = min(files.count, 40)      // add-ons can find hundreds
        files.prefix(offered).forEach { remux.offer($0.url, name: $0.title, language: $0.language) }
        remux.offerSpare()
        remux.open(audio: sounds.isEmpty ? -1 : sound, at: place) { [weak self] playlist in
            guard let self, self.attempt == attempt else { return }
            self.simplifies = remux.canSimplify
            if let playlist { self.enter(playlist) } else { self.giveUp(because: remux.problem ?? "nothing to open") }
        }
    }

    private func learnTracks(_ remux: PPRemux) {
        inspected = remux
        let attempt = self.attempt
        remux.inspect(wanting: { $0.codec != .other || $0.redrawn }, completion: { [weak self] isKnown in
            guard let self, self.attempt == attempt else { return }
            guard isKnown, remux.matroska else { return self.giveUp(because: "it couldn’t be read again") }
            self.reading.isRedrawn = remux.film.redrawn
            self.simplifies = remux.canSimplify
            self.sounds = remux.audioTracks.map { FilmTrack($0) }
            self.texts = remux.subtitleTracks.map { FilmTrack($0) }
            self.tracksRead = true
            self.keepFiles()
            self.begin()
        })
    }

    /// Apple's player is still opening an MP4 that it can't play as a whole, or hasn't begun yet.
    private func convertSoon() {
        guard !isMKV, !isReady, item == nil || player.currentItem != nil else { return }
        if item == nil { (isMKV, repacks, tracksRead) = (true, true, false) } else { repack() }
    }

    /// The converter numbers them in its own way.
    private func keepFiles() {
        guard let before = textsBefore else { return }
        (textsBefore, hasListed) = (nil, false)
        for choice in [\PlayerChoices.subtitles, \.secondSubtitles] {
            if let id = choices[keyPath: choice], id > 0 { choices[keyPath: choice] = Self.same(id, of: before, among: texts) }
        }
    }

    /// Which of the film's own subtitles this is in another list of them. Apple's player lists a track twice when it could also show only its
    /// forced lines, and the converter lists it once. Files stand behind those.
    static func same(_ id: Int, of before: [FilmTrack], among now: [FilmTrack]) -> Int {
        guard before.indices.contains(id - 1) else { return id + now.count - before.count }
        let one = before[id - 1], language = one.label.language
        let place = before.prefix(id - 1).filter { $0.label.language == language && $0.forced == one.forced }.count
        let spoken = now.indices.filter { now[$0].label.language == language }, alike = spoken.filter { now[$0].forced == one.forced }
        let all = alike.isEmpty ? spoken : alike
        return all.isEmpty ? min(id, now.count) : all[min(place, all.count - 1)] + 1
    }

    /// Opens an MP4 once more, as if it were an MKV.
    private func repack(redraws: Bool = false) {
        if hasListed { textsBefore = texts }
        stop()
        hasShown = false        // in this way it hasn't
        self.redraws = redraws
        isMKV = true
        repacks = true
        tracksRead = false
        player.allowsExternalPlayback = mayLeave
        begin()
    }

    /// Opens the film once more where it is.
    private func beginAgain() {
        stop()
        player.allowsExternalPlayback = mayLeave
        begin()
    }

    private func load(_ asset: AVURLAsset) {
        opening.note("given")
        let next = AVPlayerItem(asset: asset)
        next.audioTimePitchAlgorithm = Self.pitch(choices.keepsVoices)
        next.textStyleRules = choices.subtitleLook.appleRules
        if isMKV { next.preferredForwardBufferDuration = loadsAhead }
        watchers = [
            watch(next, \.status) { $0.check() },
            watch(next, \.tracks) { $0.check() },
            watch(next, \.presentationSize) { $0.learnShape() },
            watch(next, \.loadedTimeRanges) { $0.gotMore() },
            watch(player, \.timeControlStatus) {
                $0.updateWaiting()
                $0.bars?.rest()
            },
            watch(surface.video, \.isReadyForDisplay) { $0.showPicture() },
            watch(player, \.isExternalPlaybackActive) { $0.televisionChanged() },
        ]
        observe(.AVPlayerItemDidPlayToEndTime, of: next) { me, _ in me.end() }
        observe(.AVPlayerItemFailedToPlayToEndTime, of: next) { me, note in
            me.giveUp(note.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error ?? next.error)
        }
        observe(AVPlayer.rateDidChangeNotification, of: player) { me, note in
            let reason = note.userInfo?[AVPlayer.rateDidChangeReasonKey] as? AVPlayer.RateDidChangeReason
            if reason == .setRateCalled { me.rateChanged() }
        }
        #if os(iOS)
        observe(UIApplication.didEnterBackgroundNotification, of: nil) { me, _ in
            me.placeEffects()
            me.leftApp()
        }
        observe(UIApplication.willEnterForegroundNotification, of: nil) { me, _ in me.placeEffects(isBack: true) }
        observe(UIApplication.didReceiveMemoryWarningNotification, of: nil) { me, _ in me.remux?.giveBack() }
        #endif
        clock = player.addPeriodicTimeObserver(forInterval: CMTime(value: 1, timescale: 4), queue: .main) { [weak self] _ in self?.moved() }
        player.replaceCurrentItem(with: next)
    }

    /// How many seconds of the film to have at hand, so that it plays on while a server hangs. At twice the speed they are gone in half the time.
    static func loadsAhead(speed: Double, megabits: Double, isDear: Bool) -> TimeInterval {
        // 4K can be 100 megabits a second, and a minute of that is too much to hold, also at twice the speed. Mobile data isn't spent on what may
        // never be watched.
        let least = megabits > 0 ? max(30, min(30 * max(1, speed), 3000 / megabits)) : 30 * max(1, speed)
        guard !isDear, megabits > 0 else { return least }
        return max(least, min(least * 2, 1200 / megabits))
    }
    private var loadsAhead: TimeInterval {
        Self.loadsAhead(speed: choices.speed, megabits: remux?.givenMegabits ?? 0, isDear: MainActor.assumeIsolated { DearData.shared.isOn })
    }

    /// The order matters: nothing may ask the converter for more once it has closed.
    private func stop() {
        noteStandstill(false)
        smoothness.went(at: Self.now)
        if let current = player.currentItem, let words = smoothness.summary(dropped: Self.dropped(by: current), load: effects?.load ?? effects?.leftLoad) {
            PlayerLog.note([words, hangs, effects?.note, effects?.secondNote].compactMap { $0 }.joined(separator: ", "))
        }
        smoothness = Smoothness()
        noteTelevision()
        (there, landing) = (nil, nil)
        thereWatch?.invalidate()
        thereWatch = nil
        attempt += 1
        seekTicket += 1
        isReady = false
        examined = false
        hasPicture = false
        hasEnded = false
        isSeeking = false
        (stepsLeft, steppedTo) = (0, nil)
        isWaiting = false
        listens = false
        watchdog?.invalidate()
        watchdog = nil
        watchers = []
        observers.forEach(NotificationCenter.default.removeObserver)
        observers = []
        if let clock { player.removeTimeObserver(clock) }
        clock = nil
        player.pause()
        if let effects { ownOnly = effects.ownOnly }
        effects?.stop()
        effects = nil
        bars?.stop()
        bars = nil
        surface.bars = .nothing
        toldShape = nil
        captions?.stop()
        captions = nil
        door?.close()
        door = nil
        remux?.close()
        remux = nil
        if let window {
            window.end()
            report(.smallWindow(.unavailable))
        }
        window = nil
        inWindow = false
        player.replaceCurrentItem(with: nil)
        if onTelevision {
            onTelevision = false
            toldWays = TelevisionWays()
            report(.television(false))
        }
        audible = nil
        legible = nil
    }

    /// Apple's player passes over subtitles in MP4s that are pictures, and those in TTML.
    static func hidesSubtitles(_ asset: AVAsset) async -> Bool {
        for track in (try? await asset.load(.tracks)) ?? [] where ["subp", "sbtl", "subt", "text"].contains(track.mediaType.rawValue) {
            let kinds = ((try? await track.load(.formatDescriptions)) ?? []).map(\.mediaSubType.rawValue)
            if kinds.contains(where: { $0 == 0x6D703473 || $0 == 0x73747070 }) { return true }      // mp4s, stpp
        }
        return false
    }

    /// The item is ready a moment before its tracks are known.
    private func check() {
        guard let current = player.currentItem else { return }
        if current.status == .failed { return giveUp(current.error) }
        guard current.status == .readyToPlay, !examined, PPRemux.knowsTracks(of: current) else { return }
        examined = true
        let attempt = self.attempt
        let isMKV = self.isMKV
        Task { @MainActor [weak self] in
            let asset = current.asset
            let audible = try? await asset.loadMediaSelectionGroup(for: .audible)
            let legible = try? await asset.loadMediaSelectionGroup(for: .legible)
            // Apple's player only lists what there is to choose from. A single track can still be adjusted.
            var heard: [FilmTrack] = []
            var isWhole = true
            if !isMKV {
                for track in (try? await asset.loadTracks(withMediaType: .audio)) ?? [] {
                    let (language, formats, playable) = (try? await track.load(.languageCode, .formatDescriptions, .isPlayable)) ?? (nil, [], true)
                    heard.append(FilmTrack(language: language ?? "", sound: formats.first))
                    if !playable { isWhole = false }
                }
                heard = Self.tracks(audible, made: heard)
                if isWhole, await Self.hidesSubtitles(asset) { isWhole = false }
            }
            var framesPerSecond = 0.0, megabits = 0.0, isPlayable = true, turn = CGAffineTransform.identity
            if !isMKV, let video = try? await asset.loadTracks(withMediaType: .video).first,
               let (rate, bits, playable, turned) = try? await video.load(.nominalFrameRate, .estimatedDataRate, .isPlayable, .preferredTransform) {
                framesPerSecond = Double(rate)
                megabits = Double(bits) / 1e6
                (isPlayable, turn) = (playable, turned)
            }
            // A playlist has no tracks to ask.
            if !isMKV, framesPerSecond == 0, let list = asset as? AVURLAsset {
                framesPerSecond = ((try? await list.load(.variants)) ?? []).compactMap { $0.videoAttributes?.nominalFrameRate }.max() ?? 0
            }
            guard let self, self.attempt == attempt else { return }
            self.audible = audible
            self.legible = legible
            self.framesPerSecond = self.remux?.framesPerSecond ?? framesPerSecond
            self.megabits = self.remux?.megabits ?? megabits
            self.turn = turn
            // DTS and TrueHD, which PPRemux converts, or subtitles that it reads.
            if !isWhole { return self.repack() }
            if isPlayable { self.start(current, heard: heard) } else { self.giveUp(because: "its picture isn’t playable") }
        }
    }

    /// - Parameter heard: an MP4's sound tracks.
    private func start(_ current: AVPlayerItem, heard: [FilmTrack]) {
        if !isMKV {
            sounds = heard
            texts = Self.tracks(legible)
            sound = firstSound
            // It was moved while the film opened.
            if isMP4, movesSound(choices.sound) { return repack() }
        }
        if reading.isPlaylist { learnFilm(from: current) }
        // What comes in pieces has it in its first one, which is here by now.
        if isMKV || reading.isPlaylist {
            let video = current.tracks.lazy.compactMap(\.assetTrack).first { $0.mediaType == .video }
            turn = video?.preferredTransform ?? .identity
        }
        reading.isTurned = Self.turns(turn)
        if reading.isTurned { PlayerLog.note("It is stored on its side or its head, so Apple's own picture shows") }
        let audio = current.tracks.filter { $0.assetTrack?.mediaType == .audio }
        let isSilent = !audio.contains { $0.isEnabled } && !(isMKV ? sounds.isEmpty : audio.isEmpty)
        // Another one may have been picked while the film was opening again.
        if isMKV, let id = choices.audio, sounds.indices.contains(id - 1) { sound = id - 1 }
        // Without its own colours, profile 5 is purple and green.
        let isWrong = reading.dolbyProfile == 5 && PPRemux.dolbyProfile(of: current) == 0
        shapeSound(of: current)
        guard !isSilent, !isWrong, applySound(to: current) else { return giveUp(because: isSilent ? "no sound" : isWrong ? "wrong colours" : "that sound isn’t there") }

        let captions = PPRemux.subtitles(for: player, remux: remux, fonts: MPVConfigManager.shared().fontsDirectory)
        self.captions = captions
        #if os(macOS)
        captions.view = surface
        #else
        captions.display = surface.window?.screen
        #endif
        captions.brightness = isHDR ? choices.subtitleLook.brightness : 1
        captions.ordinaryHD = !isHDR && reading.height >= 720
        captions.onProblem = { [weak self] isSecond in
            guard let self else { return }
            if !isSecond { self.subtitlesCame() }
            self.report(.missedSubtitles(isSecond ? self.second : self.subtitles, second: isSecond))
        }
        captions.onReady = { [weak self] isSecond in if !isSecond { self?.subtitlesCame() } }
        captions.layer.zPosition = FilmShadeLayer.aboveIt
        surface.canvas.addSublayer(captions.layer)
        // What it draws goes between the picture and the subtitles.
        let effects = FilmEffects(film: reading, fps: framesPerSecond, megabits: megabits, look: choices.picture, wishes: wishes, on: surface,
                                  second: { [weak self] in self.flatMap { $0.remux?.secondLayer(above: $0.surface.video, fps: $0.framesPerSecond) } })
        effects.onState = { [weak self] in self?.report(.pictureState($0)) }
        effects.onNotice = { [weak self] in self?.report(.notice($0)) }
        effects.split = split
        effects.ownOnly = ownOnly
        self.effects = effects
        if reading.isPlaylist, framesPerSecond <= 0 { countPictures(of: current) }
        subtitles = choices.subtitles ?? wish.subtitles(among: texts.map(\.label) + files.map(\.label),
                                                        heard: sounds.isEmpty ? "" : sounds[sound].label.language).map { $0 + 1 } ?? 0
        if subtitles > texts.count + files.count { subtitles = 0 }
        second = choices.secondSubtitles ?? wish.second(among: texts.map(\.label) + files.map(\.label), first: subtitles > 0 ? subtitles - 1 : nil).map { $0 + 1 } ?? 0
        if second > texts.count + files.count || subtitles == 0 || second == subtitles { second = 0 }
        // Apple's player says the lines of an MP4's own, and only of one of them.
        if !isMKV, second > 0, second <= texts.count {
            if isMP4 { return repack() }
            second = 0
        }
        isUpright = nil
        placeSubtitles()
        showSubtitles()

        loading = nil
        isReady = true
        if !isMKV { hasListed = true }
        opening.note("ready")
        report(.ready)
        reportTracks()
        // The app may have gone while the film was opening. Without a picture it stays quiet.
        if Device.appIsAway {
            // Whether the picture gets to a television only shows once it plays.
            if choices.airPlays, reachesTelevision { pauseUnseen(after: 15) } else { choices.playing = false }
        }
        // An MKV's playlist says where to start. An MP4 can't.
        let goesThere = isMoved || place > 2
        isMoved = false
        if goesThere, length > 0, abs(player.currentTime().seconds - place) > 1 { seek(to: place, exact: true) }
        choices.playing ? play() : report(.paused(true))
        moved()
        // Apple's player may have said that a television has it before it was known what is wanted of it.
        if onTelevision, wantsConverterThere { return repack() }
        televisionChanged()
        guard isReady else { return }       // it opens again for the television
        placeEffects()
        // Nothing else says so when the view already had its size: what was chosen before has to come on by itself.
        effects.refresh()
        showPicture()
        findChapters(of: current)
    }

    /// Whether a film has to be turned or mirrored, and not only moved or made larger.
    static func turns(_ way: CGAffineTransform) -> Bool { abs(way.b) > 0.01 || abs(way.c) > 0.01 || way.a < 0 || way.d < 0 }

    /// A picture as the film stores it, upright. In a `CIImage` y goes upwards.
    static func upright(_ picture: CIImage, by way: CGAffineTransform) -> CIImage {
        guard turns(way) else { return picture }
        let made = picture.transformed(by: CGAffineTransform(a: way.a, b: -way.b, c: -way.c, d: way.d, tx: 0, ty: 0))
        return made.transformed(by: CGAffineTransform(translationX: -made.extent.minX, y: -made.extent.minY))
    }

    /// A playlist doesn't say what its film is like.
    private func learnFilm(from current: AVPlayerItem) {
        learnSize(of: current)
        reading.dolbyProfile = switch PPRemux.dolbyProfile(of: current) {
        case -1: 8      // it has one, and doesn't say which
        case let profile: profile
        }
        let video = current.tracks.lazy.compactMap(\.assetTrack).first { $0.mediaType == .video }
        guard let format = video?.formatDescriptions.first else { return }
        let picture = format as! CMFormatDescription
        reading.codec = switch CMFormatDescriptionGetMediaSubType(picture) {
        case kCMVideoCodecType_H264: .h264
        case kCMVideoCodecType_AV1: .av1
        case kCMVideoCodecType_HEVC, kCMVideoCodecType_HEVCWithAlpha, kCMVideoCodecType_DolbyVisionHEVC: .hevc
        default: .other
        }
        let light = CMFormatDescriptionGetExtension(picture, extensionKey: kCMFormatDescriptionExtension_TransferFunction) as? String
        reading.light = light == kCMFormatDescriptionTransferFunction_SMPTE_ST_2084_PQ as String ? .pq
            : light == kCMFormatDescriptionTransferFunction_ITU_R_2100_HLG as String ? .hlg : .sdr
        let setups = CMFormatDescriptionGetExtension(picture, extensionKey: kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms) as? [String: Any]
        reading.bits = Self.bits(of: setups ?? [:]) ?? (reading.isHDR ? 10 : 8)
    }

    /// How many bits the light of each dot has, by what a decoder is told.
    static func bits(of setups: [String: Any]) -> Int? {
        if let setup = (setups["hvcC"] as? Data).map(Array.init), setup.count > 17 { return Int(setup[17] & 7) + 8 }
        if let setup = (setups["av1C"] as? Data).map(Array.init), setup.count > 2 { return setup[2] & 0x40 == 0 ? 8 : setup[2] & 0x20 == 0 ? 10 : 12 }
        if let setup = (setups["avcC"] as? Data).map(Array.init), setup.count > 1 { return [110, 122, 244].contains(setup[1]) ? 10 : 8 }
        return nil
    }

    /// How many pictures a second a playlist has that doesn't say so.
    private func countPictures(of current: AVPlayerItem) {
        let attempt = self.attempt
        Task { @MainActor [weak self] in
            var seen: [Double] = []
            for _ in 0..<60 {
                try? await Task.sleep(for: .seconds(1))
                guard let self, self.attempt == attempt, self.player.currentItem === current else { return }
                guard self.player.rate == 1, let now = current.tracks.map({ Double($0.currentVideoFrameRate) }).max(), now > 10 else {
                    seen = []
                    continue
                }
                seen.append(now)
                guard seen.count >= 5 else { continue }
                // It wavers a little, and goes down while the connection is slow.
                let most = seen.suffix(5).sorted()[3]
                guard let rate = [24, 25, 30, 48, 50, 60].first(where: { abs(most - $0) < $0 * 0.03 }) else { continue }
                self.framesPerSecond = rate
                self.effects?.paced(at: rate)
                return
            }
        }
    }

    /// It changes with the connection.
    private func learnSize(of current: AVPlayerItem) {
        let size = current.presentationSize
        if size.height > 0 { (reading.width, reading.height) = (Int(size.width), Int(size.height)) }
    }

    private func findChapters(of current: AVPlayerItem) {
        let attempt = self.attempt, length = current.duration.seconds
        if let remux {
            remux.loadChapters { [weak self] found in
                guard let self, self.attempt == attempt else { return }
                self.report(.chapters(Chapter.all(found.map { ($0.title, $0.start) }, length: length)))
            }
            return
        }
        Task { @MainActor [weak self] in
            let groups = (try? await current.asset.loadChapterMetadataGroups(bestMatchingPreferredLanguages: Locale.preferredLanguages)) ?? []
            var found: [(String, TimeInterval)] = []
            for group in groups {
                let title = AVMetadataItem.metadataItems(from: group.items, filteredByIdentifier: .commonIdentifierTitle).first
                found.append(((try? await title?.load(.stringValue)) ?? "", group.timeRange.start.seconds))
            }
            guard let self, self.attempt == attempt else { return }
            self.report(.chapters(Chapter.all(found, length: length)))
        }
    }

    // MARK: Servers that go quiet

    var asksAgain: Bool { isMKV && item?.magnet == nil && remux.map { $0.repeats && ($0.asking || $0.arriving) && !$0.cutOff } ?? false }

    func renew(_ item: PlayerItem) {
        self.item?.url = item.url
        self.item?.headers = item.headers
        remux?.renew(item.url, headers: item.headers)
    }

    /// The film plays on for a while with what is there, so there is time to get a new link before it stands still.
    private func watchServer() {
        guard isMKV, let remux, item?.magnet == nil, item?.url.isFileURL == false, Self.now - wantedLink > 15 else { return }
        let runsDry = hasPicture && choices.playing && !isSeeking && Self.now - lastTurn > 30 && remux.asking && loadedEnd - place < 8 && length - loadedEnd > 5
        // Cut off: the server refuses, as when a link has run out.
        guard remux.silent > 5 || remux.cutOff || runsDry else { return }
        wantedLink = Self.now
        report(.wantsLink)
    }

    /// Why it stood still, for PlayerLog.
    private func noteStandstill(_ stands: Bool) {
        guard stands else {
            if let since = stoodSince, Self.now - since > 2 {
                let rate = remux.map(\.givenMegabits) ?? megabits
                let film = rate > 0 ? "\(Int(rate.rounded())) Mbit/s" : nil
                let words = [inHand.words, film, remux?.account].compactMap { $0 }.map { ", " + $0 }.joined()
                PlayerLog.note("Stood still for \((Self.now - since).formatted(.number.precision(.fractionLength(1)).locale(Locale(identifier: "en")))) s at \(Int(place)) s\(words)")
            }
            stoodSince = nil
            return
        }
        if stoodSince == nil, Self.now - lastTurn > 5 {
            stoodSince = Self.now
            inHand.stops(with: loadedEnd - place)
        }
    }

    /// For PlayerLog.
    private var hangs: String? { remux.flatMap { $0.hung > 0 ? "\($0.hung) hung requests asked again" : nil } }

    /// How long the server took, for PlayerLog. The first answer often came before this player was there.
    private var answered: String {
        guard let remux, remux.answer > 0 else { return "" }
        return ", first answer after \(remux.answer.formatted(.number.precision(.fractionLength(1)).locale(Locale(identifier: "en")))) s" + (hangs.map { ", \($0)" } ?? "")
    }

    private func showPicture() {
        guard isReady, !hasPicture, !isSeeking, onTelevision ? isShownThere : surface.video.isReadyForDisplay else { return }
        hasPicture = true
        (hasShown, askedAgain) = (true, false)
        opening.note("shown")
        inHand.starts(at: Self.now)
        PlayerLog.note("Apple’s player shows it: \(PlayerLog.words(reading)) at \(Int(place)) s, \(opening.words)\(answered)")
        updateWaiting()
        report(.picture)
        lookForBars()
        let attempt = self.attempt
        Task { @MainActor [weak self] in
            guard await PictureInPicture.isSupported.value, let self, self.attempt == attempt else { return }
            self.window = PictureInPicture(source: .init(playerLayer: self.surface.video), hooks: .init(
                state: { [weak self] in self?.report(.smallWindow($0)) },
                opening: { [weak self] in self?.windowChanged(open: true) },
                closed: { [weak self] outOfSight in
                    self?.windowChanged(open: false)
                    if outOfSight { self?.pause() }
                }))
        }
    }

    // MARK: Play and move

    func play() {
        choices.playing = true
        hasEnded = false
        (stepsLeft, steppedTo) = (0, nil)
        (lastPlay, lastTurn) = (Self.now, Self.now)
        smoothness.went(at: lastPlay)
        guard isReady else { return }
        if there?.moves == false { there?.since = Self.now }
        player.defaultRate = Float(choices.speed)
        player.rate = Float(choices.speed)
        report(.paused(false))
        updateWaiting()
    }

    func pause() {
        choices.playing = false
        guard isReady else { return }
        player.pause()
        report(.paused(true))
        showPicture()       // a television that stands still
        updateWaiting()
    }

    // MARK: Picture by picture

    func step(_ way: Int) {
        guard isReady, player.currentItem != nil else { return }
        stepsLeft += way
        if !isSeeking { takeSteps() }
    }

    /// `AVPlayerItem.step` moves nothing in a film that comes in pieces, which is everything that PPRemux reads. So this goes to the middle of the
    /// picture that is wanted, where no rounding of its time can lead to the one beside it.
    private func takeSteps() {
        let steps = Double(stepsLeft), picture = 1 / (framesPerSecond > 0 ? framesPerSecond : 24), now = player.currentTime().seconds
        stepsLeft = 0
        guard steps != 0, now.isFinite else { return }
        // What draws the film knows where its picture begins. After a step the place is in the middle of one already, and the picture may still be on its way.
        let isInMiddle = steppedTo.map { abs($0 - now) < picture / 4 } ?? false
        let start = isInMiddle ? nil : effects?.shownAt.flatMap { abs($0 - now) < picture * 2 ? $0 + picture / 2 : nil }
        let last = length > 0 ? max(picture / 2, length - picture / 2) : .infinity
        let target = min(max(picture / 2, (start ?? now) + steps * picture), last)
        move(to: target, exact: true, isStep: true)
        steppedTo = target
    }

    // MARK: Pictures to keep

    /// As it is shown, if anything is drawn over the film. Otherwise the film's own.
    func takePicture(to file: URL, _ done: @escaping (Bool) -> Void) {
        let isTaken = effects?.takePicture { [weak self] picture in
            guard let picture else { return self?.takePlainPicture(to: file, done) ?? done(false) }
            Task { @MainActor in done(await PictureFormat.write(picture, to: file)) }
        } ?? false
        if !isTaken { takePlainPicture(to: file, done) }
    }

    /// Apple's player hands out pictures only to someone who asks beforehand, so this asks for a moment. HDR stays HDR in a
    /// HEIC file, and comes out as SDR in all others, because that is what everything that opens them expects.
    private func takePlainPicture(to file: URL, asSDR: Bool = false, _ done: @escaping (Bool) -> Void) {
        guard isReady, hasPicture, let current = player.currentItem else { return done(false) }
        let keepsHDR = isHDR && !asSDR && PictureFormat(file: file) == .heic
        var settings: [String: Any] = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA]
        // Asked of an ordinary film too, this would leave the colours of old television as they are and call them new ones.
        if keepsHDR {
            settings[kCVPixelBufferPixelFormatTypeKey as String] = kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
            settings[AVVideoColorPropertiesKey] = [
                AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_2020,
                AVVideoTransferFunctionKey: AVVideoTransferFunction_SMPTE_ST_2084_PQ,
                AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_2020,
            ]
        } else if isHDR {
            settings[AVVideoColorPropertiesKey] = [
                AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
                AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2,
            ]
        }
        let output = AVPlayerItemVideoOutput(outputSettings: settings)
        Task { @MainActor in
            // Someone who has just moved the film wants the picture that it moves to.
            for _ in 1...100 where isSeeking { try? await Task.sleep(for: .milliseconds(50)) }
            guard !isSeeking, player.currentItem === current else { return done(false) }
            current.add(output)
            // A film that stands still draws no new picture by itself.
            if player.rate == 0 { await player.seek(to: current.currentTime(), toleranceBefore: .zero, toleranceAfter: .zero) }
            var picture: CVPixelBuffer?
            for _ in 1...60 where picture == nil {
                try? await Task.sleep(for: .milliseconds(50))
                picture = output.copyPixelBuffer(forItemTime: current.currentTime(), itemTimeForDisplay: nil)
            }
            current.remove(output)
            guard let picture else { return done(false) }
            let film = Self.upright(CIImage(cvPixelBuffer: picture), by: turn)
            if keepsHDR {
                let isThere = await Task.detached(priority: .userInitiated) { () -> Bool in
                    let quality = [CIImageRepresentationOption(rawValue: kCGImageDestinationLossyCompressionQuality as String): PictureFormat.heic.quality ?? 1]
                    guard let colours = CGColorSpace(name: CGColorSpace.itur_2100_PQ) else { return false }
                    return (try? CIContext().writeHEIF10Representation(of: film, to: file, colorSpace: colours, options: quality)) != nil
                }.value
                return isThere ? done(true) : takePlainPicture(to: file, asSDR: true, done)
            }
            let drawn = await Task.detached(priority: .userInitiated) { () -> CGImage? in
                CGColorSpace(name: CGColorSpace.sRGB).flatMap { CIContext().createCGImage(film, from: film.extent, format: .RGBA8, colorSpace: $0) }
            }.value
            guard let drawn else { return done(false) }
            done(await PictureFormat.write(drawn, to: file))
        }
    }

    func setSpeed(_ speed: Double) {
        choices.speed = speed
        if isMKV { player.currentItem?.preferredForwardBufferDuration = loadsAhead }
        guard isReady else { return }
        player.defaultRate = Float(speed)
        if choices.playing { player.rate = Float(speed) }
        effects?.speedChanged()
    }

    func setKeepsVoices(_ on: Bool) {
        choices.keepsVoices = on
        player.currentItem?.audioTimePitchAlgorithm = Self.pitch(on)
    }

    private static func pitch(_ keepsVoices: Bool) -> AVAudioTimePitchAlgorithm { keepsVoices ? .timeDomain : .varispeed }

    func seek(to target: TimeInterval, exact: Bool) { move(to: target, exact: exact) }
    func skip(to target: TimeInterval) { move(to: target, exact: true, isSkip: true) }

    private func move(to target: TimeInterval, exact: Bool, isSkip: Bool = false, isStep: Bool = false) {
        guard isReady, let current = player.currentItem, current.status == .readyToPlay else {
            // It is opening again by itself, and goes there then.
            if !isReady, item != nil, !isStep {
                (place, isMoved) = (max(0, target), true)
                remux?.near = place
            }
            return
        }
        (stepsLeft, steppedTo) = (0, nil)
        // Right at the end there is no picture to land on, and no end to reach.
        let target = length > 1 && !isStep ? min(target, length - 0.5) : target
        // The picture beside this one is wanted, and no other will do.
        let loaded = isStep || current.loadedTimeRanges.contains { $0.timeRangeValue.containsTime(Self.time(target)) }
        let slack = Self.slack(from: player.currentTime().seconds, to: target, exact: exact, loaded: loaded, isSkip: isSkip)
        hasEnded = false
        landing = nil
        seekTicket += 1
        let ticket = seekTicket
        isSeeking = true
        place = target
        remux?.near = target
        (lastMove, lastTurn) = (Self.now, Self.now)
        updateWaiting()
        effects?.speedChanged()
        player.seek(to: Self.time(target), toleranceBefore: Self.time(slack.before), toleranceAfter: Self.time(slack.after)) { [weak self] _ in
            DispatchQueue.main.async {
                guard let self, self.seekTicket == ticket else { return }
                self.isSeeking = false
                self.smoothness.went(at: Self.now)
                self.inHand.starts(at: Self.now)
                // If the film ended while it was moved, Apple's player stopped.
                if self.choices.playing, self.player.rate == 0 { self.player.rate = Float(self.choices.speed) }
                self.updateWaiting()
                if self.hasPicture { self.report(.picture) } else { self.showPicture() }
                self.moved()
                guard isStep || self.stepsLeft != 0 else { return }
                self.effects?.speedChanged()
                self.takeSteps()
            }
        }
    }

    /// How far beside the place it may land. Finding the exact frame outside what is loaded can take 20 seconds. Many films have a keyframe only
    /// every 10.4 seconds. After the place it would miss what somebody went there for, so only a skip forward may do that, by a little.
    static func slack(from: TimeInterval, to: TimeInterval, exact: Bool, loaded: Bool, isSkip: Bool = false) -> (before: TimeInterval, after: TimeInterval) {
        if loaded { return (0, 0) }
        let before = min(exact ? 5 : 11, abs(to - from) / 2)
        return (before, isSkip && to > from ? min(2, before) : 0)
    }

    /// Four times a second while it plays, and after anything that moves it.
    private func moved() {
        guard isReady, !isSeeking, !hasEnded else { return }
        let now = player.currentTime().seconds
        guard now.isFinite else { return }
        if comesBack(from: now) { return }
        movedThere(from: place, to: now)
        if now != place, hasPicture { lastMove = Self.now }
        place = now
        if hasPicture { smoothness.plays(at: now) }
        if inHand.looks(at: Self.now) { inHand.has(loadedEnd - now, at: Self.now) }
        watchServer()
        remux?.near = now
        report(.time(now, duration: length, buffered: loadedEnd))
    }

    private func gotMore() {
        if !isMKV, !playsUnseen { lastMove = Self.now }
        guard isReady, player.timeControlStatus != .playing else { return }
        moved()
        // The converter's pieces come in bursts, and Apple's player goes on waiting with plenty at hand.
        if isMKV, !isSeeking, player.timeControlStatus == .waitingToPlayAtSpecifiedRate, loadedEnd - place >= 8 {
            player.playImmediately(atRate: Float(choices.speed))
        }
    }

    /// Something other than the viewer's controls played or paused it.
    private func rateChanged() {
        effects?.speedChanged()
        let playing = player.rate != 0
        if hasEnded, playing, inWindow {
            hasEnded = false
            report(.ready)
        }
        guard isReady, !hasEnded, playing != choices.playing else { return }
        // The small window has buttons of its own. After it closes it repeats the last one, against what was chosen since.
        if inWindow || player.isExternalPlaybackActive || !playing && (Self.now - lastPlay > 1 || length - place < 1) {
            choices.playing = playing
            report(.paused(!playing))
            showPicture()
            updateWaiting()
        } else {
            player.rate = choices.playing ? Float(choices.speed) : 0
        }
    }

    /// A picture can't go on out of sight. The small window may still open by itself, just after the app has gone.
    private func leftApp() { pauseUnseen(after: window == nil ? 0 : 1) }

    private func pauseUnseen(after wait: TimeInterval) {
        let attempt = self.attempt
        DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in
            guard let self, self.attempt == attempt, self.isReady, self.choices.playing, !self.inWindow, !self.player.isExternalPlaybackActive,
                  Device.appIsAway else { return }
            self.pause()
        }
    }

    private func end() {
        guard isReady, !isSeeking else { return }
        // The stream broke off, and everything that came in before has played.
        if remux?.live == true, remux?.cutOff == true { return giveUp(isCut: true) }
        hasEnded = true
        choices.playing = false
        report(.paused(true))
        updateWaiting()
        report(.ended)          // last, because it can open the film again
    }

    private var length: TimeInterval {
        guard let seconds = player.currentItem?.duration.seconds, seconds.isFinite else { return 0 }
        return seconds
    }

    /// Until where it can play on from here.
    private var loadedEnd: TimeInterval {
        let ranges = player.currentItem?.loadedTimeRanges.map(\.timeRangeValue) ?? []
        return ranges.first { $0.start.seconds <= place + 0.5 && place <= $0.end.seconds }?.end.seconds ?? place
    }

    // MARK: Waiting and failing

    private func updateWaiting() {
        let stands = hasPicture && !isSeeking && choices.playing && !hasEnded && player.timeControlStatus == .waitingToPlayAtSpecifiedRate
        smoothness.waits(stands, at: Self.now)
        noteStandstill(stands)
        let waiting = !hasPicture || isSeeking
            || choices.playing && !hasEnded && player.timeControlStatus == .waitingToPlayAtSpecifiedRate
        guard waiting != isWaiting else { return }
        isWaiting = waiting
        lastMove = Self.now
        watchdog?.invalidate()
        watchdog = waiting ? Timer.scheduledTimer(withTimeInterval: 3, repeats: true) { [weak self] _ in self?.checkStall() } : nil
        report(.waiting(waiting))
    }

    /// There is sound, but no picture yet. Soon that means there won't be one. A television is looked after by itself, see `lookThere`.
    private var playsUnseen: Bool { isReady && !hasPicture && !onTelevision && player.timeControlStatus == .playing }

    /// It played before, the link is well, and still it waits without asking for anything.
    private var standsStill: Bool { hasPicture && isMKV && remux.map { !$0.asking && !$0.cutOff && !$0.arriving } ?? false }

    /// Nothing says that a wait is hopeless, so this looks now and then while it lasts.
    private func checkStall() {
        guard isElsewhere || Device.appIsActive else {
            lastMove = Self.now
            return
        }
        watchServer()
        let limit: TimeInterval = if remux?.cutOff == true { 0 }
            else if playsUnseen { 5 }
            else if item?.magnet != nil { hasPicture ? .infinity : 120 }        // people come and go
            else if remux?.arriving == true { 60 }
            // The converter goes on asking, also at a new link. To begin again would throw away what is on its way.
            else if asksAgain, hasShown { 45 }
            // It can need a while to come for the film, and may ask for a code first.
            else if opensForTelevision { 30 }
            else if standsStill { 8 }
            else if isMKV, hasShown, !hasPicture, !askedAgain { 6 }
            else { 15 }
        guard Self.now - lastMove > limit else { return }
        // It played before and nothing comes in any more, so it isn't the film.
        giveUp(isCut: hasPicture && loadedEnd - place < 1 && remux?.arriving != true, isStuck: !playsUnseen)
    }

    /// - Parameter isStuck: nothing happened for too long, so there is no time left to try another way.
    /// - Parameter why: for PlayerLog, where nothing else says it.
    private func giveUp(_ error: Error? = nil, isCut: Bool = false, isStuck: Bool = false, because why: String? = nil) {
        let state = ["stuck": isStuck, "cut": isCut, "converted": isMKV, "ready": isReady, "seen": hasPicture, "seen before": hasShown && !hasPicture].filter(\.value).keys.sorted()
        let reported = player.currentItem?.errorLog()?.events.last.map { "\($0.errorDomain) \($0.errorStatusCode)" }
        let reasons: [String] = [why, error.map { PlayerLog.words($0) }, reported, hasPicture ? nil : remux?.made, door?.heard.words].compactMap { $0 }
        PlayerLog.note("Apple’s player gave up: " + ([PlayerLog.words(reading), "at \(Int(place)) s"] + (hasPicture ? [] : [opening.words]) + state + reasons).joined(separator: ", "))
        let isCut = isCut || remux?.cutOff ?? (Self.isConnection(error) && (!onTelevision || there?.moves == true))
        if !isCut, asksLess(after: error, isStuck: isStuck) { return }
        // The door has this device's address, which is gone once it leaves the Wi-Fi. The film itself may still be there.
        if door != nil, remux?.cutOff != true, abs(place - doorClosedAt) > 10 {
            doorClosedAt = place
            stop()
            begin()
            return
        }
        // Many changes at once can leave it waiting for something that nobody asks for. It goes on when it begins again there.
        if isStuck, standsStill, abs(place - stoodStillAt) > 10 {
            stoodStillAt = place
            stop()
            begin()
            return
        }
        // Nothing helped, or Apple's player has given up in the middle because pieces failed to come. Before the viewer hears about it, the
        // film begins once more at this place. If it is the film's fault, that happens again right there, and then it is over.
        if isStuck ? item?.magnet == nil : error != nil, isMKV, hasPicture, !isCut, beganAnew < 6, abs(place - beganAnewAt) > 10 {
            beganAnewAt = place
            beganAnew += 1
            stop()
            begin()
            return
        }
        // It has shown this film, so it needs another connection, and not another way or another player.
        if !isCut, hasShown, !hasPicture {
            stop()
            guard askedAgain else {
                askedAgain = true
                return begin()
            }
            return report(.lostTouch)
        }
        if !isCut, !isStuck, !hasPicture, !isMKV, !reading.isPlaylist { return repack() }
        if !isCut, !hasPicture, !flat, remux?.raised == true {
            flat = true
            stop()
            begin()
            return
        }
        // It didn't like how the film was described. That says little about whether it can play it.
        if !isCut, !isStuck, !hasPicture, isMKV, !unnamed, Self.isRefusal(error) {
            unnamed = true
            stop()
            begin()
            return
        }
        // Whoever asked for this player would rather have a picture that is stored again than another player.
        // A decoder that few films need can have its limits.
        if !isCut, !isStuck, !hasPicture, isMKV, patient || reading.isDeepH264, !redraws, !reading.isRedrawn { return repack(redraws: true) }
        // The other player can't send a picture at all.
        if onTelevision, !isCut { return leaveTelevision(because: .refused) }
        let message = hasPicture ? PlaybackFailure.cutOff : PlaybackFailure.message(for: "loading")
        stop()
        report(isCut ? .failed(message) : .handsOver)
    }

    // MARK: Televisions

    func setAirPlays(_ on: Bool) {
        guard on != choices.airPlays else {
            if on, isNameless, SystemPlayback.television != nil {
                isNameless = false
                if there?.moves != true { useWhatIsKnown() }
            }
            return
        }
        choices.airPlays = on
        isNameless = on && SystemPlayback.television == nil
        (staysHome, refusedFile, isAppleTV) = (false, false, false)
        step = on ? rememberedStep : .full
        sentAt = Self.now
        if on { PlayerLog.note("AirPlay was chosen for \(PlayerLog.words(reading))") } else { comeHome() }
    }

    /// The model opens the film again if the open list was made for the one before.
    func changedTelevision() {
        guard choices.airPlays else { return setAirPlays(true) }
        PlayerLog.note("Another television was chosen for \(PlayerLog.words(reading))")
        (staysHome, refusedFile, isAppleTV, isNameless) = (false, false, false, false)
        sentAt = Self.now
        if !isLocal { player.allowsExternalPlayback = mayLeave }
        // Apple's player may not say that it went from one to the other.
        if onTelevision { watchThere() }
        useWhatIsKnown()
    }

    /// Begins with what worked on this television before. The model opens the film again where the open list is another one.
    private func useWhatIsKnown() {
        step = rememberedStep
        if onTelevision, isMP4, takesNoFiles { repack(redraws: isTooDeepThere) }
    }

    private func watchThere() {
        there = There(since: Self.now, seen: Self.now)
        thereWatch?.invalidate()
        thereWatch = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in self?.lookThere() }
    }

    /// The television chosen now takes a film like this only from the converter.
    private var takesNoFiles: Bool { TelevisionMemory().refusesFile(for: SystemPlayback.television, TelevisionMemory.kind(of: reading)) }

    private var rememberedStep: TelevisionStep {
        let step = TelevisionMemory().step(for: SystemPlayback.television, TelevisionMemory.kind(of: reading))
        return step == .simple && isMKV && !simplifies ? .plain : step
    }

    var opensForTelevision: Bool { door != nil && !hasPicture || there?.moves == false }

    /// What was made for a television without much is less than this device can show.
    private func comeHome() {
        // It may still be opening.
        guard served > TelevisionStep.full.rawValue, remux != nil || player.currentItem != nil, !hasEnded else { return }
        beginAgain()
    }

    private func televisionChanged() {
        guard player.isExternalPlaybackActive != onTelevision else { return }
        if !onTelevision {
            // The player can say so before the sound session does.
            setAirPlays(true)
            if wantsConverterThere || isTooDeepThere || isMP4 && takesNoFiles { return repack(redraws: isTooDeepThere) }
        }
        let now = Self.now
        if onTelevision {
            noteTelevision()
            if there?.moves == false { letGoAt = now }
            lookAtHome()
        } else { PlayerLog.note("A television took the film after \(Self.seconds(now - max(sentAt, lastTurn))) s, \(isLocal ? "through the door" : "from its own address")\(served > 0 ? ", step \(served)" : "")") }
        onTelevision.toggle()
        if onTelevision { watchThere() } else {
            there = nil
            thereWatch?.invalidate()
            thereWatch = nil
        }
        landing = length > 0 ? (place, now) : nil
        subtitlesCame()
        lastPlay = now
        lastMove = now
        report(.television(onTelevision))
        tellWays()
        placeEffects()
        showSubtitles()
        showPicture()
    }

    /// Another speaker may have been chosen, or a television with less to ask for.
    private func lookAtHome() {
        let attempt = self.attempt
        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in
            guard let self, self.attempt == attempt, !self.onTelevision, self.choices.airPlays, !self.staysHome else { return }
            self.step = self.rememberedStep
            if self.step.rawValue < self.served { self.comeHome() }
        }
    }

    /// Apple's player counts on a little before a television has anything, so only seconds that really passed say that it plays.
    private var isShownThere: Bool { there?.moves == true || !choices.playing }

    private func movedThere(from: TimeInterval, to now: TimeInterval) {
        guard var there, player.timeControlStatus == .playing, now > from, now - from < 2 else { return }
        let moved = there.moves
        there.played += min(now - from, 0.5)        // not a jump
        if there.played >= 30, !there.isKept {
            there.isKept = true
            let route = SystemPlayback.television, kind = TelevisionMemory.kind(of: reading)
            if isMKV, served == step.rawValue { TelevisionMemory().keep(step, for: route, kind) }
            if isMKV, refusedFile { TelevisionMemory().keepRefusedFile(for: route, kind) }
        }
        self.there = there
        guard there.moves, !moved else { return }
        thereWatch?.invalidate()
        thereWatch = nil
        PlayerLog.note("It moves on the television after \(Self.seconds(Self.now - there.since)) s" + (door.map { ", " + $0.heard.words } ?? ""))
        showPicture()
        updateWaiting()
    }

    /// While it goes over, Apple's player sometimes says that it is at the beginning, and stays there.
    private func comesBack(from now: TimeInterval) -> Bool {
        guard let landing else { return false }
        guard Self.now - landing.at < 5 else {
            self.landing = nil
            return false
        }
        guard abs(now - landing.place) > 15 else { return false }
        PlayerLog.note("It was at \(Int(now)) s after the change, and goes back to \(Int(landing.place)) s")
        move(to: landing.place, exact: true)
        return true
    }

    /// Whether the film gets anywhere on the television. A receiver that plays nothing often says nothing either.
    private func lookThere() {
        guard var there, !there.moves, isReady else { return }
        let now = Self.now
        if now - there.seen > 6 || !choices.playing { there.since = now }
        there.seen = now
        self.there = there
        switch sight(hasError: false).verdict {
        case .wait: break
        case .unreachable: miss()
        case .refused: tryLess("it doesn’t begin to move there")
        }
    }

    private func sight(hasError: Bool) -> TelevisionSight {
        let heard = door?.heard, seconds = there.map { Self.now - $0.since } ?? 0
        return TelevisionSight(seconds: seconds, hasDoor: door != nil, visits: heard?.visits ?? 0, askedForPicture: heard?.askedForPicture ?? false,
                               quiet: min(seconds, Self.now - (heard?.askedAt ?? -.infinity)), hasError: hasError,
                               isStuck: remux.map { $0.cutOff || $0.silent > 3 } ?? false, isLoading: remux.map { $0.asking || $0.arriving } ?? (item?.magnet != nil))
    }

    /// Whether this is about a television, which then gets something else or nothing at all. What one can't play says nothing about this device.
    private func asksLess(after error: Error?, isStuck: Bool) -> Bool {
        guard choices.airPlays, !staysHome, player.allowsExternalPlayback else { return false }
        if let door, !hasPicture, !onTelevision, door.heard.visits + door.heard.own == 0, door.isWhereItWas {
            // Not even this device got through it, as when a VPN or a setting keeps the app from the network.
            miss()
            return true
        }
        let trouble = TelevisionTrouble(hasMoved: onTelevision ? there?.moves != false : Self.now - letGoAt >= 5, isItsOwnFile: onTelevision && isMP4 && !isLocal,
                                        hasError: error != nil, isStuck: isStuck, isRefusal: Self.isTelevisionsRefusal(error), isConnection: Self.isConnection(error))
        guard trouble.isTelevisions else { return false }
        switch sight(hasError: true).verdict {
        case .wait: return false
        case .unreachable: miss()
        case .refused: tryLess(error == nil ? "it stands still there" : "it refuses the film", saysMore: !Self.isConnection(error))
        }
        return true
    }

    /// Nobody came through the door. After a change of Wi-Fi it leads nowhere, and a new one helps.
    private func miss() {
        if door?.isWhereItWas == false { beginAgain() } else { leaveTelevision(because: .unreachable) }
    }

    /// The next version that asks less of a television. A film that it was to fetch by itself comes from this device first.
    /// - Parameter saysMore: whether the next film like it needs this too. It doesn't when the television couldn't get to this one's own address.
    private func tryLess(_ why: String, saysMore: Bool = true) {
        guard door?.isWhereItWas != false else { return beginAgain() }
        let heard = door.map { ", " + $0.heard.words } ?? ""
        // Out of sight the system would let the app sleep before the film is open again.
        if Device.appIsAway { Device.finishesOpening(true) }
        if isMP4 {
            PlayerLog.note("The television gets it from this device now, because \(why)\(heard)")
            // A television on which it has moved takes such films, whatever went wrong afterwards.
            refusedFile = saysMore && there?.moves != true
            return repack(redraws: isTooDeepThere)
        }
        guard isMKV, let next = step.next(canSimplify: simplifies) else { return leaveTelevision(because: .refused, heard) }
        PlayerLog.note("The television gets step \(next.rawValue) now, because \(why)\(heard)")
        step = next
        beginAgain()
    }

    private func leaveTelevision(because problem: TelevisionProblem, _ heard: String? = nil) {
        PlayerLog.note("The film leaves the television, \(problem)\(heard ?? door.map { ", " + $0.heard.words } ?? "")")
        staysHome = true
        step = .full
        report(.leavesTelevision(problem))
        beginAgain()
    }

    private var ways: TelevisionWays {
        guard onTelevision, !staysHome else { return TelevisionWays() }
        return TelevisionWays(simpler: isMP4 || isMKV && step.next(canSimplify: simplifies) != nil, full: isMKV && step != .full)
    }

    private func tellWays() {
        guard ways != toldWays else { return }
        toldWays = ways
        report(.televisionWays(ways))
    }

    func tryTelevision(simpler: Bool) {
        guard isReady, onTelevision, simpler ? ways.simpler : ways.full else { return }
        // Nothing leads back from there to the MP4 itself, so a tap counts for this film alone.
        if simpler { return tryLess("the viewer sees or hears nothing there", saysMore: !isMP4) }
        PlayerLog.note("The viewer wants the full version on the television again")
        step = .full
        TelevisionMemory().keep(.full, for: SystemPlayback.television, TelevisionMemory.kind(of: reading))
        beginAgain()
    }

    /// For PlayerLog, once the film is no longer there.
    private func noteTelevision() {
        guard let there else { return }
        if door?.heard.isAppleTV == true { isAppleTV = true }
        PlayerLog.note("The television had the film for \(Self.seconds(Self.now - there.since)) s and played \(Int(there.played)) s of it" + (door.map { ", " + $0.heard.words } ?? ""))
    }

    /// Many televisions are reported to freeze when the sound changes in the middle. There the film opens again with it.
    private var changesSoundThere: Bool { !onTelevision || isAppleTV || door?.heard.isAppleTV == true }

    /// An error of Apple's player that only the way to a television has.
    static func isTelevisionsRefusal(_ error: Error?) -> Bool {
        var next = error as NSError?
        while let one = next {
            if one.domain == AVFoundationErrorDomain, one.code == -11870 { return true }
            next = one.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return false
    }

    private static func seconds(_ time: TimeInterval) -> String { time.formatted(.number.precision(.fractionLength(1)).locale(Locale(identifier: "en"))) }

    /// "Cannot open", because of the codecs that the playlist names.
    static func isRefusal(_ error: Error?) -> Bool {
        var next = error as NSError?
        while let one = next {
            if one.domain == "CoreMediaErrorDomain", one.code == -15517 { return true }
            next = one.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return false
    }

    /// The connection broke, which says nothing about the film.
    static func isConnection(_ error: Error?) -> Bool {
        var next = error as NSError?
        while let one = next {
            if one.domain == NSURLErrorDomain, connectionErrors.contains(one.code) { return true }
            next = one.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return false
    }

    private static let connectionErrors = [NSURLErrorNotConnectedToInternet, NSURLErrorNetworkConnectionLost, NSURLErrorTimedOut,
                                           NSURLErrorCannotConnectToHost, NSURLErrorCannotFindHost, NSURLErrorDNSLookupFailed]

    // MARK: Sound and subtitles

    func selectAudio(_ id: Int) {
        choices.audio = id
        guard isReady, let current = player.currentItem else { return }
        sound = id - 1
        if isMKV, !changesSoundThere { return beginAgain() }
        if applySound(to: current) { reportTracks() } else { giveUp(because: "that sound isn’t there") }
    }

    private var firstSound: Int {
        if let id = choices.audio, id <= sounds.count { return id - 1 }
        return wish.sound(among: sounds.map(\.label)) ?? 0
    }

    /// False when Apple's player can't play this one.
    private func applySound(to current: AVPlayerItem) -> Bool {
        // Apple's player offers a sound even for a converted film that never had any.
        if isMKV, sounds.isEmpty { return true }
        guard let audible, !audible.options.isEmpty else { return true }
        let place = remux?.audioOption(for: sound) ?? sound
        guard audible.options.indices.contains(place) else { return false }
        let option = audible.options[place]
        if current.currentMediaSelection.selectedMediaOption(in: audible) != option { current.select(option, in: audible) }
        return true
    }

    func selectSubtitles(_ id: Int) {
        choices.subtitles = id
        guard isReady else { return }
        if id != subtitles {
            places = SubtitlePlaces()
            // Elsewhere nothing of ours is drawn, so no file is fetched either.
            loading = id > texts.count && !isElsewhere && files.indices.contains(id - texts.count - 1) && !files[id - texts.count - 1].url.isFileURL ? id : nil
        }
        subtitles = id
        if id == 0 || id == second { second = 0 }
        if onTelevision, wantsConverterThere { return repack() }
        if onTelevision, id > 0 { tellOfNoSubtitles() }
        styleSubtitles()
        showSubtitles()
        reportTracks()
    }

    private func tellOfNoSubtitles() {
        if served > TelevisionStep.full.rawValue { report(.notice(tr("The simpler version for this television has no subtitles."))) }
    }

    private func subtitlesCame() {
        guard loading != nil else { return }
        loading = nil
        if isReady { reportTracks() }
    }

    func selectSecondSubtitles(_ id: Int) {
        choices.secondSubtitles = id
        guard isReady else { return }
        let isPossible = id == 0 || isMKV || id > texts.count
        if !isPossible, isMP4 { return repack() }
        if !isPossible { report(.notice(tr("Below others, this film can only show subtitles from a file."))) }
        second = isPossible ? id : 0
        styleSubtitles()
        showSubtitles()
        reportTracks()
    }

    func hideSubtitles(_ hidden: Bool) {
        hidesSubtitles = hidden
        showSubtitles()
    }

    func addSubtitles(_ subtitles: [PlayerItem.Subtitle]) {
        choices.addedSubtitles += subtitles
        if isReady { reportTracks() }
    }

    func setSubtitleLook(_ look: SubtitleLook) {
        choices.subtitleLook = look
        player.currentItem?.textStyleRules = look.appleRules
        captions?.brightness = isHDR ? look.brightness : 1
        styleSubtitles()
        showSubtitles()
    }

    func setCovered(_ part: Int) {
        choices.covered = part
        guard isUpright != nil else { return }
        styleSubtitles()
        if second > 0 { showSubtitles() }
    }

    private func styleSubtitles() {
        remux?.hidesSounds = SubtitleSettings.hidesSounds()
        isUpright = nil
        placeSubtitles()
    }

    func setSound(_ look: SoundLook) {
        guard look != choices.sound else { return }
        let changes = look.changesSound || choices.sound.changesSound
        choices.sound = look
        remux?.setSound(look.engine, delay: look.delay)
        PPSound.look = look.engine
        guard isReady, let current = player.currentItem else { return }
        shapeSound(of: current)
        soundTurn += 1
        guard isMKV || isMP4 && movesSound(look) || onTelevision && wantsConverterThere else { return }
        // Apple's player loads the sound again for it, so not for every step on the way.
        let turn = soundTurn, attempt = self.attempt
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
            guard let self, self.soundTurn == turn, self.attempt == attempt, let current = self.player.currentItem else { return }
            guard self.isMKV else { return self.repack() }
            // The list for a television has only what was wanted when it was written.
            if changes, let remux = self.remux, remux.canShape(self.sound), self.served > 0 && !remux.offersSound || !self.changesSoundThere { return self.beginAgain() }
            _ = self.applySound(to: current)
        }
    }

    /// The sound of a playlist or of a film that is stored on its side can be changed on its way out, but not moved to another time. The
    /// converter does that with every other film's.
    func canPlay(_ look: SoundLook) -> Bool {
        guard look.changesSound else { return true }
        return isMKV ? sounds.isEmpty || remux?.canShape(sound) ?? true : isMP4 && !reading.isTurned || look.delay == 0
    }

    private func shapeSound(of current: AVPlayerItem) {
        let look = choices.sound
        let formats: AVAudioSpatializationFormats = look.spatial ? .monoStereoAndMultichannel : .multichannel
        if current.allowedAudioSpatializationFormats != formats { current.allowedAudioSpatializationFormats = formats }
        guard !isMKV else { return }
        PPSound.look = look.engine
        // It costs what is overhead, so only while there is something to do.
        let isShaped = look.clearsVoices || look.night || look.evens || look.bass || look.boost > 0 || listens
        guard isShaped != (current.audioMix != nil) else { return }
        current.audioMix = isShaped ? PPSound.mix(for: current.tracks.compactMap(\.assetTrack), ear: ear) : nil
    }

    func setSubtitleTiming(_ timing: SubtitleTiming) {
        choices.subtitleTiming = timing
        places = SubtitlePlaces()
        remux?.captionDelay = timing.delay
        remux?.captionRate = timing.rate
        if onTelevision, wantsConverterThere {
            // It is moved in many small steps.
            timingTurn += 1
            let turn = timingTurn, attempt = self.attempt
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
                guard let self, self.timingTurn == turn, self.attempt == attempt, self.onTelevision, self.wantsConverterThere else { return }
                self.repack()
            }
            return
        }
        // Apple's player only asks again for lines it already has once they have been off.
        if isElsewhere, isMKV, let legible, legible.allowsEmptySelection { player.currentItem?.select(nil, in: legible) }
        showSubtitles()
    }

    /// Neither a television nor the small window gets these, only the file as a whole.
    func setSubtitlePlaces(_ places: SubtitlePlaces) {
        guard places != self.places else { return }
        self.places = places
        showSubtitles()
    }

    /// Only an MKV's. It is read some time ahead of what plays.
    func canLearnLines(of id: Int) -> Bool { isMKV && remux != nil && texts.indices.contains(id - 1) }
    var knowsLinesAhead: Bool { isMKV }

    func learnLines(of id: Int, _ tell: @escaping ([Double]) -> Void) {
        guard canLearnLines(of: id), let remux else { return tell([]) }
        DispatchQueue.global(qos: .utility).async {
            let starts = remux.lineStarts(of: id - 1).map(\.doubleValue)
            DispatchQueue.main.async { tell(starts) }
        }
    }

    /// An MKV's sound is known some time ahead. An MP4's has to pass by on its way out, which a list of pieces doesn't let it do.
    var canHear: Bool {
        guard isReady, let current = player.currentItem, !sounds.isEmpty else { return false }
        if isMKV { return remux.map { $0.canShape(sound) && !$0.live } ?? false }
        guard !reading.isPlaylist, !player.isExternalPlaybackActive else { return false }
        // Listening would cost what is overhead.
        return current.audioMix != nil || !(reading.atmos || PPRemux.hasHeight(in: current) || sounds.contains(where: \.hasHeight))
    }

    func learnSound(_ tell: @escaping (Heard) -> Void) {
        guard canHear, let current = player.currentItem else { return tell(ear.heard) }
        let ear = ear
        guard isMKV, let remux else {
            listens = true
            shapeSound(of: current)
            return tell(ear.heard)
        }
        let sound = sound
        DispatchQueue.global(qos: .utility).async {
            remux.hear(sound, with: ear)
            let heard = ear.heard
            DispatchQueue.main.async { tell(heard) }
        }
    }

    func stopLearningSound() {
        guard listens else { return }
        listens = false
        if isReady, let current = player.currentItem { shapeSound(of: current) }
    }

    private var files: [PlayerItem.Subtitle] { (item?.subtitles ?? []) + choices.addedSubtitles }

    private func drawn(_ id: Int) -> SMPVSubtitleChoice? {
        guard id > 0, !isElsewhere else { return nil }
        let choice = SMPVSubtitleChoice()
        if id <= texts.count { choice.embedded = id - 1 } else { choice.file = files[id - texts.count - 1].url }
        // The film's own fit as they are, also beside a file that had to be moved.
        if (id > texts.count) == (subtitles > texts.count) { (choice.delay, choice.rate) = (choices.subtitleDelay, choices.subtitleRate) }
        if id == subtitles, id > texts.count { choice.places = places.data }
        choice.hidden = hidesSubtitles
        return choice
    }

    /// Ours are drawn over the picture, which neither the small window nor a television shows. There Apple's player
    /// shows the film's own, and the files it got with an MKV.
    private func showSubtitles() {
        guard let captions, let current = player.currentItem else { return }
        let isOwn = subtitles > 0 && subtitles <= texts.count
        let below = drawn(second)
        below?.second = true
        below?.height = choices.subtitleLook[isUpright ?? false].rest(isUpright: isUpright ?? false, covered: choices.covered)
        captions.show(drawn(subtitles), second: below)
        // An MP4's own reach us through Apple's player, so those stay selected.
        guard let legible, isMKV || !isOwn || isElsewhere else { return }
        var wanted = subtitles
        if isElsewhere, isMKV, wanted > texts.count + offered {
            // It was found after the film had opened, and takes the spare place.
            let file = files[wanted - texts.count - 1].url
            wanted = texts.count + offered + 1
            // Apple's player only asks again for lines it already has once they have been off.
            if remux?.lent != file, legible.allowsEmptySelection { current.select(nil, in: legible) }
            remux?.lent = file
        }
        let isThere = wanted > 0 && wanted <= texts.count + (isMKV ? offered + 1 : 0)
        let place = isElsewhere && isThere ? remux?.subtitleOption(for: wanted - 1) ?? wanted - 1 : -1
        let all = Self.filmsOwn(legible)
        let option = all.indices.contains(place) ? all[place] : nil
        if option != nil || legible.allowsEmptySelection,
           current.currentMediaSelection.selectedMediaOption(in: legible) != option { current.select(option, in: legible) }
    }

    /// A television gets a file's lines with the film, and what is done to the sound or to the time of the lines, but only from the converter.
    private var wantsConverterThere: Bool {
        isMP4 && isReady && (subtitles > texts.count || choices.sound.changesSound && !reading.isTurned || subtitles > 0 && choices.subtitleTiming != SubtitleTiming())
    }

    /// This device's chip shows ten bits of H.264, but a television decodes what it gets by itself.
    private var isTooDeepThere: Bool { reading.isDeepH264 && !reading.isPlaylist && !reading.isRedrawn && !redraws }

    private func windowChanged(open: Bool) {
        inWindow = open
        subtitlesCame()
        lastPlay = Self.now
        placeEffects()
        showSubtitles()
    }

    /// Without the subtitles that newer systems write down themselves while they listen. They stand among the film's own.
    private static func filmsOwn(_ group: AVMediaSelectionGroup?) -> [AVMediaSelectionOption] {
        (group?.options ?? []).filter { !$0.hasMediaCharacteristic(AVMediaCharacteristic(rawValue: "public.machine-generated")) }
    }

    /// An MP4's own.
    private static func tracks(_ group: AVMediaSelectionGroup?) -> [FilmTrack] {
        filmsOwn(group).map {
            FilmTrack(name: $0.displayName, language: $0.extendedLanguageTag ?? "", usual: $0 == group?.defaultOption,
                      forced: $0.hasMediaCharacteristic(.containsOnlyForcedSubtitles), marked: marks($0), original: $0.hasMediaCharacteristic(.isOriginalContent))
        }
    }

    private static func marks(_ option: AVMediaSelectionOption) -> TrackLabel.Kind {
        if option.hasMediaCharacteristic(.isAuxiliaryContent) { return .commentary }
        if option.hasMediaCharacteristic(.describesVideoForAccessibility) { return .described }
        let isForDeaf = option.hasMediaCharacteristic(.transcribesSpokenDialogForAccessibility) || option.hasMediaCharacteristic(.describesMusicAndSoundForAccessibility)
        return isForDeaf ? .deaf : .dialogue
    }

    /// What can be chosen, with what its tracks are made of. Apple's player lists nothing where there is no choice.
    static func tracks(_ group: AVMediaSelectionGroup?, made tracks: [FilmTrack]) -> [FilmTrack] {
        var choices = self.tracks(group)
        guard !choices.isEmpty else { return Array(tracks.prefix(1)) }
        // Nothing says which track a choice belongs to, but both keep the file's order.
        guard choices.count == tracks.count else { return choices }
        for place in choices.indices {
            choices[place].codec = tracks[place].codec
            choices[place].channels = tracks[place].channels
            choices[place].hasHeight = tracks[place].hasHeight
        }
        return choices
    }

    private func reportTracks() {
        func name(_ track: FilmTrack, _ number: Int) -> String {
            isMKV || track.name.isEmpty ? TrackName.text(title: track.name, language: track.language, codec: Self.codec(track.codec), number: number) : track.name
        }
        // Its codec stands below its name.
        let audio = sounds.enumerated().map { place, track in
            PlayerTrack(id: place + 1, name: isMKV || track.name.isEmpty ? TrackName.text(title: track.name, language: track.language, codec: "", number: place + 1) : track.name,
                        selected: place == sound, label: track.label,
                        sound: TrackSound(codec: track.codec, channels: track.channels, hasHeight: track.hasHeight || remux?.hasHeight(place) == true))
        }
        var all = texts.enumerated().map { PlayerTrack(id: $0 + 1, name: name($1, $0 + 1), selected: $0 + 1 == subtitles, label: $1.label, kind: .of($1.codec)) }
        for file in files {
            let id = all.count + 1
            all.append(PlayerTrack(id: id, name: TrackName.text(title: file.title, language: file.language, codec: "", number: id),
                                   selected: id == subtitles, label: file.label, kind: .of(file.url.pathExtension)))
        }
        for place in all.indices { (all[place].isSecond, all[place].isLoading) = (all[place].id == second, all[place].id == loading) }
        report(.tracks(audio: audio, subtitles: all))
    }

    /// "EAC3" from "A_EAC3", "ASS" from "S_TEXT/ASS", and "wvtt" from "S_MP4/wvtt".
    static func codec(_ name: String) -> String {
        name.replacingOccurrences(of: "^([AS]_)?((TEXT|MP4)/)?", with: "", options: .regularExpression)
    }

    // MARK: Picture

    func setFills(_ fills: Bool) {
        choices.fills = fills
        surface.fills = fills
        #if os(iOS)
        player.externalPlaybackVideoGravity = fills ? .resizeAspectFill : .resizeAspect
        #endif
        followBars()
    }

    func setPicture(_ look: PictureLook) {
        choices.picture = look
        if surface.shape != look.shape.ratio {
            surface.shape = look.shape.ratio
            learnShape()
            followBars()
        }
        effects?.set(look)
    }

    func pictureSettingsChanged() {
        effects?.refresh()
        followBars()
    }

    private func lookForBars() {
        // Its pictures come as they are stored there too.
        guard bars == nil, !reading.isTurned, let current = player.currentItem else { return }
        let next = BarsWatch(current, isDeep: reading.bits > 8) { [weak player] in (player?.rate ?? 0) != 0 }
        next.onChange = { [weak self] in
            guard let self else { return }
            PlayerLog.note($0 == .nothing ? "The film goes up to its edges" : "Black bars: \($0)")
            followBars()
        }
        bars = next
        followBars()
    }

    /// A film whose bars make no difference on this view isn't looked at any longer.
    private func followBars() {
        guard let bars else { return }
        let cuts = PictureSettings.cutsBars
        surface.bars = cuts ? bars.bars : .nothing
        bars.set(on: cuts && !onTelevision && !inWindow && surface.shape == nil && (bars.bars == .nothing || surface.isLarger(without: bars.bars)))
    }

    func showOriginal(_ on: Bool) { effects?.showsOriginal = on }

    var canSplit: Bool { effects?.isDrawing == true }

    func setSplit(_ place: Double?) {
        split = place
        effects?.split = place
    }

    var pictureLoad: PictureLoad? { effects?.load }
    var held: String? {
        let found = [remux.map { "\($0.held >> 20) converted" }, effects?.held].compactMap { $0 }
        return found.isEmpty ? nil : found.joined(separator: ", ")
    }

    /// - Parameter isBack: the app says that it is still away while it comes back.
    private func placeEffects(isBack: Bool = false) {
        followBars()
        effects?.set(away: onTelevision ? .television : inWindow ? .smallWindow : Device.appIsAway && !isBack ? .background : nil)
    }

    private func placed(from old: CGRect) {
        #if os(iOS)
        if let screen = surface.window?.screen { captions?.display = screen }
        #endif
        followBars()
        tellShape()
        placeSubtitles()
        effects?.placed(from: old)
    }

    func setVolume(_ volume: Double) {
        choices.volume = volume
        player.volume = Float(volume * volume * volume)     // the same steps as mpv's
    }

    func fade(to part: Double) { player.volume = Float(pow(choices.volume * part, 3)) }

    func setSmallWindow(open: Bool) { window?.set(open: open) }

    private func learnShape() {
        if reading.isPlaylist, let current = player.currentItem {
            learnSize(of: current)
            effects?.sized(width: reading.width, height: reading.height)
        }
        surface.film = player.currentItem?.presentationSize ?? .zero
        placeSubtitles()
        tellShape()
    }

    private func tellShape() {
        guard let shape, shape != toldShape else { return }
        toldShape = shape
        report(.shape(shape))
    }

    /// How wide the picture is for its height, as it is shown.
    private var shape: Double? {
        if let shape = surface.shape { return shape }
        guard let size = player.currentItem?.presentationSize, size.height > 0 else { return nil }
        // Without bars at its sides it is taller, and the subtitles below it have less room.
        let sides = surface.isLarger(without: surface.bars) ? surface.bars.left + surface.bars.right : 0
        return size.width * (1 - sides) / size.height
    }

    private func placeSubtitles() {
        guard let captions, let current = player.currentItem, let scale = surface.pixelScale else { return }
        let picture = current.presentationSize
        let shape = shape, hasSecond = second > 0
        let upright = SubtitleArea.isUpright(shape: shape, in: surface.bounds.size, fills: choices.fills)
        let look = SubtitleArea.drawn(choices.subtitleLook, shape: shape, in: surface.bounds.size, fills: choices.fills, kind: shownKind), place = look[upright]
        let between = SubtitleArea.between(shape: shape, in: surface.bounds.size, below: surface.below, place: place, hasSecond: hasSecond, fills: choices.fills)
        // Those that can be anywhere have the whole view.
        let area = between != nil ? surface.bounds : SubtitleArea.canvas(shape: shape, in: surface.bounds.size, below: surface.below, place: place,
                                                                       hasSecond: hasSecond, fills: choices.fills)
        if upright != isUpright || between != subtitlesBetween || place.scale != subtitlesScale {
            isUpright = upright
            subtitlesBetween = between
            subtitlesScale = place.scale
            let style = look.engine(isUpright: upright, hasSecond: hasSecond, covered: choices.covered, area: between)
            style.hidesSounds = SubtitleSettings.hidesSounds()
            captions.setStyle(style)
            if hasSecond { showSubtitles() }
        }
        captions.setScreen(area, picture: surface.picture(for: picture), scale: scale,
                           size: CGSize(width: reading.width, height: reading.height), fps: framesPerSecond)
    }

    private var shownKind: SubtitleKind {
        if texts.indices.contains(subtitles - 1) { return .of(texts[subtitles - 1].codec) }
        let file = subtitles - texts.count - 1
        return files.indices.contains(file) ? .of(files[file].url.pathExtension) : .plain
    }

    private var isHDR: Bool { reading.isHDR }

    // MARK: Playback info

    func requestInfo() {
        guard isReady, let current = player.currentItem else { return }
        report(.info([.init(name: tr("Player"), value: tr("Apple’s"))]
            + PlaybackInfo.picture(videoName, reading.width, reading.height, framesPerSecond, range: range) + [
            .init(name: tr("Decoding"), value: reading.isRedrawn ? tr("Software, then stored again for Apple’s player") : tr("Hardware")),
        ] + effectRows + [
            .init(name: tr("Sound"), value: soundName(current)),
            .init(name: tr("Dropped frames"), value: "\(Self.dropped(by: current))"),
            .init(name: tr("Stops to load"), value: smoothness.stopWords),
            .init(name: tr("Downloaded ahead"), value: PlaybackInfo.time(max(0, loadedEnd - place))),
        ]))
    }

    private static func dropped(by item: AVPlayerItem) -> Int { item.accessLog()?.events.reduce(0) { $0 + max(0, $1.numberOfDroppedVideoFrames) } ?? 0 }

    private var effectRows: [PlaybackInfo.Row] {
        guard let effects else { return [] }
        guard let words = effects.words else {
            return (effects.secondWords.map { [.init(name: tr("Second layer"), value: $0)] } ?? []) + (effects.sizingWords.map { [.init(name: "Shaders", value: $0)] } ?? [])
        }
        var rows = [PlaybackInfo.Row(name: "Shaders", value: words)]
        if let load = effects.load {
            rows.append(.init(name: tr("Shader time"), value: String(format: "%.1f of %.0f ms", load.milliseconds, load.limit) + (!load.usesNeuralEngine ? "" : load.engineShare < 1 ? ", " + tr("neural engine \(Int((load.engineShare * 100).rounded()))%") : ", " + tr("neural engine"))))
            if load.skipped + load.late > 0 { rows.append(.init(name: tr("Skipped by shaders"), value: "\(load.skipped)" + (load.late > 0 ? ", " + tr("\(load.late) late") : ""))) }
            if load.stills > 0 { rows.append(.init(name: tr("Pictures that stayed"), value: tr("\(load.stills), drawn once"))) }
            if load.parts > 0 { rows.append(.init(name: tr("Pictures with small changes"), value: tr("\(load.parts), drawn in part"))) }
            if load.stills + load.parts > 0, load.average > 0 { rows.append(.init(name: tr("Shader time on average"), value: String(format: "%.1f ms", load.average))) }
        }
        if let dolby = effects.dolbyWords { rows.append(.init(name: tr("Dolby Vision"), value: dolby)) }
        return rows
    }

    private var videoName: String {
        switch reading.codec {
        case .h264: "H.264"
        case .hevc: "HEVC"
        case .av1: "AV1"
        case .other: ""
        }
    }

    private var range: String {
        if reading.dolbyProfile > 0 { return "Dolby Vision \(reading.dolbyProfile)" }
        return switch reading.light {
        case .pq: "HDR10"
        case .hlg: "HLG"
        case .sdr: "SDR"
        }
    }

    private func soundName(_ current: AVPlayerItem) -> String {
        if isMKV {
            guard !sounds.isEmpty else { return tr("None") }
            let codec = sounds[sound].codec
            return remux?.hasHeight(sound) == true && !choices.sound.changesSound ? TrackSound(codec: codec).height : Self.codec(codec)
        }
        switch PPRemux.sound(of: current) {
        case 0: return tr("None")
        case kAudioFormatEnhancedAC3: return (reading.atmos || PPRemux.hasHeight(in: current)) && current.audioMix == nil ? "Dolby Atmos" : "EAC3"
        case kAudioFormatAC3: return "AC3"
        case kAudioFormatAppleLossless: return "ALAC"
        case kAudioFormatFLAC: return "FLAC"
        case kAudioFormatLinearPCM: return "PCM"
        default: return "AAC"
        }
    }

    // MARK: Small helpers

    private static var now: TimeInterval { ProcessInfo.processInfo.systemUptime }
    private static func time(_ seconds: TimeInterval) -> CMTime { CMTime(seconds: seconds, preferredTimescale: 600) }

    private func report(_ event: PlayerEvent) { delegate?.backend(self, event) }

    /// Apple's player reports changes on any thread.
    private func watch<Object: NSObject, Value>(_ object: Object, _ path: KeyPath<Object, Value>,
                                                _ action: @escaping (AppleBackend) -> Void) -> NSKeyValueObservation {
        let attempt = self.attempt
        return object.observe(path) { [weak self] _, _ in
            DispatchQueue.main.async {
                guard let self, self.attempt == attempt else { return }
                action(self)
            }
        }
    }

    private func observe(_ name: Notification.Name, of object: Any?, _ action: @escaping (AppleBackend, Notification) -> Void) {
        let attempt = self.attempt
        observers.append(NotificationCenter.default.addObserver(forName: name, object: object, queue: .main) { [weak self] note in
            guard let self, self.attempt == attempt else { return }
            action(self, note)
        })
    }
}
