import AVKit
import ImageIO

/// mpv, which plays nearly every file there is.
final class MPVBackend: NSObject, PlayerBackend {
    weak var delegate: PlayerBackendDelegate?
    var view: PlatformView { surface }

    /// The film goes straight from the decoder to this, unless mpv has to draw it. The Mac's mpv always does.
    #if os(macOS)
    private let direct: PPSampleBufferOutput? = nil
    #else
    private let direct: PPSampleBufferOutput? = PPSampleBufferOutput()
    #endif
    private lazy var surface = MPVSurface(direct: direct)
    private(set) var engine: MPVEngine?
    private var closed = false
    /// Chosen before the film's tracks are known.
    private var wantedAudio: Int?
    private var wantedSubtitles: Int?
    /// In the list they come after the film's own subtitles. mpv fetches one only when it is chosen.
    private var files: [PlayerItem.Subtitle] = []
    /// The place in `files` of the one that is shown, or on its way.
    private var shownFile: Int?
    /// The number of the second language, or 0.
    private var second = 0
    private var wantedSecond: Int?
    private var subtitleLook = SubtitleLook()
    private var covered = 0
    private var picture = PictureLook()
    private var smoothsMotion = false
    private var speed = 1.0, keepsVoices = true, subtitleTiming = SubtitleTiming()
    /// What the film is opened with, once the view has a size.
    private var asked = PlayerChoices()
    /// The second language is shown this much later.
    private var secondDelay = 0.0
    /// What was heard of this film.
    private var ear = PPEar(), url: URL?
    /// The film's own subtitles that are followed without being shown, and when their lines began.
    private var learning: Int?, learned: [Double] = []
    /// The engine reads it by itself when it starts.
    private var shownHDR = PictureSettings.hdr.rawValue

    private var window: PictureInPicture?
    private var windowState = SmallWindow.unavailable
    private var reported = SmallWindow.unavailable
    private var windowsSupported = false
    /// The film is moving to the direct output, and the window opens when it is there.
    private var opening = false
    private var openingTurn = 0
    /// Nil until there is a picture.
    private var showsDirectly: Bool?
    private var mustBeDrawn = false

    private var loaded = false
    private var ended = false
    private var paused = false
    private var position: TimeInterval = 0
    private var soundMoves = 0
    private var length: TimeInterval = 0
    /// Where the film began on the small window's clock, when the window last heard.
    private var filmStart: TimeInterval = 0
    /// The small window waits for these when it skips.
    private var landings: [Int: () -> Void] = [:]
    private var lastLanding = 0

    var waits = false {
        didSet { engine?.waits = waits }
    }
    var knowsTracks: Bool { engine?.knowsTracks ?? false }
    var wishes: TrackWishes?

    private func prepare() throws {
        guard engine == nil, !closed else { return }
        let engine = MPVEngine(metalLayer: surface.metal, direct: direct)
        engine.delegate = self
        engine.waits = waits
        PPSound.connect()
        try engine.setup()
        self.engine = engine
        surface.aside = engine.aside
        surface.onResize = { [weak engine] in engine?.layerDidResize() }
        surface.onTurn = { [weak self] in self?.placeSubtitles() }
        #if os(macOS)
        surface.onSight = { [weak engine] in engine?.setOutOfSight(!$0) }
        engine.setOutOfSight(!surface.seen)
        #endif
        Task { @MainActor [weak self] in
            let supported = await PictureInPicture.isSupported.value
            guard let self, !self.closed else { return }
            self.windowsSupported = supported
            self.prepareWindow()
        }
    }

    func open(_ item: PlayerItem, at start: TimeInterval, with choices: PlayerChoices) {
        do { try prepare() } catch {
            report(.failed(tr("The player couldn’t start: \(error.localizedDescription)")))
            return
        }
        wantedAudio = choices.audio
        wantedSubtitles = choices.subtitles
        wantedSecond = choices.secondSubtitles
        second = 0
        files = item.subtitles + choices.addedSubtitles
        shownFile = nil
        loaded = false
        ended = false
        length = 0
        position = start
        // mpv makes its picture for the size of the view.
        surface.look = .init(shape: nil, fills: choices.fills, subtitles: choices.subtitleLook)
        PPSound.forget()
        if url != item.url { (url, ear) = (item.url, PPEar()) }
        asked = choices
        surface.whenSized { [weak self] in
            // A film that was opened ahead may only get its size much later, and then what was changed meanwhile counts.
            guard let engine = self?.engine, let choices = self?.asked else { return }
            engine.trustsServer = choices.trustsServer
            engine.nextSubtitleDelay = choices.subtitleDelay
            engine.nextSubtitleRate = choices.subtitleRate
            engine.nextTracks = self?.chooser(for: choices)
            self?.speed = choices.speed
            self?.subtitleTiming = choices.subtitleTiming
            self?.secondDelay = 0
            self?.learning = nil
            engine.secondSubtitlesHidden = false
            self?.keepsVoices = choices.keepsVoices
            engine.setPlaybackSpeed(choices.speed, pitchCorrected: choices.keepsVoices)
            #if os(macOS)
            self?.setVolume(choices.volume)
            #else
            // It stays as the viewer's mpv.conf has it, unless they changed it here.
            if choices.volume < 1 { self?.setVolume(choices.volume) }
            #endif
            self?.covered = choices.covered
            self?.setSubtitleLook(choices.subtitleLook)
            self?.setFills(choices.fills)
            self?.setSound(choices.sound)
            self?.setPicture(choices.picture)
            engine.loadFile(with: item.url, httpHeaders: item.headers, startPositionSeconds: start)
            if !choices.playing { engine.pause() }
        }
    }

