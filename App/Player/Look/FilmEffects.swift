import AVFoundation

/// How hard the device works for a picture that is drawn over Apple's.
struct PictureLoad: Equatable {
    var milliseconds: Double
    /// What there is between two pictures.
    var limit: Double
    var skipped: Int
    /// Pictures that came to the screen after their time.
    var late = 0
    /// Pictures that nobody saw because the next covered them, and pictures that stayed for clearly longer or shorter than they should.
    var covered = 0, uneven = 0
    /// How many times a second the clock behind the drawing comes, and for how much of the film pictures were made ahead of their time.
    var clock = 0.0, stocked = 0.0
    /// Pictures that are there before their time.
    var waiting = 0
    /// Pictures like the one before, for which nothing had to be worked out again.
    var stills = 0
    /// Pictures of which only a part was worked out, because the rest was like the one before.
    var parts = 0
    /// What the graphics chip took on average, with those two kinds. Zero where that isn't known.
    var average = 0.0
    var usesNeuralEngine: Bool
    /// The film stands still, so nothing is drawn until something changes.
    var rests = false
    /// How much of each picture the neural engine does, where the graphics chip does the same work on the rest.
    var engineShare = 1.0
    /// How often other shaders took over, which empties what was made ahead.
    var changes = 0

    var words: String {
        let share = milliseconds / max(1, limit), time = tr("\(Int(milliseconds.rounded(.up))) of \(Int(limit)) ms")
        // As long as pictures are there before their time, none comes too late, however little is left over. Where the neural engine's aren't made ahead, the
        // next one is begun while this one shows.
        return (share < 0.6 ? tr("Running smoothly") : share < 0.95 || ((waiting > 1 || (usesNeuralEngine && stocked < 0.5)) && share < 1) ? tr("Nearly all this device can do") : tr("Too much for this device")) + ", " + tr("\(time) a picture")
    }
}

/// Draws the shaders and colours of a film over Apple's player, and nothing for as long as nobody wants something done. The
/// drawing itself is StremioMPV's. Main thread only.
final class FilmEffects {
    /// Where the picture is while nothing can be drawn over it.
    enum Away: Equatable {
        case television, smallWindow, background

        var words: String {
            switch self {
            case .television: tr("A television gets the film itself, so shaders and colours don’t show there. With Screen Mirroring they do.")
            case .smallWindow: tr("In Picture in Picture the film shows as it was made.")
            case .background: ""
            }
        }
    }

    /// Everything that decides what is drawn.
    struct Wish: Equatable {
        /// The lightest first, and what is wanted last.
        var sizes: [[String]] = []
        /// One of the engine's, for HDR.
        var effect: UInt?
        var colours = PictureColours()
        var dolby: DolbyMode?
        var keepsSize = false
        /// An ordinary film in HDR.
        var lift = HDRLift.off
        /// For its light, and for how soon its colour follows light.
        var isDrawn = false
        /// For the way of releases.
        var recipe = HDRRecipe.others
        var glow = HDRGlow()
        /// It was drawn, so many pictures look like the one before.
        var isHeld = false
        /// Without the steps that eight bits leave in skies. Anime4K makes them clearer, and so does a sharper size.
        var isSmooth = false
        /// How much more contrast an ordinary film gets than Apple gives it.
        var room = FilmRoom.bright
        var grain = FilmGrain.off
        /// PPlay's network for anime enlarges it, and before that red and blue go back to where green is.
        var upscales = false
        /// The noise of a film in HDR goes where it is made smaller, and nothing is drawn.
        var quiets = false
        /// A preset that has nothing for films like this one.
        var isLeftAlone = false
        /// Something was wanted for a film that is stored on its side, and nothing is drawn there.
        var isLying = false

        /// Only enlarged better than Apple does it, which nobody asked for, so nothing is said about it.
        var isQuiet = false

        var isEmpty: Bool { sizes.isEmpty && effect == nil && colours.arePlain }
        var names: [String] { sizes.last ?? [] }
    }

    var onState: ((PictureState) -> Void)?
    var onNotice: ((String) -> Void)?

    private var film: Film
    private var fps: Double
    private let megabits: Double
    private let wishes: TrackWishes?
    private weak var surface: AppleSurface?
    private var look: PictureLook
    private var renderer: SMPVEnhancedHDR?
    /// The one before it, for the half second in which it fades.
    private weak var leaving: SMPVEnhancedHDR?
    /// Adds the second layer of a Dolby Vision film from a 4K Blu-ray, for as long as nothing else is drawn.
    private var second: PPSecondLayer?
    private let makeSecond: () -> PPSecondLayer?
    private var secondEnd = PPSecondEnd.nothing
    private var leftNote: String?
    /// The same for what was drawn, which ends when the app is left.
    private var leftDrawing: String?
    private(set) var leftLoad: PictureLoad?
    /// How many dots the film had when that happened, and which size the layer was made for.
    private var endedAt = 0, madeFor = CGSize.zero
    private(set) var away: Away?
    /// What the renderer has, also after it gave up on it.
    private var shown = Wish()
    /// Whether PPlay's network for anime is what enlarges the film now. It isn't where the film is shown at almost its own size, or where the device has
    /// no time for it.
    private(set) var upscales = false
    private var hasGivenUp = false
    /// How many dots the film had, and its place on the screen, when pictures in between turned out too much beside PPlay's network for anime. With that it has
    /// only its own since then, also when it is opened once more. What only heat ended gets another chance after it.
    var ownOnly: (film: Int, screen: Double, isHot: Bool)?
    /// Whether that is so now. They also wait while the film plays faster, where there is no time for them at that speed.
    private var upscalesInstead: Bool { (ownOnly != nil || renderer?.pausesBetween == true) && shown.upscales && shown.names.contains(Shaders.betweenPictures) }
    /// Whether the film goes on without them, for that or because they are too much by themselves.
    var leavesOutBetweens: Bool { upscalesInstead || renderer?.leavesBetween == true }
    private var isWarm = false
    private var retries = 0
    /// Since when it draws without a fault.
    private var began = ContinuousClock.now
    private var check: Timer?
    private var plan: DispatchWorkItem?
    private var observers: [NSObjectProtocol] = []
    private var told: Set<String> = []
    /// Whether the screen can show HDR.
    var showsHDR = PictureDisplay.showsHDR
    #if os(iOS)
    private weak var screen = PictureDisplay.screen
    #endif
    private var state = PictureState.plain
    /// Where the drawn part begins, from 0 to 1, while the viewer compares.
    var split: Double? { didSet { if split != oldValue { cut() } } }
    var showsOriginal = false { didSet { renderer?.comparing = showsOriginal } }

