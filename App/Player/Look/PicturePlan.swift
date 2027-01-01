import Foundation

/// Which shaders a film gets, from what it, the screen and the device are.
///
/// The choices and costs come from StremioMPV, where they were measured with real footage that was made smaller, compressed
/// and enlarged again. In short:
/// - Films and drawings from 1.2 times on: PPlay's own network, which was trained on films as they are streamed (28 December). It makes
///   the colour as well (29 December). For anime it is closer than the others with many bits and with few.
/// - Films where there is no neural engine for it: FSRCNNX, and RAVU where there is little time. Shaders for colour change next to nothing.
/// - Films from poor streams, without that: ArtCNN DS, which takes off what compression left. On a clean film it takes off grain.
/// - Drawings without it: FSRCNNX from good files, and ArtCNN DS or CuNNy for the rest. Who wants a drawing repaired gets ArtCNN DS.
/// - Up to 1.3 times without it: RAVU. SSimSuperRes came out further from the original than plain sizing (27 December).
/// - Colour of drawings, without PPlay's own: ArtCNN's network where there is time for it, and CfL for streams.
/// - Anime, for who turned "Upscale anime" on: PPlay's network for anime, whatever the preset, wherever there is time for it.
/// - Anime4K, CAS and sharpening end up further from the original than plain sizing does, so only who asks for them gets them.
struct PicturePlan: Equatable {
    enum Kind { case film, drawn, anime }
    enum Bands: Int { case off, light, medium, strong }

    /// What enlarges the picture. Anime4K also restores it.
    enum Luma: String, Codable, CaseIterable {
        case plain, fine, network, film, artCNN16, artCNN32, artCNN16Clean, artCNN32Clean, artCNN16Sharp, artCNN32Sharp, anime4K
        case cuNNy16, cuNNy32, nnedi64, nnedi128, ravu, apple, metalFX, model

        /// The networks that make a film twice as large, before it is sized for the screen. They begin at 1.3 times, and the one for films at 1.2.
        var doubles: Bool { isArtCNN || self == .network || self == .cuNNy16 || self == .cuNNy32 }
        var isArtCNN: Bool { [.film, .artCNN16, .artCNN32, .artCNN16Clean, .artCNN32Clean, .artCNN16Sharp, .artCNN32Sharp].contains(self) }
        /// Only drawn over Apple's player.
        var needsApple: Bool { [.apple, .metalFX, .model].contains(self) }
    }

    enum Chroma: String, Codable, CaseIterable { case plain, fromLuma, bilateral, artCNN }

    struct Source: Equatable {
        var width = 1920, height = 1080, bits = 8
        var fps = 24.0
        /// A second, or 0 when nobody said.
        var megabits = 0.0
        var kind = Kind.film
        var hdr = false
        /// HEVC or AV1, which come as far with fewer bits.
        var dense = false
    }

    struct Display: Equatable {
        /// In its own dots.
        var width = 0.0, height = 0.0
        /// Of the graphics chip, next to an M1 Pro's.
        var speed = 0.5
        var isCharging = false, savesPower = false
        /// Of the neural engine, next to an M1's, or 0 where it can't be used.
        var neural = 0.0
        /// The large networks are only fast enough where they are drawn over Apple's player.
        var hasExtras = false
    }

    var luma = Luma.plain
    /// Of Anime4K, from 0 to 3.
    var size = 0
    var chroma = Chroma.plain
    var bands = Bands.off
    /// SSimDownscaler where the film is larger than the screen. Only for who picks it: PPlay's own sizing keeps more, and stays closer (PPSizing.h).
    var keepsTexture = false
    var sharpens = false
    /// Makes a picture between every two.
    var fillsIn = false
    /// `film` is PPlay's network for anime then, which has two layers more than the one for films.
    var drawsAnime = false
    /// How bold that makes the lines.
    var lines = AnimeLines.natural

    /// Presets leave HDR as it was made, and a 4K film has all that these screens can show.
    static func mayTouch(width: Int, hdr: Bool) -> Bool { !hdr && width > 0 && width < 3000 }
    static func mayTouch(_ film: Film) -> Bool { mayTouch(width: film.width, hdr: film.isHDR) }