    /// mpv asks before it makes its decoders, so nothing has to change once the film plays.
    private func chooser(for choices: PlayerChoices) -> MPVTrackChooser {
        let files = files, wish = wishes ?? TrackWishes()
        return { [weak self] sounds, texts, sound, shown in
            let wish = wish.now, own = Self.own(texts, without: files), labels = sounds.map(\.label)
            let place = choices.audio.flatMap { id in sounds.firstIndex { $0.trackId == id } } ?? wish.sound(among: labels)
            if let place { sound.pointee = sounds[place].trackId }
            let id = choices.subtitles ?? wish.subtitles(among: own.map(\.label) + files.map(\.label), heard: place.map { labels[$0].language } ?? "")
                .map { $0 + 1 } ?? 0
            shown.pointee = id > 0 && id <= own.count ? own[id - 1].trackId : 0
            // A file is only shown once the film plays.
            if id > own.count { DispatchQueue.main.async { self?.wantedSubtitles = id } }
        }
    }

    func close() {
        closed = true
        landed()
        window?.end()
        window = nil
        engine?.delegate = nil
        engine?.destroy()
        engine = nil
    }

    func play() { engine?.play() }
    func pause() { engine?.pause() }

    func seek(to place: TimeInterval, exact: Bool) {
        // Right at the end mpv shows the last picture and never says that the film has ended.
        let place = length > 1 ? min(place, length - 0.5) : place
        engine?.seek(toSeconds: place, exact: exact)
        ended = false
        position = place
        refreshWindow()
    }

    func step(_ way: Int) { way > 0 ? engine?.frameStepForward() : engine?.frameStepBackward() }