    init(film: Film, fps: Double, megabits: Double, look: PictureLook, wishes: TrackWishes?, on surface: AppleSurface,
         second: @escaping () -> PPSecondLayer? = { nil }) {
        makeSecond = second
        (self.film, self.fps, self.megabits, self.look, self.wishes, self.surface) = (film, fps, megabits, look, wishes, surface)
        SMPVMetalGraph.shaderDirectory = Shaders.folder.path(percentEncoded: false)
        SMPVEnhancedHDR.prepare {}
        observers.append(NotificationCenter.default.addObserver(forName: ProcessInfo.thermalStateDidChangeNotification, object: nil, queue: .main) { [weak self] _ in
            guard let self else { return }
            if self.isWarm, !Self.isHot {
                self.isWarm = false
                self.again()
            }
            self.placeSecond()
        })
        observers.append(NotificationCenter.default.addObserver(forName: .NSProcessInfoPowerStateDidChange, object: nil, queue: .main) { [weak self] _ in
            self?.refresh()
        })
    }

    func stop() {
        end()
        leaveSecond()
        plan?.cancel()
        observers.forEach(NotificationCenter.default.removeObserver)
        observers = []
        (onState, onNotice) = (nil, nil)
    }

    func set(_ look: PictureLook) {
        self.look = look
        told.remove("too much")
        refresh()
    }

    func set(away: Away?) {
        guard away != self.away else { return }
        self.away = away
        shown = Wish()
        refresh()
    }

    /// A playlist changes its size with the connection.
    func sized(width: Int, height: Int) {
        guard width > 0, height > 0, width != film.width || height != film.height else { return }
        (film.width, film.height) = (width, height)
        // What was too much for the pictures before may well do for smaller ones. If it couldn't draw them at all, that was because they had changed.
        if secondEnd == .broken || width * height < endedAt { secondEnd = .nothing }
        // It can change again right away.
        plan?.cancel()
        let next = DispatchWorkItem { [weak self] in self?.refresh() }
        plan = next
        DispatchQueue.main.asyncAfter(deadline: .now() + 2, execute: next)
    }

    /// How many pictures a second a playlist has that didn't say so. Without that it counts as a film with 24, which is near enough up to 30.
    func paced(at rate: Double) {
        fps = rate
        guard rate > 31 else { return }
        end(fades: true)
        leaveSecond()
        shown = Wish()
        refresh()
    }

    /// The view has another size. Its layers follow at once, and what is drawn a moment later.
    func placed(from old: CGRect) {
        guard let surface else { return }
        followScreen()
        leaving?.stop()
        if let renderer, let scale {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            renderer.scale = scale
            renderer.resize()
            cut()
            for layer in renderer.layers { layer.followTurn(of: surface, from: old) }
            CATransaction.commit()
        }
        if let second {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            second.resize()
            second.layer.followTurn(of: surface, from: old)
            CATransaction.commit()
        }
        plan?.cancel()
        let next = DispatchWorkItem { [weak self] in self?.refresh() }
        plan = next
        DispatchQueue.main.asyncAfter(deadline: .now() + (renderer == nil && shown.isEmpty ? 0 : 0.5), execute: next)
    }

    /// Between the device and a television everything begins afresh: each has its own clock, its own size and its own idea of bright.
    private func followScreen() {
        #if os(iOS)
        guard let now = surface?.window?.screen, now !== screen else { return }
        screen = now
        showsHDR = PictureDisplay.showsHDR
        end()
        leaveSecond()
        shown = Wish()
        ownOnly = nil
        #endif
    }

    /// Also when the film was moved, paused or goes on: while it stands still, what draws it only looks now and then.
    func speedChanged() {
        renderer?.followScreen(PictureDisplay.rate)
        second?.followScreen(PictureDisplay.rate)
    }

    var isDrawing: Bool { renderer?.displaying == true }

    /// Where in the film the picture that shows begins. Only what draws it knows.
    var shownAt: TimeInterval? { renderer.flatMap { $0.shownAt.isFinite ? $0.shownAt : nil } }

    /// The picture with everything that is done to it. False where only Apple's player has one.
    func takePicture(_ done: @escaping (CGImage?) -> Void) -> Bool { renderer?.takePicture(done) ?? false }