    /// How many times as large a film has to be shown for PPlay's network for anime.
    static let animeBegins = 1.2

    /// - Parameter upscalesAnime: a drawing gets PPlay's network for anime in place of whatever else would enlarge it.
    static func make(_ preset: PicturePreset, for source: Source, on display: Display, steps: PictureSteps = PictureSteps(),
                     fillsIn: Bool = false, upscalesAnime: Bool = false, lines: AnimeLines = .natural) -> PicturePlan {
        var plan = PicturePlan(), film = source
        plan.fillsIn = fillsIn
        guard mayTouch(width: film.width, hdr: film.hdr), film.height > 0 else { return plan }
        let by = enlarges(film, display)
        // Who turned it on chose it, so it gets as much time as other choices do. Bands are smoothed on the graphics chip, beside the network. Pictures in
        // between don't count: what draws the film times both, and leaves those out before anything of the network goes.
        if upscalesAnime, source.kind != .film, by > animeBegins, display.neural > 0, hasTimeForAnime(film, display) {
            (plan.luma, plan.drawsAnime, plan.lines) = (.film, true, lines)
        }
        guard preset != .plain, preset != .own else { return plan }
        let limit = allowance(film, display, chosen: preset.saysWhatItIs), area = Double(film.width * film.height) / 1e6
        // Small films gain from RAVU for next to nothing.
        let isSmall = preset == .saver && display.hasExtras && by >= 1.6
        if preset == .saver || preset == .automatic && display.savesPower, steps.areAutomatic {
            if !plan.drawsAnime { plan.luma = isSmall ? .ravu : .plain }
            return plan
        }
        film.kind = preset.kind ?? film.kind
        let isDrawn = film.kind != .film, repairs = preset == .filmRepair || preset == .animeRepair, bits = film.share * (film.dense ? 1.7 : 1)
        // A film is taken to be clean until its size says otherwise, and a drawing the other way round.
        let isWorn = repairs || (isDrawn ? bits <= 0.1 : bits > 0 && bits < 0.15)
        func fits(_ luma: Luma, size: Int = 0) -> Bool {
            // A large network of 1080p takes more memory than there is.
            if luma == .artCNN32 || luma == .artCNN32Sharp, area > 1.5 { return false }
            var next = plan
            (next.luma, next.size) = (luma, size)
            return next.cost(film, display) <= limit
        }

        plan.bands = preset == .cinema ? .off : repairs ? .strong : bands(for: film)
        if preset == .old, plan.bands == .off { plan.bands = .light }

        // PPlay's own is closer than the others, for drawings too. It is made for the neural engine.
        let own = by > 1.2 && display.neural > 0 && fits(.film)
        let small: Luma = isDrawn && display.neural <= 0 ? .cuNNy16 : .artCNN16Sharp
        if plan.drawsAnime { plan.luma = .film }
            else if by <= 1.02 { plan.luma = .plain }
            else if preset == .cinema { plan.luma = own ? .film : .ravu }
            else if isSmall { plan.luma = .ravu }
            else if preset == .animeRepair, !display.hasExtras {
                plan.luma = .anime4K
                plan.size = [display.isCharging ? 2 : 1, 1].first { fits(.anime4K, size: $0) } ?? 0
            } else if by <= 1.3 || own && preset != .animeRepair { plan.luma = own ? .film : .ravu }
            // For films the large one is hardly closer.
            else if isWorn, display.hasExtras, isDrawn, fits(.artCNN32Sharp) { plan.luma = .artCNN32Sharp }
            else if isWorn, display.hasExtras, fits(small) { plan.luma = small }
            else { plan.luma = fits(.network) ? .network : isDrawn && fits(.artCNN16) ? .artCNN16 : .ravu }

        if let luma = steps.luma, !plan.drawsAnime {
            if luma != plan.luma { plan.size = luma == .anime4K ? 1 : 0 }
            plan.luma = luma
        }
        if isDrawn { plan.colour(film, display, bits: bits, limit: limit, small: steps.luma == nil ? small : nil) }
        if let chroma = steps.chroma { plan.chroma = chroma }
        if let keeps = steps.keepsTexture { plan.keepsTexture = keeps }
        if let bands = steps.bands.flatMap(Bands.init) { plan.bands = bands }
        plan.sharpens = steps.sharpens
        return plan
    }