    func takePicture(to file: URL, _ done: @escaping (Bool) -> Void) {
        guard loaded, let engine else { return done(false) }
        // mpv can't write all of them, so the others are made of a PNG file.
        let plain = file.deletingPathExtension().appendingPathExtension(PictureFormat.png.ending)
        engine.captureScreenshot(toPath: plain.path(percentEncoded: false)) { isThere, _ in
            guard isThere, plain != file else { return done(isThere) }
            Task { @MainActor in
                guard let source = CGImageSourceCreateWithURL(plain as CFURL, nil), let picture = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return done(false) }
                let isThere = await PictureFormat.write(picture, to: file)
                try? FileManager.default.removeItem(at: plain)
                done(isThere)
            }
        }
    }

    /// mpv starts its sound over when the headphones change, even while it is paused. That loses up to two seconds of
    /// it, and then a paused film goes on asking for more. A new output, once the change is over, does neither.
    func soundMoved() {
        guard loaded, !ended else { return }
        soundMoves += 1
        let (turn, place, start) = (soundMoves, position, ProcessInfo.processInfo.systemUptime)
        let runs = !paused
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
            guard let self, self.soundMoves == turn, self.loaded, !self.ended else { return }
            self.engine?.reloadSound()
            let passed = runs && !self.paused ? ProcessInfo.processInfo.systemUptime - start : 0
            // Unless the viewer went somewhere else meanwhile.
            if self.length > 1, abs(self.position - place) < 4 { self.seek(to: place + passed, exact: true) }
        }
    }

    func setSpeed(_ speed: Double) {
        self.speed = speed
        asked.speed = speed
        engine?.setPlaybackSpeed(speed, pitchCorrected: keepsVoices)
        refreshWindow()
    }

    func setKeepsVoices(_ on: Bool) {
        keepsVoices = on
        asked.keepsVoices = on
        engine?.setPlaybackSpeed(speed, pitchCorrected: on)
    }

    func setVolume(_ volume: Double) {
        asked.volume = volume
        engine?.setVolumePercent(volume * 100)
    }

    /// In decibels, beside the volume, which a viewer can have set in their own mpv.conf.
    func fade(to part: Double) { engine?.setDoubleOption(part > 0.03 ? 60 * log10(part) : -90, forKey: "volume-gain", persist: false) }

    func setFills(_ fills: Bool) {
        surface.look.fills = fills
        asked.fills = fills
        direct?.fills = fills
        engine?.setDoubleOption(fills ? 1 : 0, forKey: "panscan", persist: false)
    }

    func selectAudio(_ id: Int) {
        wantedAudio = nil
        engine?.selectAudioTrackId(id)
    }

    func selectSubtitles(_ id: Int) {
        // Until the film's own are known, nobody can tell which one this is.
        guard loaded, let engine else { return wantedSubtitles = id }
        wantedSubtitles = nil
        let own = ownSubtitles
        if second > 0, id == 0 || id == second { selectSecondSubtitles(0) }
        shownFile = id > own.count && id <= own.count + files.count ? id - own.count - 1 : nil
        delaySecond()
        if let shownFile {
            let file = files[shownFile]
            engine.showSubtitleFile(file.url, title: file.title, language: file.language, second: false)
        } else {
            engine.selectSubtitleTrackId(id > 0 && id <= own.count ? own[id - 1].trackId : 0)
        }
    }

    func selectSecondSubtitles(_ id: Int) {
        guard loaded, let engine else { return wantedSecond = id }
        // Its place is taken for a while.
        if learning != nil { stopLearningLines() }
        wantedSecond = nil
        let own = ownSubtitles, had = second
        second = id <= own.count + files.count ? id : 0
        if second > own.count {
            let file = files[second - own.count - 1]
            engine.showSubtitleFile(file.url, title: file.title, language: file.language, second: true)
        } else {
            engine.selectSecondarySubtitleTrackId(second > 0 ? own[second - 1].trackId : 0)
        }
        if (had > 0) != (second > 0) { placeSubtitles() }
        delaySecond()
        reportTracks()
    }

    func addSubtitles(_ subtitles: [PlayerItem.Subtitle]) {
        files += subtitles
        if loaded { reportTracks() }
    }

    /// All that mpv knows of but our files.
    private var ownSubtitles: [MPVTrackInfo] { Self.own(engine?.subtitleTracks ?? [], without: files) }

    private static func own(_ tracks: [MPVTrackInfo], without files: [PlayerItem.Subtitle]) -> [MPVTrackInfo] {
        tracks.filter { file(of: $0, in: files) == nil }
    }

    private static func file(of track: MPVTrackInfo, in files: [PlayerItem.Subtitle]) -> Int? {
        guard track.isExternal else { return nil }
        return files.firstIndex { ($0.url.isFileURL ? $0.url.path(percentEncoded: false) : $0.url.absoluteString) == track.path }
    }

    /// Beside a downloaded film mpv finds the files by itself.
    private var fileOnShow: Int? { shownFile ?? engine?.subtitleTracks.first(where: \.selected).flatMap { Self.file(of: $0, in: files) } }

    private func reportTracks() {
        guard let engine else { return }
        let own = ownSubtitles
        let shown = fileOnShow
        var subtitles = own.enumerated().map { Self.track($1, $0 + 1, selected: shown == nil && $1.selected) }
        for (place, file) in files.enumerated() {
            let id = own.count + place + 1
            subtitles.append(PlayerTrack(id: id, name: TrackName.text(title: file.title, language: file.language, codec: "", number: id),
                                         selected: place == shown, label: file.label, kind: .of(file.url.pathExtension)))
        }
        for place in subtitles.indices { subtitles[place].isSecond = subtitles[place].id == second }
        report(.tracks(audio: engine.audioTracks.map { Self.track($0, $0.trackId, selected: $0.selected) }, subtitles: subtitles))
    }

    func setSubtitleLook(_ look: SubtitleLook) {
        subtitleLook = look
        asked.subtitleLook = look
        MPVEngine.subtitleBrightnessOverHDR = look.brightness
        engine?.applySubtitleBrightness()
        placeSubtitles()
    }

    /// Also when the screen was turned, or a second language came or went.
    private func placeSubtitles() {
        guard let engine else { return }
        let isUpright = surface.isUpright, hasSecond = second > 0
        surface.look.subtitles = subtitleLook
        surface.look.hasSecond = hasSecond
        engine.setSecondarySubtitlePosition(subtitleLook[isUpright].rest(isUpright: isUpright, covered: covered))
        engine.applySubtitleStyle(subtitleLook.engine(isUpright: isUpright, hasSecond: hasSecond, covered: covered))
    }

    func setCovered(_ part: Int) {
        covered = part
        guard let engine, !surface.isUpright else { return }
        let place = subtitleLook[false]
        engine.setSecondarySubtitlePosition(place.rest(isUpright: false, covered: part))
        engine.moveSubtitles(to: place.position(isUpright: false, hasSecond: second > 0, covered: part), covered: part)
    }

    func hideSubtitles(_ hidden: Bool) { engine?.setSubtitleVisible(!hidden) }

    func setSubtitleTiming(_ timing: SubtitleTiming) {
        subtitleTiming = timing
        engine?.setSubtitleDelaySeconds(timing.delay)
        engine?.setSubtitleRate(timing.rate)
        delaySecond()
    }

    /// The film's own fit as they are, also beside a file that had to be moved. mpv stretches both languages alike, so then the
    /// other one is held in its place as the film goes on.
    private func delaySecond() {
        guard let engine, loaded else { return }
        let isAlike = (second > ownSubtitles.count) == (fileOnShow != nil)
        let delay = learning != nil ? 0 : isAlike ? subtitleTiming.delay : position * (1 - subtitleTiming.rate)
        guard abs(delay - secondDelay) > (isAlike || learning != nil ? 0 : 0.1) else { return }
        secondDelay = delay
        engine.setSecondarySubtitleDelaySeconds(delay)
    }

    /// mpv doesn't say when picture subtitles begin.
    func canLearnLines(of id: Int) -> Bool {
        let own = ownSubtitles
        return loaded && own.indices.contains(id - 1) && SubtitleKind.of(own[id - 1].codec) != .pictures
    }

    /// mpv only says it of the line that is there. So they are followed in the place of the second language, unseen.
    func learnLines(of id: Int, _ tell: @escaping ([Double]) -> Void) {
        guard let engine, canLearnLines(of: id) else { return tell([]) }
        if learning != id {
            learning = id
            learned = []
            engine.secondSubtitlesHidden = true
            delaySecond()
            engine.selectSecondarySubtitleTrackId(ownSubtitles[id - 1].trackId)
        }
        engine.getPropertyString("secondary-sub-start") { [weak self] value in
            guard let self, self.learning == id else { return tell([]) }
            if let start = value.flatMap(Double.init), !self.learned.contains(where: { abs($0 - start) < 0.05 }) { self.learned.append(start) }
            tell(self.learned)
        }
    }

    func stopLearningLines() {
        guard learning != nil else { return }
        learning = nil
        guard let engine else { return }
        engine.secondSubtitlesHidden = false
        selectSecondSubtitles(second)
    }

    var canHear: Bool { loaded && engine?.audioTracks.isEmpty == false }

    func learnSound(_ tell: @escaping (Heard) -> Void) {
        engine?.hear(with: ear)
        tell(ear.heard)
    }

    func stopLearningSound() { PPSound.stopHearing() }

    func requestInfo() { engine?.requestStatsSnapshot() }

    private func report(_ event: PlayerEvent) { delegate?.backend(self, event) }
}