    var load: PictureLoad? {
        guard let renderer, renderer.displaying else { return nil }
        // The neural engine works on the next picture while the graphics chip draws this one, so the slower of them counts.
        let drawn = renderer.gpuMilliseconds + renderer.finishMilliseconds, beside = renderer.stageMilliseconds
        return PictureLoad(milliseconds: renderer.usesNeuralEngine ? max(drawn, beside) : drawn + beside,
                           limit: renderer.timeForPicture, skipped: Int(renderer.drops), late: Int(renderer.tardy), covered: Int(renderer.covered), uneven: Int(renderer.uneven), clock: renderer.clock, stocked: renderer.stocked, waiting: Int(renderer.waiting),
                           stills: Int(renderer.stills), parts: Int(renderer.parts), average: renderer.averageMilliseconds, usesNeuralEngine: renderer.usesNeuralEngine, rests: renderer.rests, engineShare: renderer.engineShare, changes: Int(renderer.changes))
    }

    /// What waits for its time in memory, for the log.
    var held: String? {
        var count = 0, bytes = 0
        if let renderer, renderer.displaying { (count, bytes) = (Int(renderer.waiting), Int(renderer.waitingBytes)) }
        if let second, second.displaying { (count, bytes) = (Int(second.waiting), Int(second.waitingBytes)) }
        return count > 0 ? "\(count) pictures ahead with \(bytes >> 20)" : nil
    }

    /// For the statistics.
    var words: String? {
        guard let renderer, renderer.displaying else { return nil }
        var names = (renderer.chain ?? []).map(Shaders.name)
        if shown.lift != .off {
            names.append(shown.lift == .release ? shown.recipe.words : tr("HDR, up to \(renderer.liftedTo.formatted(.number.precision(.fractionLength(1)))) times as bright as white"))
        }
        if shown.room != .bright { names.append(shown.room.name) }
        if shown.grain != .off { names.append(tr("Film grain")) }
        if names.isEmpty { return shown.effect.map { SMPVEnhancedHDR.effects().indices.contains(Int($0)) ? SMPVEnhancedHDR.effects()[Int($0)] : tr("Colours") } ?? tr("Sharp sizing") }
        return names.joined(separator: ", ")
    }

    /// What draws the picture now, in a word or two for the log.
    var drawn: String? {
        if let second, second.displaying { return !second.sizes ? "second layer" : second.engineMilliseconds > 0 ? "network in HDR" : film.isHDR ? "sizing in HDR" : "sizing in YUV" }
        guard let renderer, renderer.displaying else { return nil }
        // Some steps of PPlay's own are no files, and have a name instead.
        let names = (renderer.chain ?? []).map { Shaders.isShader(name: $0) && Shaders.isOwn($0) ? "own shader" : ($0 as NSString).deletingPathExtension }
        return names.isEmpty ? "sizing" : names.count > 2 ? "\(names[0]) and \(names.count - 1) more" : names.joined(separator: " and ")
    }

    /// The same for the log, where a viewer's own names for shaders have no place, and why there is none.
    var note: String {
        guard let renderer, renderer.displaying else { return hasGivenUp ? "drawing gave up" : leftDrawing ?? "nothing drawn" }
        let grain = shown.grain == .off ? "" : ", \(shown.grain.rawValue) grain"
        let black = renderer.leftOut > 0 ? ", without \(Int((renderer.leftOut * 100).rounded()))% that is black" : ""
        let ahead = renderer.stocked > 0.005 ? ", \(Int((renderer.stocked * 100).rounded()))% made ahead" : ""
        let stays = renderer.still > 0.005 || renderer.inPart > 0.005 ? ", \(Int((renderer.still * 100).rounded()))% as before and \(Int((renderer.inPart * 100).rounded()))% in part" : ""
        let hurries = (renderer.hurries > 0 ? ", hurried \(renderer.hurries) times and for \(Int((renderer.hurried * 100).rounded()))%" : "") + (renderer.without > 0 ? ", \(renderer.without) without the network" : "")
        let engine = renderer.engineNote.map { ", \($0)" } ?? ""
        let eased = renderer.eased > 0 ? ", went lighter \(renderer.eased) times, \(renderer.easedByHeat) of them for heat" : ""
        let heat = Self.isHot ? ", the device is hot" : ""
        return "\(shown.names.count) shaders\(grain)\(black), at their best for \(Int((renderer.atBest * 100).rounded()))%, \(renderer.covered) never seen, "
            + "\(renderer.uneven) uneven and \(renderer.slightlyUneven) a little\(ahead)\(stays)\(hurries), screen at \(Int(renderer.clock.rounded()))\(engine)\(eased)\(heat)"
    }

    var dolbyWords: String? {
        guard film.dolbyProfile > 0, let renderer, renderer.displaying else { return nil }
        if renderer.nativeDetail { return DolbyMode.edges.name }
        if renderer.sourceMetadata { return DolbyMode.own.name }
        return renderer.dolbyEnabled ? DolbyMode.rebuilt.name : DolbyMode.hdr.name
    }

    // MARK: Dolby Vision's second layer

    private static var isHot: Bool { ProcessInfo.processInfo.thermalState == .serious || ProcessInfo.processInfo.thermalState == .critical }

    /// What becomes of the second layer, for the statistics, or `nil` when there is none.
    var secondWords: String? {
        if let second, second.displaying, second.adds { return tr("Added, \(String(format: "%.1f", second.gpuMilliseconds)) ms a picture") }
        guard film.dolbyProfile == 7, second?.sizes != true else { return nil }
        return switch secondEnd {
        case .slow: tr("Left out, too much for this device")
        case .broken: tr("Left out, this device can’t add it")
        default: nil
        }
    }

    /// What it takes to make an HDR film as large as the screen, for the statistics, or `nil` while Apple does it.
    var sizingWords: String? {
        guard let second, second.displaying, second.sizes else { return nil }
        let engine = second.engineMilliseconds
        return (second.quiets ? tr("Less noise") + ", " : "") + tr("Sharp sizing") + (second.hasFullColour ? ", 4:4:4, " : ", 4:2:0, ") + (engine > 0 ? String(format: "%.1f + ", engine) : "") + String(format: "%.1f ms", second.gpuMilliseconds)
    }