    /// - Parameter small: what brightness may do with instead, to make room.
    private mutating func colour(_ film: Source, _ display: Display, bits: Double, limit: Double, small: Luma?) {
        func with(_ chroma: Chroma, luma: Luma? = nil) -> PicturePlan? {
            var next = self
            next.chroma = chroma
            if let luma { next.luma = luma }
            return next.cost(film, display) <= limit ? next : nil
        }
        // PPlay's own network makes the colour as well, where the neural engine runs it.
        if luma == .film, display.neural > 0 { return }
        let hasNetwork = display.hasExtras && luma.doubles && film.width * film.height <= 1_500_000
            && (film.kind == .anime ? !(bits > 0 && bits < 0.02) : bits > 0.25)
        // It adds more than the larger network for brightness does, so that one makes room.
        if hasNetwork, let better = with(.artCNN) ?? (luma == .artCNN32Sharp ? small.flatMap { with(.artCNN, luma: $0) } : nil) {
            self = better
        } else if film.kind == .drawn {
            self = with(bits > 0.25 ? .bilateral : .fromLuma) ?? self
        } else if bits > 0, bits < 0.09 {
            self = with(.fromLuma) ?? self
        }
    }

    /// The next one with less work that still looks much the same, or the same one when there is none.
    var lighter: PicturePlan {
        var plan = self
        if chroma == .artCNN {
            plan.chroma = .plain
            return plan
        }
        switch luma {
        case .model, .artCNN32: plan.luma = .artCNN16
        case .anime4K where size > 0: plan.size -= 1
        case .artCNN32Clean: plan.luma = .artCNN16Clean
        case .artCNN32Sharp: plan.luma = .artCNN16Sharp
        case .nnedi128: plan.luma = .nnedi64
        case .cuNNy32: plan.luma = .cuNNy16
        // Those run on the neural engine where there is one. What follows needs the graphics chip, and grows with the screen.
        case .film, .artCNN16, .artCNN16Clean, .artCNN16Sharp, .network, .nnedi64, .cuNNy16: plan.luma = .ravu
        case .anime4K, .ravu, .apple, .metalFX: plan.luma = .plain
        case .fine: (plan.luma, plan.chroma, plan.keepsTexture, plan.sharpens) = (.plain, .plain, false, false)
        case .plain where plan.chroma != .plain || plan.keepsTexture || plan.sharpens:
            (plan.chroma, plan.keepsTexture, plan.sharpens) = (.plain, false, false)
        case .plain where plan.fillsIn: plan.fillsIn = false
        case .plain: plan.bands = .off
        }
        return plan
    }

    /// The same with less work, so many steps down. The last ones leave the picture as it was.
    func lighter(by steps: Int) -> PicturePlan { (0..<max(0, steps)).reduce(self) { plan, _ in plan.lighter } }

    /// All of them, the lightest first and this one last.
    var ladder: [PicturePlan] {
        var all = [self]
        while let last = all.first, last.lighter != last { all.insert(last.lighter, at: 0) }
        return all
    }