// MARK: - What mpv reports, always on the main thread

extension MPVBackend: MPVEngineDelegate {
    func mpvEngineDidStartPlayback(_ engine: MPVEngine) {
        loaded = true
        refreshWindow()
        report(.ready)
        if let wantedSubtitles { selectSubtitles(wantedSubtitles) }
        let labels = ownSubtitles.map(\.label) + files.map(\.label), shown = ownSubtitles.firstIndex(where: \.selected) ?? shownFile.map { ownSubtitles.count + $0 }
        let second = wantedSecond ?? wishes?.now.second(among: labels, first: shown).map { $0 + 1 } ?? 0
        if second > 0 { selectSecondSubtitles(second) }
        wantedSecond = nil
        reportTracks()
    }

    func mpvEngine(_ engine: MPVEngine, didUpdatePauseState paused: Bool) {
        self.paused = paused
        direct?.paused = paused
        refreshWindow()
        report(.paused(paused))
    }

    func mpvEngine(_ engine: MPVEngine, didUpdateWaiting waiting: Bool) { report(.waiting(waiting)) }

    func mpvEngineDidShowPicture(_ engine: MPVEngine) {
        landed()
        report(.picture)
    }

    func mpvEngineIsDecodingSlowly(_ engine: MPVEngine) { report(.decodesSlowly) }

    func mpvEngine(_ engine: MPVEngine, didShowPictureDirectly direct: Bool) {
        showsDirectly = direct
        surface.show(direct: direct)
        prepareWindow()
    }

    func mpvEngine(_ engine: MPVEngine, didLearnMustBeDrawn must: Bool) {
        mustBeDrawn = must
        if must { stopOpening() }
        reportWindow()
    }