    /// How that went, for the log.
    var secondNote: String? { liveNote ?? leftNote }

    private var liveNote: String? {
        guard let second, second.displaying else { return nil }
        let how = !second.sizes ? "second layer" : second.engineMilliseconds > 0 ? "enlarged by the network at \(String(format: "%.1f", second.engineMilliseconds)) and" : second.hasFullColour ? "sized in full colour at" : "sized at"
        let best = second.sizes ? ", at its best for \(Int((second.atBest * 100).rounded()))%" : ""
        let rested = second.rested > 0 ? ", rested \(second.rested) times" : ""
        let lost = second.losses.isEmpty ? "" : " at " + second.losses.joined(separator: " ")
        let made = second.madeFor > 0 ? ", made for \(Int(second.madeFor.rounded())) nits" : ", doesn't say for which screen it was made"
        let light = surface.map { ", \(PictureDisplay.lightWords(for: $0))" } ?? ""
        let apple = second.appleSays.map { ", \($0)" } ?? ""
        return "\(second.sizes ? how : how + " at") \(String(format: "%.1f", second.gpuMilliseconds)) ms, \(second.skipped) left out and \(second.late) late\(lost)\(best)\(rested), \(String(format: "%.1f", second.lead)) ahead, screen at \(Int(second.pace.rounded()))\(apple)\(made)\(light)"
    }

    /// How it went is still wanted for the log, which is often written once the app has been left.
    private func leaveSecond() {
        leftNote = liveNote ?? leftNote
        second?.stop()
        second = nil
    }

    private func placeSecond() {
        let isWanted = renderer == nil && away == nil && !film.isTurned && secondEnd == .nothing && !Self.isHot && !ProcessInfo.processInfo.isLowPowerModeEnabled
        guard isWanted, let surface else {
            leaveSecond()
            return
        }
        // It can also size the pictures, for which the film needs no second layer. Shader-free 50/60 fps ordinary films use this YUV-to-YUV path too.
        let pixels = surface.pixelScale ?? 0
        let place = surface.picture(for: CGSize(width: film.width, height: film.height)).size
        let preset = look.preset ?? PictureSettings.preset()
        let sizes = pixels > 0 && (film.isHDR ? (shrinks(to: place) || growsHDR(to: place))
            : fps >= 31 && shown.isEmpty && !shown.isLying && look.ownShaders == nil && preset != .saver && shrinks(to: place))
        let size = CGSize(width: film.width, height: film.height)
        // An iPad that is turned can make a film larger that it made smaller before.
        let learns = film.isHDR && sizes && !shown.quiets && enlargesHDR(to: place) ? size : .zero
        if let second, second.enlarges != learns { second.enlarges = learns }
        second?.drawn = shown.isDrawn
        let eightBits = !film.isHDR && film.bits <= 8
        guard second == nil || second?.scale != (sizes ? pixels : 0) || second?.quiets != (sizes && shown.quiets) || second?.eightBits != eightBits || madeFor != size else { return }
        leaveSecond()
        guard let next = film.isHDR && PictureSettings.addsSecondLayer ? makeSecond() ?? (sizes ? PPSecondLayer(above: surface.video, fps: fps) : nil)
            : sizes ? PPSecondLayer(above: surface.video, fps: fps) : nil else { return }
        next.scale = sizes ? pixels : 0
        next.enlarges = learns
        next.quiets = sizes && shown.quiets
        next.isDolby = film.dolbyProfile > 0
        next.eightBits = eightBits
        next.sharper = colourDetail
        next.drawn = shown.isDrawn
        #if os(macOS)
        next.view = surface
        #else
        next.screen = screen
        #endif
        next.onEnd = { [weak self] why in
            guard let self else { return }
            PlayerLog.note("HDR isn't sized or added to here any more: \(self.second?.lacksData == true ? "its pictures came without Dolby Vision's data" : why == .slow ? "too slow" : "something didn't work")")
            self.secondEnd = why == .broken && self.madeFor != CGSize(width: self.film.width, height: self.film.height) ? .nothing : why
            self.endedAt = self.film.width * self.film.height
            self.second = nil
            // Without it the noise comes off where shaders are drawn.
            if self.shown.quiets { self.refresh() }
        }
        second = next
        madeFor = size
        next.followScreen(PictureDisplay.rate)
        next.start()
        #if os(iOS)
        LightCheck.soon(behind: surface)
        #endif
    }

    // MARK: What is wanted

    /// Settings can have changed too.
    func refresh() {
        defer { placeSecond() }
        plan?.cancel()
        guard let surface, surface.pixelScale != nil, surface.bounds.width > 1 else { return }
        let next = wish(on: surface.picture(for: CGSize(width: film.width, height: film.height)).size)
        if let away {
            upscales = false
            end()
            shown = Wish()
            return report(next.isEmpty || away == .background ? .plain : .elsewhere(away.words))
        }
        upscales = next.upscales
        let again = mayFillAgain(next, on: surface.bounds.size)
        guard next != shown || again else { return }
        hasGivenUp = false
        retries = 0
        show(next)
    }

    /// Pictures in between get another chance when the switch is turned, when there is clearly less to do for each, when it was only the heat, and once all of
    /// it should stay anyway.
    private func mayFillAgain(_ next: Wish, on size: CGSize) -> Bool {
        guard let before = ownOnly else { return false }
        guard !PictureSettings.smoothsMotion || next.keepsSize && !shown.keepsSize || film.width * film.height < before.film
            || size.width * size.height < before.screen * 0.75 || before.isHot && !Self.isHot else { return false }
        ownOnly = nil
        return true
    }