    /// In the order they run. The names of the bands and of what isn't a shader are the engine's.
    var shaders: [String] {
        var names: [String] = []
        if fillsIn { names.append(Shaders.betweenPictures) }
        switch bands {
        case .off: break
        case .light: names.append("Deband light")
        case .medium: names.append("Deband")
        case .strong: names.append("Deband strong")
        }
        switch luma {
        case .plain, .fine: break
        case .network: names.append("FSRCNNX_x2_16-0-4-1.glsl")
        case .film: names.append(drawsAnime ? Shaders.forAnime(lines) : "ArtCNN_C4F16_Film.glsl")
        case .artCNN16: names.append("ArtCNN_C4F16.glsl")
        case .artCNN32: names.append("ArtCNN_C4F32.glsl")
        case .artCNN16Clean: names.append("ArtCNN_C4F16_DN.glsl")
        case .artCNN32Clean: names.append("ArtCNN_C4F32_DN.glsl")
        case .artCNN16Sharp: names.append("ArtCNN_C4F16_DS.glsl")
        case .artCNN32Sharp: names.append("ArtCNN_C4F32_DS.glsl")
        case .cuNNy16: names.append("CuNNy-4x16-DS.glsl")
        case .cuNNy32: names.append("CuNNy-8x32-DS.glsl")
        case .nnedi64: names.append("nnedi3-nns64-win8x4.glsl")
        case .nnedi128: names.append("nnedi3-nns128-win8x4.glsl")
        case .ravu: names.append("ravu-zoom-ar-r3.glsl")
        case .apple: names.append("Apple upscaler")
        case .metalFX: names.append("MetalFX")
        case .model: names.append("Neural model")
        case .anime4K: names += ShaderSet.anime4K(size: size)
        }
        switch chroma {
        case .plain: break
        case .fromLuma: names.append("CfL_Prediction.glsl")
        case .bilateral: names.append("KrigBilateral.glsl")
        case .artCNN: names.append("ArtCNN_C4F32_Chroma.glsl")
        }
        if luma == .fine { names.append("SSimSuperRes.glsl") }
        if keepsTexture { names.append("SSimDownscaler.glsl") }
        if sharpens { names.append("adaptive-sharpen.glsl") }
        return names
    }

    // MARK: What it costs

    static func enlarges(_ film: Source, _ display: Display) -> Double {
        guard film.width > 0, film.height > 0, display.width > 0, display.height > 0 else { return 1 }
        return min(display.width / Double(film.width), display.height / Double(film.height))
    }

    /// Milliseconds that an M1's neural engine takes for a million dots with PPlay's own networks. The one for anime has nine layers, the other seven.
    private static let networkCost = 11.8, animeCost = 14.6

    /// Milliseconds for a picture.
    func cost(_ film: Source, _ display: Display) -> Double {
        let inside = Double(film.width * film.height) / 1e6, outside = inside * pow(Self.enlarges(film, display), 2)
        var time = 1.2 * outside, beside = 0.0
        switch luma {
        case .plain, .apple, .metalFX: break
        case .fine: time += 0.45 * outside
        case .network, .cuNNy16: time += 8 * inside
        // The neural engine takes half as long for these, and draws less power.
        // It works on the next picture while the graphics chip draws this one, so the slower of them counts (timed on an M1 Pro, 29 December).
        case .film where display.neural > 0:
            time += 0.2 * outside
            beside = max(0, (drawsAnime ? Self.animeCost : Self.networkCost) * inside / display.neural - time / max(0.05, display.speed))
        case .film: time += 10 * inside
        case .artCNN16, .artCNN16Clean, .artCNN16Sharp: if display.neural > 0 { beside = 9 * inside / display.neural } else { time += 10 * inside }
        case .artCNN32, .artCNN32Clean, .artCNN32Sharp: if display.neural > 0 { beside = 17 * inside / display.neural } else { time += 34 * inside }
        case .anime4K: time += [2.9, 3.5, 8.7, 14][min(3, max(0, size))] * inside
        case .model: time += 40 * inside
        case .nnedi64: time += 9 * inside
        case .nnedi128: time += 17 * inside
        case .cuNNy32: time += 58 * inside
        case .ravu: time += 0.2 * outside
        }
        // Those for colour work at the size that brightness has by then.
        if chroma != .plain { time += (chroma == .artCNN ? 33 : !luma.doubles ? 1.2 : chroma == .bilateral ? 3.4 : 2.2) * inside }
        if bands != .off { time += 0.4 * inside }
        if keepsTexture { time += 0.8 * outside }
        if sharpens { time += 0.8 * outside }
        // With pictures in between, everything is drawn twice as often.
        return (time / max(0.05, display.speed) + beside) * (fillsIn ? 2 : 1)
    }

    /// How much of the time between two pictures to spend. Less from the battery, to keep the device cool, but someone who
    /// chose what the film is gets more.
    static func allowance(_ film: Source, _ display: Display, chosen: Bool) -> Double {
        between(film) * (display.isCharging ? 0.7 : chosen ? 0.6 : 0.4)
    }

    /// Milliseconds between two pictures.
    private static func between(_ film: Source) -> Double { 1000 / min(120, max(10, film.fps > 0 ? film.fps : 24)) }