    func mpvEngine(_ engine: MPVEngine, didLearnShape shape: Double) {
        surface.look.shape = shape
        report(.shape(shape))
    }

    func mpvEngine(_ engine: MPVEngine, didUpdateTime seconds: TimeInterval, duration: TimeInterval, bufferedEnd: TimeInterval) {
        // The end follows, and is told from where the film was.
        if Resume.leapsToEnd(from: position, to: seconds, duration: duration) { return }
        position = seconds
        if duration != length {
            length = duration
            refreshWindow()
        } else if windowState == .open, abs(clock - seconds - filmStart) > 0.25 {
            refreshWindow()
        }
        if second > 0, subtitleTiming.rate != 1 { delaySecond() }
        report(.time(seconds, duration: duration, buffered: bufferedEnd))
    }

    func mpvEngine(_ engine: MPVEngine, didEndPlaybackWithReason reason: String, error: Error?) {
        switch reason {
        case "eof":
            ended = true
            landed()
            report(.ended)
        case "error":
            loaded = false
            landed()
            let unknown = (error as NSError?)?.code == MPVEngineUntrustedServer
            report(.failed(unknown ? PlaybackFailure.unknownServer : PlaybackFailure.message(for: error?.localizedDescription ?? ""),
                           unknownServer: unknown))
        default: break       // a stop we asked for
        }
    }

    func mpvEngineDidUpdateTracks(_ engine: MPVEngine) {
        if let id = wantedAudio, engine.audioTracks.contains(where: { $0.trackId == id }) { selectAudio(id) }
        if loaded { reportTracks() }
    }

    func mpvEngine(_ engine: MPVEngine, didMissSubtitleFile isSecond: Bool) {
        let own = ownSubtitles.count
        // Something else may have been chosen meanwhile.
        guard let id = isSecond ? second : shownFile.map({ own + $0 + 1 }), id > own else { return }
        if !isSecond { shownFile = nil }
        report(.missedSubtitles(id, second: isSecond))
        reportTracks()
    }

    func mpvEngine(_ engine: MPVEngine, didAutoAdjustShadersWithMessage message: String) { report(.notice(message)) }

    func mpvEngineDidUpdateChapters(_ engine: MPVEngine) {
        report(.chapters(Chapter.all(engine.chapters.map { ($0.title, $0.startSeconds) }, length: engine.duration)))
    }

    func mpvEngine(_ engine: MPVEngine, didUpdateStats stats: MPVStatsSnapshot) { report(.info(PlaybackInfo.rows(for: stats))) }

    private static func track(_ info: MPVTrackInfo, _ id: Int, selected: Bool) -> PlayerTrack {
        PlayerTrack(id: id, name: TrackName.text(title: info.title, language: info.language, codec: info.type == .audio ? "" : info.codec, number: id), selected: selected,
                    label: info.label, kind: .of(info.codec), sound: info.sound)
    }
}

private extension MPVTrackInfo {
    var label: TrackLabel { TrackLabel(language: language, title: title, isForced: forced, isUsual: usual, channels: channels) }
    var sound: TrackSound { TrackSound(codec: codec, profile: profile, channels: channels, isSeparate: isExternal) }
}

// MARK: - Picture and sound options

extension MPVBackend {
    func setSound(_ look: SoundLook) {
        asked.sound = look
        PPSound.look = look.engine
        engine?.outputDelaySeconds = look.delay
    }

    /// mpv.conf can set some of these too, so it only hears of what changes.
    func setPicture(_ look: PictureLook) {
        asked.picture = look
        guard let engine else { return }
        let last = picture
        picture = look
        if look.colours != last.colours { show(look.colours) }
        if look.shape != last.shape { engine.setVideoAspectRatio(look.shape.rawValue) }
        if look.reducesNoise != last.reducesNoise { engine.reduceNoise = look.reducesNoise }
        pictureSettingsChanged()
    }

    private func show(_ colours: PictureColours) {
        engine?.setPictureBrightness(Double(colours.brightness), contrast: Double(colours.contrast), saturation: Double(colours.saturation),
                                     gamma: Double(colours.gamma), hue: Double(colours.hue))
    }

    func pictureSettingsChanged() {
        guard let engine else { return }
        if PictureSettings.smoothsMotion != smoothsMotion {
            smoothsMotion.toggle()
            engine.screenRate = PictureDisplay.rate
            engine.setFlagOption(smoothsMotion, forKey: "interpolation", persist: false)
        }
        let hdr = PictureSettings.hdr.rawValue
        if hdr != shownHDR {
            shownHDR = hdr
            engine.setHDRMode(hdr)
        }
        plan()
    }