    func wish(on size: CGSize, room: FilmRoom = PictureSettings.room, grain: FilmGrain = PictureSettings.grain) -> Wish {
        let preset = look.preset ?? PictureSettings.preset(), noise = look.reducesNoise ? [Shaders.lessNoise] : []
        var wish = Wish(colours: look.colours, keepsSize: !PictureSettings.easesOff)
        let betweens = PictureSettings.smoothsMotion && !film.isHDR && SMPVFrameStage.can(Shaders.betweenPictures, width: Int32(film.width), height: Int32(film.height), bits: Int32(film.bits))
        // PPlay's network for anime goes before the viewer's own shaders, where there is time for it.
        let upscales = upscalesAnime && planned(preset, size, betweens: betweens).last?.contains(where: Shaders.isForAnime) == true
        wish.upscales = upscales
        if let files = look.ownShaders, !upscales {
            let effects = SMPVEnhancedHDR.effects() ?? [], use = usable(files.filter { !effects.contains($0) })
            if film.isHDR, use.isEmpty { wish.effect = files.lazy.compactMap { effects.firstIndex(of: $0) }.first.map(UInt.init) }
            wish.sizes = use.isEmpty ? [] : ShaderSet.ladder(use).map { (betweens ? [Shaders.betweenPictures] : []) + noise + $0 }
        } else if PicturePlan.mayTouch(film) {
            wish.sizes = planned(preset, size, betweens: betweens).map { (names: [String]) in
                let first = names.first == Shaders.betweenPictures ? 1 : 0
                return Array(names.prefix(first)) + noise + names.dropFirst(first)
            }
            wish.isQuiet = preset == .plain && noise.isEmpty && !upscales
            if preset == .plain, !noise.isEmpty, !upscales { wish.sizes = [noise] }
        } else {
            wish.isLeftAlone = preset != .plain
        }
        if wish.sizes.isEmpty, !noise.isEmpty { wish.sizes = [noise] }
        // There the film keeps its own brightness and all that it says about it.
        if film.isHDR, !noise.isEmpty, wish.sizes == [noise], wish.effect == nil, wish.colours.arePlain, secondEnd == .nothing, shrinks(to: size) || growsHDR(to: size) {
            wish.sizes = []
            wish.quiets = true
            wish.isLeftAlone = false
        }
        // Shader-free 50/60 fps ordinary films that get smaller go through PPSecondLayer (YUV-to-YUV, 8 frames ahead) instead of SMPVEnhancedHDR.
        let fastYUV = !film.isHDR && fps >= 31 && secondEnd == .nothing && shrinks(to: size)
        if !film.isHDR, !fastYUV, wish.sizes.isEmpty, wish.colours.arePlain, look.ownShaders == nil, preset != .saver, shrinks(to: size) || grows(to: size) {
            wish.sizes = [[]]
            wish.isQuiet = true
            wish.isLeftAlone = false
        }
        if film.isHDR, wish.sizes.isEmpty, wish.effect == nil, !wish.colours.arePlain { wish.effect = UInt(SMPVEnhancedHDR.effects().count) }
        // Colours of an ordinary film are changed while it is drawn, whatever else is done to it.
        if !film.isHDR, wish.sizes.isEmpty, !wish.colours.arePlain { wish.sizes = [[]] }
        let known = wishes?.now
        // Of a title that nobody knows, only the viewer's preset says that it is drawn. That counts here while the network for anime draws it.
        wish.isDrawn = known?.isAnime == true || known?.isDrawn == true || upscales
        if !film.isHDR, showsHDR {
            wish.lift = look.lifted(savesPower: ProcessInfo.processInfo.isLowPowerModeEnabled)
            if wish.lift != .off {
                wish.glow = look.glow ?? PictureSettings.glow
                if wish.lift == .release { wish.recipe = .best(imdb: known?.imdb, isAnime: known?.isAnime == true).with(wish.glow) }
                if wish.sizes.isEmpty { wish.sizes = [[]] }
            }
        }
        // The way of releases brings its own. A television has the contrast that was set there.
        if !film.isHDR, wish.lift != .release, !PictureDisplay.hasTelevision, !ProcessInfo.processInfo.isLowPowerModeEnabled {
            // The usual one is no reason to draw a film that is left to Apple because it has too many pictures a second, or to save power.
            let hasTime = !wish.sizes.isEmpty || fps < 31 && preset != .saver
            if room != .usual || hasTime && !PictureDisplay.isReference { wish.room = room }
            if wish.room != .bright, wish.sizes.isEmpty { (wish.sizes, wish.isQuiet) = ([[]], true) }
        }
        let isAnime = wish.isDrawn || (preset.kind ?? .film) != .film
        // What is drawn never had any.
        if grain != .off, !film.isHDR, !isAnime, !PictureDisplay.hasTelevision, !ProcessInfo.processInfo.isLowPowerModeEnabled {
            wish.grain = grain
            if wish.sizes.isEmpty { wish.sizes = [[]] }
        }
        wish.isHeld = !film.isHDR && !wish.isEmpty && (isAnime || wish.names.contains { Shaders.isForAnime($0) || $0.hasPrefix("Anime4K") && !noise.contains($0) })
        // Not for who wants a film exactly as it is, nor after a step of the presets that does the same.
        wish.isSmooth = !film.isHDR && film.bits <= 8 && !wish.isEmpty && PictureSettings.steps.bands != PicturePlan.Bands.off.rawValue
            && (preset != .cinema || look.ownShaders != nil) && !wish.names.contains { $0.hasPrefix("Deband") }
        if film.dolbyProfile > 0, !wish.isEmpty {
            let mode = PictureSettings.dolby
            wish.dolby = !wish.colours.arePlain && mode != .hdr ? .rebuilt : mode
        }
        // What draws a film gets its pictures as they are stored, and only Apple's own layer turns them.
        if film.isTurned {
            let isAsked = !wish.isQuiet || !wish.colours.arePlain || wish.lift != .off
            return Wish(isLeftAlone: wish.isLeftAlone, isLying: isAsked && (!wish.isEmpty || wish.quiets))
        }
        return wish
    }