    /// Whether PPlay's network for anime keeps up with a film, for who turned it on.
    private static func hasTimeForAnime(_ film: Source, _ display: Display) -> Bool {
        let allowed = allowance(film, display, chosen: true)
        if PicturePlan(luma: .film, drawsAnime: true).cost(film, display) <= allowed { return true }
        // The neural engine works beside the graphics chip, so each has the time for itself, and the engine draws less power. An M1 needs that for 25
        // and 30 pictures a second. With 60 the engine would hardly ever rest. What is left for the chip is as much work as RAVU.
        let engine = animeCost * Double(film.width * film.height) / 1e6 / display.neural
        return film.fps < 31 && engine <= 0.92 * between(film) && PicturePlan(luma: .ravu).cost(film, display) <= allowed
    }

    private static func bands(for film: Source) -> Bands {
        let bits = film.share, drawn = film.kind != .film
        if film.bits > 8 { return drawn && bits > 0 && bits < 0.03 ? .light : .off }
        if drawn { return bits > 0.15 ? .light : .medium }
        return bits > 0.3 ? .off : .light
    }

    /// How fast a graphics chip is, by the name it gives. Only where to begin, because the engine notices when it is too slow.
    static func speed(ofChip name: String) -> Double {
        let known = [("Max", 1.8), ("Ultra", 3), ("M1 Pro", 1), ("M1", 0.55), ("M2", 0.75), ("M3", 0.85), ("A14", 0.25), ("A15", 0.33), ("A16", 0.38)]
        if let speed = known.first(where: { name.contains($0.0) })?.1 { return speed }
        if name.contains(" M") { return 0.95 }
        return name.range(of: " A1[0-3]", options: .regularExpression) != nil ? 0.2 : 0.45
    }
}

private extension PicturePlan.Source {
    /// Bits for each dot of each picture, or 0 when nobody said. Good discs have five times as many as poor streams.
    var share: Double { megabits > 0 ? megabits * 1e6 / (Double(width * height) * max(10, fps)) : 0 }
}

/// Single steps that the viewer fixed by hand. `nil` leaves one to the preset.
struct PictureSteps: Codable, Equatable {
    var luma: PicturePlan.Luma?
    var chroma: PicturePlan.Chroma?
    var keepsTexture: Bool?
    var bands: Int?
    var sharpens = false

    var areAutomatic: Bool { self == PictureSteps() }
}

extension PicturePlan.Luma {
    var name: String {
        switch self {
        case .plain: tr("Plain sizing")
        case .fine: "SSimSuperRes"
        case .network: "FSRCNNX"
        case .film: tr("PPlay’s network for films")
        case .artCNN16: "ArtCNN"
        case .artCNN32: tr("ArtCNN, large")
        case .artCNN16Clean: tr("ArtCNN, cleaner")
        case .artCNN32Clean: tr("ArtCNN, cleaner, large")
        case .artCNN16Sharp: tr("ArtCNN, cleaner and sharper")
        case .artCNN32Sharp: tr("ArtCNN, cleaner and sharper, large")
        case .anime4K: "Anime4K"
        case .cuNNy16: "CuNNy"
        case .cuNNy32: tr("CuNNy, large")
        case .nnedi64: "NNEDI3"
        case .nnedi128: tr("NNEDI3, large")
        case .ravu: "RAVU"
        case .apple: tr("Apple’s upscaler")
        case .metalFX: "MetalFX"
        case .model: tr("Your Core ML model")
        }
    }

    var about: String {
        switch self {
        case .plain: tr("The least work")
        case .fine: tr("Sharper, but further from the original")
        case .network: tr("The closest for discs and good streams")
        case .film: tr("The closest for streamed films, trained on them")
        case .artCNN16: tr("For clean drawings")
        case .artCNN16Clean: tr("For drawings with noise or blocks")
        case .artCNN16Sharp: tr("The closest for poor streams")
        case .artCNN32, .artCNN32Clean, .artCNN32Sharp: tr("The same with three times the work")
        case .anime4K: tr("Bolder lines, further from the original")
        case .cuNNy16: tr("For anime from poor streams")
        case .cuNNy32: tr("Closer, with seven times the work")
        case .nnedi64: tr("No halos, but hardly closer than plain sizing")
        case .nnedi128: tr("The same with twice the work")
        case .ravu: tr("Closer than plain sizing, with next to no work")
        case .apple: tr("Very fast, for ordinary video up to 960 by 540")
        case .metalFX: tr("Made for games, softer on films")
        case .model: tr("From the models folder in Files")
        }
    }
}