    /// mpv asks for the shaders before the first picture, and again when it knows more of the film or can't keep up.
    private func plan() {
        let preset = picture.preset ?? PictureSettings.preset()
        report(.pictureState(.plain))
        guard preset != .plain else {
            engine?.setPicturePlanner(nil)
            return
        }
        let wishes = wishes, own = picture.ownShaders, steps = PictureSettings.steps, display = PictureDisplay.now
        engine?.setPicturePlanner { [weak self] film in
            let wish = wishes?.now
            let kind: PicturePlan.Kind = wish?.isAnime == true ? .anime : wish?.isDrawn == true ? .drawn : .film
            let (names, state) = Self.shaders(preset, for: film, kind: kind, own: own, steps: steps, on: display)
            DispatchQueue.main.async { self?.report(.pictureState(state)) }
            return names
        }
    }

    /// `easesOff` is false for who wants everything although the device can't keep up.
    static func shaders(_ preset: PicturePreset, for film: PPFilmFacts, kind: PicturePlan.Kind, own: [String]?,
                        steps: PictureSteps, on display: PicturePlan.Display,
                        easesOff: Bool = PictureSettings.easesOff) -> ([String], PictureState) {
        if let own {
            // Some of the list is only for Apple's player.
            let sizes = ShaderSet.ladder(own.filter { Shaders.isShader(name: $0) && Shaders.isThere($0) }), wanted = sizes.last ?? []
            guard film.lighter > 0, !wanted.isEmpty, easesOff else { return (wanted, .working(wanted)) }
            // The first pictures of any film are slow, so not at the first sign.
            let names = film.lighter == 1 ? wanted : sizes.dropLast(film.lighter - 1).last ?? []
            return (names, names == wanted ? .working(names) : .lighter(names))
        }
        guard PicturePlan.mayTouch(width: film.width, hdr: film.hdr) else { return ([], .leftAlone(hdr: film.hdr)) }
        let source = PicturePlan.Source(width: film.width, height: film.height, bits: film.bits, fps: film.fps, megabits: film.megabits, kind: kind,
                                        dense: film.dense)
        var display = display
        (display.width, display.height) = (film.screenWidth, film.screenHeight)
        var steps = steps
        // These are only drawn over Apple's player.
        if steps.luma?.needsApple == true { steps.luma = nil }
        let plan = PicturePlan.make(preset, for: source, on: display, steps: steps), names = plan.lighter(by: easesOff ? film.lighter : 0).shaders
        return (names, names == plan.shaders ? .working(names) : .lighter(names))
    }

    /// As new as the last answer to `requestInfo()`, and nothing while the film waits for something.
    var pictureLoad: PictureLoad? {
        guard let stats = engine?.latestStats, !stats.starved, !stats.seeking, !stats.preparing else { return nil }
        let pace = stats.fps > 0 ? stats.fps : stats.estimatedFPS > 0 ? stats.estimatedFPS : 24
        return PictureLoad(milliseconds: stats.totalGPUPassMs, limit: 1000 / pace / max(0.25, engine?.playbackSpeed ?? 1), skipped: stats.droppedFrames,
                           usesNeuralEngine: false)
    }

    func showOriginal(_ on: Bool) {
        engine?.compareOriginal(on)
        show(on ? PictureColours() : picture.colours)
    }
}

// MARK: - Picture in Picture

extension MPVBackend {
    func setSmallWindow(open: Bool) {
        guard open else {
            stopOpening()
            window?.set(open: false)
            return
        }
        guard showsDirectly == false else {
            window?.set(open: true)
            return
        }
        opening = true
        openingTurn += 1
        engine?.smallWindow = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [weak self, openingTurn] in
            if self?.openingTurn == openingTurn { self?.stopOpening() }
        }
    }

    private func stopOpening() {
        guard opening else { return }
        opening = false
        engine?.smallWindow = false
    }

    /// Only once the layer has a picture, and never twice: iOS can't take a second one for the same layer.
    private func prepareWindow() {
        guard windowsSupported, let showsDirectly else { return }
        if showsDirectly, window == nil, let direct {
            let source = AVPictureInPictureController.ContentSource(sampleBufferDisplayLayer: direct.layer, playbackDelegate: self)
            window = PictureInPicture(source: source, hooks: PictureInPicture.Hooks(
                state: { [weak self] in self?.windowChanged(to: $0) },
                opening: { [weak self] in self?.windowOpens() },
                closed: { [weak self] _ in self?.windowClosed() }))
        }
        window?.opensByItself = showsDirectly
        window?.report()
        reportWindow()
    }

    private func windowChanged(to state: SmallWindow) {
        windowState = state
        if opening, state == .ready, showsDirectly == true {
            opening = false
            window?.set(open: true)
        }
        reportWindow()
    }

    private func windowOpens() {
        opening = false
        engine?.smallWindow = true
        direct?.inSmallWindow = true
        refreshWindow()
    }

    /// Out of sight, the engine pauses the film too.
    private func windowClosed() {
        direct?.inSmallWindow = false
        engine?.smallWindow = false
    }

    /// While mpv draws the film the window is still offered, unless the film can't do without.
    private func reportWindow() {
        let state: SmallWindow
        if windowState == .open || showsDirectly == true { state = windowState }
        else { state = windowsSupported && showsDirectly == false && !mustBeDrawn ? .ready : .unavailable }
        guard state != reported else { return }
        reported = state
        report(.smallWindow(state))
    }

    /// The one the small window goes by.
    private var clock: TimeInterval { direct?.now ?? 0 }

    private func refreshWindow() {
        filmStart = clock - position
        window?.refresh()
    }

    private func landed() {
        let waiting = landings.values
        landings = [:]
        if !waiting.isEmpty { refreshWindow() }
        waiting.forEach { $0() }
    }
}