    /// Whether this film has more dots than its place on the screen, such as one in 4K, and is made smaller here. Apple does that softly: of the
    /// finest detail that the screen can show, about a tenth is lost, and PPlay's way keeps nearly all of it. In HDR and Dolby Vision Apple still
    /// shows what PPlay made smaller, with the film's own data, so its brightness stays the same.
    func shrinks(to size: CGSize) -> Bool {
        let by = grown(to: size)
        return by > 0.08 && by < 0.99 && (!film.isHDR || PictureSettings.sharpensHDR) && hasTime(for: size)
    }

    /// Whether this ordinary film is made a little larger here, by less than the networks begin with. Apple's
    /// way is at its softest there: in 1080p, 1.09 times larger, a film loses 0.11 of 10 (ColorVideoVDP, eight films).
    private func grows(to size: CGSize) -> Bool { !film.isHDR && film.width > 0 && grown(to: size) > 1.01 && hasTime(for: size) }

    private func grown(to size: CGSize) -> Double { film.width > 0 ? size.width * (scale ?? 1) / Double(film.width) : 0 }

    private func hasTime(for size: CGSize) -> Bool {
        let scale = scale ?? 1
        return !ProcessInfo.processInfo.isLowPowerModeEnabled && !PictureDisplay.hasTelevision
            && Self.hasTime(fps: fps, isHDR: film.isHDR, dots: size.width * scale * size.height * scale, speed: PictureDisplay.now.speed)
    }

    /// Whether a graphics chip sizes films with this many pictures a second in less than two fifths of the time. An M1 Pro takes 3.3 ms (6.7 ms paced)
    /// for 3.3 million dots. Every chip has the time up to 30 pictures, and above that up to 60 fps when its GPU budget allows (shader-free 50/60 fps
    /// ordinary films share the lightweight YUV-to-YUV path with HDR). A film in HDR on a screen with more dots than 4K depends on the chip.
    static func hasTime(fps: Double, isHDR: Bool, dots: Double, speed: Double) -> Bool {
        fps < 31 && !(isHDR && dots > 9e6) || fps < 61 && 0.9 * dots / 1e6 / max(0.05, speed) < 400 / (fps > 0 ? fps : 24)
    }

    /// Whether this film in HDR is made larger here, or has as many dots as its place already. Apple does that softly, and colour, of which such
    /// films have very little, even more so: between 0.02 and 0.8 of 10 at most sizes, more in drawn films (30 December, real masters).
    func growsHDR(to size: CGSize) -> Bool { film.isHDR && PictureSettings.sharpensHDR && grown(to: size) >= 0.99 && hasTime(for: size) }

    /// Whether PPlay's network does that. It learned from ordinary films, and one trained on
    /// HDR was hardly closer (0.07 dB). As with films in 4K Apple shows the result with the film's own data.
    func enlargesHDR(to size: CGSize) -> Bool {
        guard growsHDR(to: size), film.width < 3000, fps < 31,
              SMPVFrameStage.can(PPLargerNetwork, width: Int32(film.width), height: Int32(film.height), bits: 10) else { return false }
        return grown(to: size) >= 1.05
    }

    /// Whether the viewer wants that for this film, and it is one that the network can take.
    private var upscalesAnime: Bool { look.wantsUpscaling(isAnime: wishes?.now.isAnime == true) && Shaders.canUpscaleAnime(film) }

    private func planned(_ preset: PicturePreset, _ size: CGSize, betweens: Bool) -> [[String]] {
        let scale = scale ?? 1
        let source = PicturePlan.Source(width: film.width, height: film.height, bits: film.bits, fps: fps > 0 ? fps : 24, megabits: megabits,
                                        kind: look.kind(wishes?.now), hdr: film.isHDR,
                                        dense: film.codec == .hevc || film.codec == .av1)
        var display = PictureDisplay.now
        (display.width, display.height) = (size.width * scale, size.height * scale)
        display.hasExtras = true
        if SMPVFrameStage.can("Neural engine ArtCNN_C4F32", width: Int32(film.width), height: Int32(film.height), bits: Int32(film.bits)) { display.neural = SMPVFrameStage.engineSpeed }
        var steps = PictureSettings.steps
        if let luma = steps.luma, luma == .apple || luma == .model,
           !SMPVFrameStage.can(luma == .apple ? "Apple upscaler" : "Neural model", width: Int32(film.width), height: Int32(film.height), bits: Int32(film.bits)) { steps.luma = nil }
        let plan = PicturePlan.make(preset, for: source, on: display, steps: steps, fillsIn: betweens, upscalesAnime: upscalesAnime, lines: PictureSettings.animeLines)
        let ladder = plan.ladder.map(\.shaders)
        if ladder.last?.isEmpty == false { return ladder }
        // Apple enlarges a little softly. Drawing it here is sharper, and only worth the work where it shows. RAVU keeps slanted
        // edges smooth, for next to no more work than the plain way, which takes over where it is too much.
        guard PicturePlan.enlarges(source, display) > 1.25, !display.savesPower, preset != .saver else { return [] }
        // PPlay's own network comes closer still, where the neural engine has time for it.
        let best = PicturePlan(luma: .film), fits = display.neural > 0 && best.cost(source, display) <= PicturePlan.allowance(source, display, chosen: false)
        return [[], PicturePlan(luma: .ravu).shaders] + (fits ? [best.shaders] : [])
    }