extension PicturePlan.Chroma {
    var name: String {
        switch self {
        case .plain: tr("Plain")
        case .fromLuma: tr("From brightness")
        case .bilateral: "KrigBilateral"
        case .artCNN: "ArtCNN"
        }
    }
}

/// What became of a preset, for the viewer.
enum PictureState: Equatable {
    /// Nobody asked for anything.
    case plain
    /// HDR, or 4K.
    case leftAlone(hdr: Bool)
    /// Getting the shaders ready, which takes a moment the first time.
    case preparing([String])
    case working([String])
    /// The device couldn't keep up, so less is done or nothing.
    case lighter([String])
    /// All but pictures in between, which were too much beside PPlay's network for anime.
    case withoutBetweens([String])
    /// The device couldn't keep up at all, so nothing is done. The viewer can want it anyway.
    case tooMuch
    /// Off until something else is chosen, and why.
    case stopped(String)
    /// Where the picture is, nothing of ours can be drawn.
    case elsewhere(String)

    var words: String? {
        switch self {
        case .plain: nil
        case .leftAlone(true): tr("Presets leave HDR films as they were made. Your own shaders and the colours do work.")
        case .leftAlone(false): tr("Presets leave films in 4K as they were made, because they need no help. Your own shaders and the colours do work.")
        case .preparing: tr("Getting ready")
        case .working([]): tr("The picture needs no help on this screen.")
        case .working(let names): Self.does(names)
        case .lighter([]), .tooMuch: tr("This was too much work for this device, so the film plays as it was made.")
        case .stopped(let why), .elsewhere(let why): why
        case .lighter(let names), .withoutBetweens(let names): Self.does(names) + " " + tr("This device can’t do more with it.")
        }
    }

    /// What is on, in a word or two. `nil` when it is nothing.
    /// - Parameter isAnime: PPlay's network for anime has the name of the switch that turned it on, which is another one for cartoons.
    func short(isAnime: Bool = true) -> String? {
        switch self {
        case .plain, .leftAlone, .working([]), .lighter([]), .elsewhere: nil
        case .preparing: tr("Getting ready")
        case .working(let names), .withoutBetweens(let names): Shaders.title(names, isAnime: isAnime)
        case .lighter(let names): Shaders.title(names, isAnime: isAnime).map { tr("\($0), lighter") }
        case .stopped, .tooMuch: tr("Paused")
        }
    }

    /// The same where pictures in between have given way by themselves. Where they were all there was, nothing is left.
    var leavingOutBetweens: PictureState {
        switch self {
        case .working([Shaders.betweenPictures]): .lighter([])
        case .working(let names): .working(names.filter { $0 != Shaders.betweenPictures })
        case .lighter(let names): .lighter(names.filter { $0 != Shaders.betweenPictures })
        default: self
        }
    }

    /// Whether less is done than the viewer asked for, only because it is much work.
    var easedOff: Bool {
        switch self {
        case .lighter, .withoutBetweens, .tooMuch: true
        default: false
        }
    }

    private static func does(_ names: [String]) -> String {
        let clean = names.contains { $0.hasPrefix("Deband") }
        let restored = names.contains { $0.contains("Restore") }
        let sharp = names.contains { Shaders.group(of: $0) == .sharper }
        let coloured = names.contains { Shaders.group(of: $0) == .colour }
        let between = names.contains(Shaders.betweenPictures)
        let parts = [restored ? tr("restores its lines") : nil, sharp ? tr("enlarges it more finely") : nil, coloured ? tr("cleans up its colours") : nil,
                     clean ? tr("smooths bands in the sky and in shadows") : nil,
                     between ? tr("makes a picture between every two") : nil].compactMap { $0 }
        guard !parts.isEmpty else { return tr("Your shaders are on.") }
        return tr("For this film PPlay \(parts.formatted(.list(type: .and).locale(AppLanguage.locale(english: "en_GB")))).")
    }
}