extension MPVBackend: AVPictureInPictureSampleBufferPlaybackDelegate {
    func pictureInPictureController(_ controller: AVPictureInPictureController, setPlaying playing: Bool) {
        if playing, ended { seek(to: 0, exact: true) }
        if playing { play() } else { pause() }
    }

    func pictureInPictureControllerTimeRangeForPlayback(_ controller: AVPictureInPictureController) -> CMTimeRange {
        loaded ? FilmTime.range(now: clock, position: position, length: length) : .invalid
    }

    func pictureInPictureControllerIsPlaybackPaused(_ controller: AVPictureInPictureController) -> Bool { paused }

    func pictureInPictureController(_ controller: AVPictureInPictureController, didTransitionToRenderSize newRenderSize: CMVideoDimensions) {
        direct?.smallWindowSize = newRenderSize
    }

    func pictureInPictureController(_ controller: AVPictureInPictureController, skipByInterval skipInterval: CMTime,
                                    completion completionHandler: @escaping () -> Void) {
        guard loaded else { return completionHandler() }
        lastLanding += 1
        landings[lastLanding] = completionHandler
        seek(to: FilmTime.place(after: skipInterval.seconds, from: position, length: length), exact: true)
        // mpv says nothing when it can't go there, and the window would wait for good.
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [weak self, lastLanding] in
            self?.landings.removeValue(forKey: lastLanding)?()
        }
    }
}

/// The small window shows a film by a clock that never stops. So the film starts at another moment
/// on that clock after every pause and seek.
enum FilmTime {
    static func range(now: TimeInterval, position: TimeInterval, length: TimeInterval) -> CMTimeRange {
        guard length > 0 else { return CMTimeRange(start: .negativeInfinity, duration: .positiveInfinity) }     // live
        let start = now - min(length, max(0, position))
        return CMTimeRange(start: CMTime(seconds: start, preferredTimescale: 1000), duration: CMTime(seconds: length, preferredTimescale: 1000))
    }

    static func place(after interval: TimeInterval, from position: TimeInterval, length: TimeInterval) -> TimeInterval {
        let place = max(0, position + interval)
        return length > 0 ? min(length, place) : place
    }
}

/// The view with mpv's two pictures: the layer it draws on, and above it the one that takes the decoder's frames.
/// Until the upper one has a frame it is see-through.
final class MPVSurface: LayerView {
    let metal = IMPVMetalLayer()
    private let direct: PPSampleBufferOutput?
    private var showsDirectly = false
    /// The engine's own lines, over the picture that mpv draws.
    var aside: SMPVSubtitles? {
        didSet {
            oldValue?.layer.removeFromSuperlayer()
            if let aside {
                aside.layer.zPosition = FilmShadeLayer.aboveIt
                canvas.addSublayer(aside.layer)
            }
            setNeedsPlacing()
        }
    }
    var onResize: (() -> Void)?
    /// What mpv makes its picture for, in pixels. The Vulkan layer sometimes changes the drawable's size without mpv.
    private var told = CGSize.zero
    private var waiting: (() -> Void)?

    /// The subtitles have the black below the picture to themselves.
    private(set) var isUpright = false
    var onTurn: (() -> Void)?

    /// What decides where the subtitles go while the screen is upright.
    struct Look: Equatable {
        var shape: Double?
        var fills = false
        var subtitles = SubtitleLook()
        var hasSecond = false
    }
    var look = Look() { didSet { if look != oldValue { setNeedsPlacing() } } }