    /// Without those that are gone or can't be drawn here, and says so once.
    private func usable(_ files: [String]) -> [String] {
        files.filter { file in
            guard let problem = Shaders.problem(file) else { return true }
            if told.insert(file).inserted { onNotice?(tr("\(Shaders.name(file)) isn’t used. \(problem.words)")) }
            return false
        }
    }

    // MARK: Drawing

    private var scale: CGFloat? { surface?.pixelScale.map { $0 * MPVConfigManager.shared().renderScaleFactor } }

    private func show(_ wish: Wish) {
        // Another way to treat Dolby Vision begins afresh, and so do a layer for HDR and pictures with more or fewer bits.
        let changesLayer = wish.lift != shown.lift && [wish.lift, shown.lift].contains { $0 == .off || $0 == .release }
        if wish.dolby != shown.dolby || changesLayer || bits(for: wish) != bits(for: shown) || wish.isEmpty { end(fades: true) }
        shown = wish
        if wish.isLying { return report(.elsewhere(tr("This video is stored turned, and only Apple’s own picture sets it upright. So it shows as it was made."))) }
        guard !wish.isEmpty else { return report(wish.isLeftAlone ? .leftAlone(hdr: film.isHDR) : .plain) }
        guard SMPVEnhancedHDR.ready else {
            // The first film since the app began. What draws it is made ready elsewhere, so that nothing on the screen has to wait.
            shown = Wish()
            SMPVEnhancedHDR.prepare { [weak self] in
                if let self, !self.observers.isEmpty { self.refresh() }
            }
            return report(wish.names.isEmpty && wish.effect == nil ? .plain : .preparing(wish.names))
        }
        // Only one of them draws.
        leaveSecond()
        guard renderer != nil || begin() else { return }
        guard let renderer else { return }
        renderer.keepsSize = wish.keepsSize
        renderer.colours = wish.colours.engine
        renderer.filmGamma = Float(wish.room.gamma)
        renderer.lift = wish.lift.peak(isDrawn: wish.isDrawn, glow: wish.glow)
        renderer.drawn = wish.isDrawn
        renderer.recipe = wish.recipe.engine
        renderer.tints = wish.recipe.tints
        renderer.smooths = wish.isSmooth
        renderer.grain = Float(wish.grain.strength)
        renderer.holds = wish.isHeld
        renderer.rights = wish.upscales
        renderer.withoutBetween = ownOnly != nil && wish.upscales
        if let effect = wish.effect { renderer.effect = effect } else { renderer.applySizes(wish.sizes) }
        if let dolby = wish.dolby { use(dolby) }
        renderer.comparing = showsOriginal
        cut()
        report(wish.names.isEmpty && wish.effect == nil ? .plain : .preparing(wish.names))
        watch()
    }

    private func begin() -> Bool {
        guard let surface, let scale else { return false }
        let next = SMPVEnhancedHDR()
        next.standard = !film.isHDR
        next.bits = bits(for: shown)
        next.fps = fps
        next.lift = shown.lift.peak(isDrawn: shown.isDrawn, glow: shown.glow)
        next.drawn = shown.isDrawn
        next.sharper = colourDetail
        next.recipe = shown.recipe.engine
        next.tints = shown.recipe.tints
        next.converts = shown.lift == .release
        next.room = { [weak surface] in surface.map(PictureDisplay.room) ?? 1 }
        #if os(macOS)
        next.view = surface
        #else
        next.screen = screen
        #endif
        guard next.start(above: surface.video, scale: scale, failure: { [weak self] in self?.failed() }) else {
            hasGivenUp = true
            report(.stopped(tr("Shaders can’t be drawn on this device.")))
            return false
        }
        next.onSize = { [weak self] names, _ in
            guard let self else { return }
            if self.ownOnly == nil, let renderer = self.renderer, renderer.withoutBetween, let surface = self.surface {
                self.ownOnly = (self.film.width * self.film.height, surface.bounds.width * surface.bounds.height, Self.isHot)
                PlayerLog.note("Smoother motion is left out beside the network for anime: \(renderer.stageNote ?? "it can’t be made")")
            }
            self.report(self.state(of: names ?? []))
        }
        renderer = next
        began = .now
        speedChanged()
        return true
    }

    /// How many times as much of light's finest detail colour gets as usual. Compression takes the finest colour first, so a film with few bits has the most
    /// to gain, and one with many the most to lose. What is best for how many bits was measured with films whose originals are known.
    private var colourDetail: Double { Self.colourDetail(film, fps: fps, megabits: megabits) }

    static func colourDetail(_ film: Film, fps: Double, megabits: Double) -> Double {
        guard megabits > 0, film.width > 0, film.height > 0 else { return 1 }
        // For each dot of each picture. H.264 needs more bits to come as far, and so does a film with fewer dots.
        var bits = megabits * 1e6 / (Double(film.width * film.height) * max(10, fps > 0 ? fps : 24))
        if film.codec != .hevc, film.codec != .av1 { bits *= 0.6 }
        if film.width < 3000 { bits /= 1.5 }
        // An ordinary film loses nothing by it until it has twice as many.
        let (most, few, many) = film.isHDR ? (2.3, 0.15, 0.38) : (3, 0.36, 0.8)
        return 1 + (most - 1) * min(1, max(0, log2(many / bits) / log2(many / few)))
    }

    /// Stored again, a film always has ten bits. What Apple has for pictures in between and for enlarging only takes eight.
    private func bits(for wish: Wish) -> Int32 {
        film.isRedrawn && !wish.sizes.joined().contains { [Shaders.betweenPictures, "Apple upscaler"].contains($0) } ? 10 : Int32(film.bits)
    }