    private func setNeedsPlacing() {
        #if os(macOS)
        needsLayout = true
        #else
        setNeedsLayout()
        #endif
    }

    init(direct: PPSampleBufferOutput?) {
        self.direct = direct
        super.init(frame: .zero)
        metal.framebufferOnly = true
        metal.backgroundColor = CGColor(gray: 0, alpha: 1)
        for layer in [metal, direct?.layer, direct?.text.layer].compactMap({ $0 }) { canvas.addSublayer(layer) }
        direct?.text.layer.zPosition = FilmShadeLayer.aboveIt
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not used") }

    /// Call when the other layer has its first picture. Until then the old one stays.
    func show(direct on: Bool) {
        showsDirectly = on
        guard let direct else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        direct.isHidden = !on
        CATransaction.commit()
        guard on else { return direct.clear() }
        // The frame is on its way, so the one below stays a moment longer. If mpv draws there again, it stays.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in
            guard let self, self.showsDirectly, self.metal.onPicture == nil else { return }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            self.metal.isHidden = true
            CATransaction.commit()
        }
    }

    /// Now, or as soon as the view has a size. Only the latest one counts.
    func whenSized(_ action: @escaping () -> Void) {
        waiting = action
        if metal.drawableSize.width > 1 { go() }
    }

    private func go() {
        let action = waiting
        waiting = nil
        action?()
    }

    override func place() {
        guard let scale = pixelScale, bounds.width > 1, bounds.height > 1 else { return }
        let upright = SubtitleArea.isUpright(shape: look.shape, in: bounds.size, fills: look.fills)
        let area = SubtitleArea.canvas(shape: look.shape, in: bounds.size, below: below, place: look.subtitles[upright], hasSecond: look.hasSecond,
                                       fills: look.fills)
        if upright != isUpright {
            isUpright = upright
            // It changes what decides this place, so not in the middle of it.
            DispatchQueue.main.async { [weak self] in self?.onTurn?() }
        }
        let size = CGSize(width: (area.width * scale).rounded(.down), height: (area.height * scale).rounded(.down))
        #if os(macOS)
        if inLiveResize, told != .zero { return stretch() }
        metal.setAffineTransform(.identity)
        #endif
        let resized = size != told || size != metal.drawableSize
        told = size
        let old = metal.frame
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        metal.frame = area
        metal.contentsScale = scale
        metal.drawableSize = size
        direct?.fit(in: area, scale: scale)
        aside?.setScreen(area, picture: picture(in: area), scale: scale, size: .zero, fps: 0)
        metal.followTurn(of: self, from: old)
        direct?.layer.followTurn(of: self, from: old)
        CATransaction.commit()
        go()
        if resized { onResize?() }
    }

    /// Where the film is on the view. Filled, it goes past the edges.
    private func picture(in area: CGRect) -> CGRect {
        guard let shape = look.shape, shape > 0 else { return area }
        let width = look.fills ? max(area.width, area.height * shape) : min(area.width, area.height * shape)
        return CGRect(x: area.midX - width / 2, y: area.midY - width / shape / 2, width: width, height: width / shape)
    }

    #if os(macOS)
    /// While a window is being dragged larger the picture only grows along, and mpv draws it anew once it has its size.
    /// The layer keeps its own size, or the Vulkan layer would make new buffers for every step.
    func stretch() {
        let growth = min(bounds.width / metal.bounds.width, bounds.height / metal.bounds.height)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        metal.setAffineTransform(CGAffineTransform(scaleX: growth, y: growth))
        metal.position = CGPoint(x: bounds.midX, y: bounds.midY)
        CATransaction.commit()
    }

    /// Tells whether any of it can be seen, a moment after that changes.
    var onSight: ((Bool) -> Void)?
    private(set) var seen = true
    private var looking: Task<Void, Never>?

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self, name: NSWindow.didChangeOcclusionStateNotification, object: nil)
        guard let window else { return }
        NotificationCenter.default.addObserver(self, selector: #selector(sightChanged), name: NSWindow.didChangeOcclusionStateNotification,
                                               object: window)
        sightChanged()
    }

    /// Behind other windows, on another desktop, in the Dock or on a screen that is off. It has to stay that way for some
    /// seconds, because it costs a moment when the picture comes back.
    @objc private func sightChanged() {
        looking?.cancel()
        let sees = window?.occlusionState.contains(.visible) == true
        if sees { return tell(true) }
        looking = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(5))
            if !Task.isCancelled { self?.tell(false) }
        }
    }

    private func tell(_ sees: Bool) {
        guard sees != seen else { return }
        seen = sees
        onSight?(sees)
    }
    #endif
}