    /// - Parameter fades: the film goes on here without what was drawn, so that doesn't go at once.
    private func end(fades: Bool = false) {
        check?.invalidate()
        check = nil
        if renderer?.displaying == true { (leftDrawing, leftLoad) = (note, load) }
        // One that fades already goes on with it when nothing has been drawn since.
        if !fades || renderer != nil {
            leaving?.stop()
            leaving = fades ? renderer : nil
        }
        if fades { renderer?.leave() } else { renderer?.stop() }
        renderer = nil
    }

    private func use(_ mode: DolbyMode) {
        guard let renderer, !renderer.dolbyEnabled else { return }
        switch mode {
        case .hdr: break
        case .edges: renderer.enableNativeDetail()
        case .own:
            renderer.enableSourceMetadata { [weak self] in
                self?.renderer?.enableNativeDetail()
                // Only news to someone who asked for it.
                if PictureSettings.pickedDolby() == .own { self?.onNotice?(tr("The film’s Dolby Vision data can’t be used here, so only its edges are sharper.")) }
            }
        case .rebuilt:
            renderer.enableDolby { [weak self] in self?.onNotice?(tr("Dolby Vision can’t be made for this here. The film shows in HDR.")) }
        }
    }

    /// What is used, next to what was wanted.
    private func state(of names: [String]) -> PictureState {
        guard upscalesInstead else { return names == shown.names ? .working(names) : .lighter(names) }
        let rest = names.filter { $0 != Shaders.betweenPictures }
        return rest == shown.names.filter { $0 != Shaders.betweenPictures } ? .withoutBetweens(rest) : .lighter(rest)
    }

    /// The renderer says when it changes to a lighter set, but not when the first one is there.
    private func watch() {
        check?.invalidate()
        check = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] timer in
            guard let self, let renderer = self.renderer else { return timer.invalidate() }
            // HDR shaders can have nothing to do for a film of this size.
            if renderer.status == "Inactive at this resolution" {
                timer.invalidate()
                return self.report(.working([]))
            }
            guard renderer.settled else { return }
            timer.invalidate()
            self.speedChanged()
            guard case .preparing = self.state else { return }
            let names = renderer.chain ?? []
            self.report(self.shown.effect != nil ? .working([self.words ?? ""]) : self.state(of: names))
        }
    }

    /// It stops by itself when it can't go on, and the film goes on without it.
    private func failed() {
        // One that went well for minutes has nothing to do with the next fault, and a long film can have several.
        if began.duration(to: .now) > .seconds(120) { retries = 0 }
        PlayerLog.note("What is drawn over the film stopped: \(renderer?.status ?? "no pictures came"), \(words ?? "nothing yet")")
        let status = renderer?.status, hadShaders = !(renderer?.chain ?? []).isEmpty && !shown.isQuiet, names = shown.names
        // Where no pictures came, the last one would lie over a film that goes on.
        end(fades: status == "Device too warm" || status == "Shaders too slow for playback")
        hasGivenUp = true
        isWarm = status == "Device too warm"
        defer { placeSecond() }
        if status == nil, retries < 3 {
            // No pictures came for a while, for example because the film was moved. That passes.
            retries += 1
            DispatchQueue.main.asyncAfter(deadline: .now() + 2 * Double(retries)) { [weak self] in
                guard let self, self.hasGivenUp, self.away == nil else { return }
                self.again()
            }
            return
        }
        // Whoever wants it anyway is told when even that isn't possible.
        if !isWarm && !shown.keepsSize && !["Shader compilation failed", "Shader stack exceeds Metal limits"].contains(status) {
            report(.tooMuch)
            if hadShaders, told.insert("too much").inserted { onNotice?(tr("This was too much work for this device, so the film plays as it was made. Under Picture you can keep it on anyway.")) }
            return
        }
        let words = isWarm ? tr("Shaders are off while this device cools down.")
            : status == "Shader compilation failed" ? tr("One of these shaders doesn’t work, so the film plays without them.")
            : status == "Shader stack exceeds Metal limits" ? tr("Together these shaders need more memory than there is for this film.")
            : tr("This device can’t draw these shaders for this film at all, so it plays as it was made.")
        report(.stopped(words))
        if hadShaders { onNotice?(words) }
        if status == "Shader compilation failed" { findBroken(names) }
    }

    /// Only a full translation finds every mistake.
    private func findBroken(_ names: [String]) {
        let paths = names.filter { Shaders.isShader(name: $0) }.map { ($0, Shaders.path($0)) }
        Task.detached { [weak self] in
            for (name, path) in paths {
                guard let problem = SMPVMetalGraph.problem(with: path, directory: SMPVEnhancedHDR.directory(), needsMPV: nil) else { continue }
                let words = tr("\(Shaders.name(name)) doesn’t work. \(tr(known: problem))")
                return await MainActor.run { [weak self] in self?.report(.stopped(words)) }
            }
        }
    }

    private func again() {
        hasGivenUp = false
        let wish = shown
        shown = Wish()
        show(wish)
        placeSecond()
    }

    private func cut() {
        guard let renderer, let surface else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let all = surface.bounds
        renderer.shownIn = split.map { CGRect(x: all.width * $0, y: 0, width: all.width * (1 - $0), height: all.height) } ?? .null
        CATransaction.commit()
    }

    private func report(_ next: PictureState) {
        var next = next
        if shown.isQuiet {
            switch next {
            case .preparing, .working, .lighter, .tooMuch: next = .plain
            default: break
            }
        }
        state = next
        onState?(next)
    }
}
