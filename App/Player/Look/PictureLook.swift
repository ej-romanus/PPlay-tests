import Foundation

/// What is done to a film's picture. All but the first and the last are filled in by what the film, the screen and the device
/// are.
enum PicturePreset: String, Codable, CaseIterable {
    /// The film as it was made, only sized for the screen.
    case plain
    /// By what kind of film it is.
    case automatic
    case cinema, film, filmRepair, anime, animeRepair, drawn, old, saver
    /// The shaders that the viewer picked.
    case own

    var name: String {
        switch self {
        case .plain: tr("As it was made")
        case .automatic: tr("Automatic")
        case .cinema: tr("Cinema")
        case .film: tr("Films")
        case .filmRepair: tr("Films, poor quality")
        case .anime: tr("Anime")
        case .animeRepair: tr("Anime, poor quality")
        case .drawn: tr("Animation")
        case .old: tr("Old films")
        case .saver: tr("Battery saver")
        case .own: tr("My shaders")
        }
    }

    var about: String {
        switch self {
        case .plain: tr("Only sized for the screen")
        case .automatic: tr("Fits the film, the screen and the battery")
        case .cinema: tr("Sharp sizing, nothing cleaned or smoothed")
        case .film: tr("The most detail for films and series")
        case .filmRepair: tr("Cleans off what heavy compression left")
        case .anime: tr("Sharp lines, as they were drawn")
        case .animeRepair: tr("Restores soft, old or compressed releases")
        case .drawn: tr("Clean edges and smooth colours")
        case .old: tr("For DVDs and old broadcasts")
        case .saver: tr("The least work, only for small films")
        case .own: tr("The ones you pick, in your order")
        }
    }

    /// The few that are offered first. The others are one step further.
    /// - Parameters:
    ///   - kind: what plays. The one made for that is among them.
    ///   - chosen: is always there, so that what is on can be seen.
    static func few(for kind: PicturePlan.Kind, chosen: PicturePreset? = nil) -> [PicturePreset] {
        let suited: PicturePreset = switch kind {
        case .film: .film
        case .anime: .anime
        case .drawn: .drawn
        }
        let few: [PicturePreset] = [.plain, .automatic, suited, .saver]
        guard let chosen, !few.contains(chosen) else { return few }
        return few + [chosen]
    }

    /// Someone who says what a film is gets more done to it.
    var saysWhatItIs: Bool { ![.plain, .automatic, .cinema, .saver].contains(self) }

    /// What a film is to whoever picks this one, or `nil` where it leaves that open.
    var kind: PicturePlan.Kind? {
        switch self {
        case .cinema, .film, .filmRepair: .film
        case .anime, .animeRepair: .anime
        case .drawn: .drawn
        case .plain, .automatic, .old, .saver, .own: nil
        }
    }
}

/// From -50 to 50 each, with 0 for the film's own.
struct PictureColours: Codable, Equatable {
    var brightness = 0
    var contrast = 0
    var saturation = 0
    var gamma = 0
    var hue = 0

    static let range = -50...50

    static let sliders: [(name: String, path: WritableKeyPath<PictureColours, Int>)] = [
        (tr("Brightness"), \.brightness), (tr("Contrast"), \.contrast), (tr("Colour"), \.saturation), (tr("Shadows"), \.gamma), (tr("Tint"), \.hue),
    ]

    var arePlain: Bool { self == PictureColours() }

    /// For what draws over Apple's player.
    var engine: SMPVColours {
        SMPVColours(brightness: Float(brightness) / 100, contrast: Float(contrast) / 100, saturation: Float(saturation) / 100,
                    gamma: Float(gamma) / 100, hue: Float(hue) / 100)
    }
}

/// How wide the picture is for its height. The names are mpv's.
enum PictureShape: String, Codable, CaseIterable {
    case own = "auto", wide = "16:9", widest = "21:9", tall = "16:10", classic = "4:3"

    var name: String { self == .own ? tr("The film’s own") : rawValue }

    var ratio: Double? {
        switch self {
        case .own: nil
        case .wide: 16.0 / 9
        case .widest: 21.0 / 9
        case .tall: 1.6
        case .classic: 4.0 / 3
        }
    }
}

/// An ordinary film in HDR, while it plays.
enum HDRLift: String, Codable, CaseIterable {
    case off, natural, strong
    /// Like the HDR version of a film that came out in both.
    case release

    /// "adaptive" was once a choice too: a small model that guessed each scene's brightness. In films that are sold it came no closer.
    init?(kept: String) { self.init(rawValue: kept == "adaptive" ? "release" : kept) }

    init(from decoder: Decoder) throws { self = HDRLift(kept: try decoder.singleValueContainer().decode(String.self)) ?? .off }

    var name: String {
        switch self {
        case .off: tr("Off")
        case .natural: tr("Natural")
        case .strong: tr("Strong")
        case .release: tr("Like HDR releases")
        }
    }

    var about: String {
        switch self {
        case .off: tr("Lights get no brighter than white.")
        case .natural: tr("Lights get up to twice as bright as white. All else stays as it was made.")
        case .strong: tr("Lights get up to three times as bright as white. All else stays as it was made.")
        case .release: tr("As in films that came out in both. Titles that were compared follow their own HDR version. Of the others, anime gets slightly deeper shade and no brighter lights, and the rest gets about half as bright again, with lights up to four times as bright.")
        }
    }

    /// How many times as bright as white. What was filmed has bright spots everywhere, so those go less far.
    func peak(isDrawn: Bool, glow: HDRGlow = HDRGlow()) -> Double {
        let usual = peak(isDrawn: isDrawn)
        // The way of releases has it in its recipe.
        return self == .off || self == .release ? usual : 1 + (usual - 1) * HDRGlow.times(glow.highlights)
    }

    private func peak(isDrawn: Bool) -> Double {
        switch self {
        case .off: 1
        case .natural: isDrawn ? 2 : 1.7
        case .strong: isDrawn ? 3.2 : 2.6
        case .release: 10      // 1,000 nits, which is what most releases stay below
        }
    }
}

/// How far an ordinary film goes in HDR, from -50 to 50 each, with 0 for what PPlay makes of it. Nobody knows what the HDR version of a title
/// would look like that never came out in both, so this is for the viewer's own eyes.
struct HDRGlow: Codable, Equatable {
    /// Everything: twice as bright at 50, half at -50.
    var brightness = 0
    /// Only lights and other bright tones.
    var highlights = 0

    static let range = PictureColours.range
    static let sliders: [(name: String, path: WritableKeyPath<HDRGlow, Int>)] = [(tr("Brightness"), \.brightness), (tr("Highlights"), \.highlights)]

    var isPlain: Bool { self == HDRGlow() }

    /// How many times as bright.
    static func times(_ value: Int) -> Double { pow(2, Double(value) / 50) }
}

/// How crisp and dark PPlay makes the lines of anime. All take the same time.
enum AnimeLines: Int, CaseIterable {
    case asDrawn = -2, softer, natural, bolder, boldest

    var name: String {
        switch self {
        case .asDrawn: tr("Almost as drawn")
        case .softer: tr("Softer")
        case .natural: tr("Natural", "lines")
        case .bolder: tr("Bolder")
        case .boldest: tr("Boldest")
        }
    }
}

/// How one film or series is shown.
struct PictureLook: Codable, Equatable {
    /// `nil` for what Settings says.
    var preset: PicturePreset?
    var colours = PictureColours()
    var shape = PictureShape.own
    var reducesNoise = false
    /// The shaders for `.own`, or `nil` for those in Settings.
    var shaders: [String]?
    /// `nil` for what Settings says.
    var lift: HDRLift?
    /// `nil` for what counts for every film.
    var glow: HDRGlow?
    /// Whether PPlay's network for anime enlarges this one, or `nil` for what Settings says: all anime or none. Nothing tells a cartoon that is
    /// drawn with lines from one that isn't, so a viewer turns it on for each. `false` keeps the switch for a title that nobody knows.
    var upscales: Bool?

    var isPlain: Bool { self == PictureLook() }
    /// Nothing but the preset was chosen, and what is done to anime.
    var isPlainApartFromPreset: Bool { colours.arePlain && shape == .own && !reducesNoise && lift == nil && glow == nil }

    /// The shaders that the viewer picked, if they are what counts.
    var ownShaders: [String]? { (preset ?? PictureSettings.preset()) == .own ? shaders.map(ShaderSet.today) ?? PictureSettings.shaders : nil }

    /// What this title is. Nobody says that of a link, so there the viewer's preset does. After one that leaves it open, whoever turned the network for
    /// anime on keeps it.
    /// - Parameter known: what was found out about the title.
    func kind(_ known: TrackWish?) -> PicturePlan.Kind {
        if known?.isAnime == true { return .anime }
        if known?.isDrawn == true { return .drawn }
        guard known?.isAnime == nil, known?.isDrawn == nil else { return .film }
        return (preset ?? PictureSettings.preset()).kind ?? (upscales == true ? .drawn : .film)
    }

    /// Whether the viewer can turn the network for anime on. Who turned it off for a title that nobody knows can do so again.
    func offersUpscaling(_ known: TrackWish?) -> Bool {
        var on = self
        if upscales != nil { on.upscales = true }
        return on.kind(known) != .film
    }

    /// Whether PPlay's network for anime is to enlarge this title.
    func wantsUpscaling(isAnime: Bool) -> Bool { upscales ?? (isAnime && PictureSettings.upscalesAnime) }

    /// Whether mpv has to draw the film for it. Apple's player can do everything else. PPlay's network for anime is only there, and goes before the viewer's
    /// own shaders.
    /// - Parameter film: what was read of it, or `nil` as long as nobody knows whether the network can take it.
    func needsMPV(isAnime: Bool, film: Film? = nil) -> Bool {
        guard let files = ownShaders, !(wantsUpscaling(isAnime: isAnime) && film.map(Shaders.canUpscaleAnime) != false) else { return false }
        return Shaders.needMPV(files)
    }

    /// What an ordinary film gets. Low Power Mode takes away what wasn't chosen for this very film.
    func lifted(savesPower: Bool) -> HDRLift { lift ?? (savesPower ? .off : PictureSettings.lift) }
}

/// What shaders and colours do to a film in Dolby Vision, whose picture only Apple can make.
enum DolbyMode: String, CaseIterable {
    /// Apple's picture stays, and only the edges change, by darkening beside them.
    case edges
    /// The film's own Dolby Vision data stays, and fine detail changes by a little, so that the data still fits.
    case own
    /// The new picture with data made afresh for it.
    case rebuilt
    /// The new picture in HDR.
    case hdr

    /// Until someone picks another. Where a film or a device can't do it, `edges` takes over.
    static let usual = DolbyMode.own

    var name: String {
        switch self {
        case .edges: tr("Keep it, sharpen edges")
        case .own: tr("Keep the film’s data")
        case .rebuilt: tr("Make new data")
        case .hdr: tr("Show it as HDR")
        }
    }

    var about: String {
        switch self {
        case .edges: tr("Dolby Vision stays as it is. Your shaders only bring out edges.")
        case .own: tr("The film keeps its own Dolby Vision data, and your shaders change only fine detail. Where that isn’t possible, they only sharpen edges.")
        case .rebuilt: tr("Your shaders do all they can, and PPlay makes new Dolby Vision data for each picture. The most work, and an experiment.")
        case .hdr: tr("Your shaders do all they can, and the film shows in HDR without Dolby Vision.")
        }
    }
}

/// How much contrast ordinary films get. Studios finish them in a dark room, on a screen with a gamma of 2.4 (BT.1886). Apple shows them with 1.961,
/// which it chose for bright surroundings, and there shade is brighter and flatter than the studio saw it.
enum FilmRoom: String, CaseIterable {
    case bright, dim, dark

    /// For whoever didn't choose one.
    static let usual = FilmRoom.dim

    var name: String {
        switch self {
        case .bright: tr("Bright room")
        case .dim: tr("Dim room")
        case .dark: tr("Dark room")
        }
    }

    var about: String {
        switch self {
        case .bright: tr("Apple’s own way, which is made for daylight.")
        case .dim: tr("Deeper shade and more contrast, for the evening.")
        case .dark: tr("As the studio saw it, for a dark room.")
        }
    }

    /// Of the screen that a film is meant for, or 0 for Apple's own.
    var gamma: Double {
        switch self {
        case .bright: 0
        case .dim: 2.2
        case .dark: 2.4
        }
    }
}

/// Compression takes the grain off a film, and nothing brings back the film's own. This adds some like it to ordinary films. That gets a picture no closer
/// to the original dot by dot (ColorVideoVDP takes 0.1 to 0.2 of 10 off for Fine, and 0.4 to 0.8 for Strong), but it looks less smooth than a
/// stream does, so it is for who likes that.
enum FilmGrain: String, CaseIterable {
    case off, fine, strong

    var name: String {
        switch self {
        case .off: tr("Off")
        case .fine: tr("Fine")
        case .strong: tr("Strong")
        }
    }

    /// Of all from black to white. The finest texture in calm places of five films was 0.003 before they were compressed, and 0.001 afterwards.
    var strength: Double {
        switch self {
        case .off: 0
        case .fine: 0.006
        case .strong: 0.012
        }
    }
}

/// How HDR films are shown where mpv has them. The names are the engine's.
enum HDRMode: String, CaseIterable {
    case automatic = "Automatic", asIs = "Passthrough", ordinary = "SDR tone mapping"

    var name: String {
        switch self {
        case .automatic: tr("Automatic")
        case .asIs: tr("As HDR always")
        case .ordinary: tr("As an ordinary picture")
        }
    }
}

/// What the Picture page of Settings keeps.
enum PictureSettings {
    enum Key {
        static let preset = "PicturePreset", shaders = "OwnShaders", motion = "SmootherMotion", steps = "PictureSteps"
        static let dolby = "DolbyShaders", easesOff = "ShadersEaseOff", secondLayer = "DolbySecondLayer", lift = "OrdinaryInHDR", bars = "CutBlackBars", room = "FilmRoom", sharpHDR = "SharpSizingHDR", grain = "FilmGrain", anime = "UpscaleAnime", animeLines = "AnimeLines"
        /// The engine reads this one.
        static let hdr = "HDRMode30", glow = "OrdinaryInHDRGlow"
    }

    static func preset(in store: UserDefaults = .standard) -> PicturePreset {
        store.string(forKey: Key.preset).flatMap(PicturePreset.init(rawValue:)) ?? .plain
    }

    /// File names, in the order they run.
    static var shaders: [String] {
        get { ShaderSet.today(UserDefaults.standard.stringArray(forKey: Key.shaders) ?? []) }
        set { UserDefaults.standard.set(newValue, forKey: Key.shaders) }
    }

    /// What the viewer fixed of the presets.
    static var steps: PictureSteps {
        get { Saved.read(UserDefaults.standard.data(forKey: Key.steps), like: PictureSteps()) ?? PictureSteps() }
        set { UserDefaults.standard.set(newValue.areAutomatic ? nil : try? JSONEncoder().encode(newValue), forKey: Key.steps) }
    }

    static var dolby: DolbyMode { pickedDolby() ?? .usual }

    /// `nil` until someone picks one by hand.
    static func pickedDolby(in store: UserDefaults = .standard) -> DolbyMode? { store.string(forKey: Key.dolby).flatMap(DolbyMode.init(rawValue:)) }

    /// Lighter shaders when the device can't keep up. Off, only heat takes some away.
    static var easesOff: Bool {
        get { UserDefaults.standard.object(forKey: Key.easesOff) as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: Key.easesOff) }
    }

    /// For every ordinary film that nothing else was chosen for.
    static var lift: HDRLift {
        get { UserDefaults.standard.string(forKey: Key.lift).flatMap(HDRLift.init(kept:)) ?? .off }
        set { UserDefaults.standard.set(newValue.rawValue, forKey: Key.lift) }
    }

    /// How far those go.
    static var glow: HDRGlow {
        get { Saved.read(UserDefaults.standard.data(forKey: Key.glow), like: HDRGlow()) ?? HDRGlow() }
        set { UserDefaults.standard.set(newValue.isPlain ? nil : try? JSONEncoder().encode(newValue), forKey: Key.glow) }
    }

    /// Whether Apple's player gets help with the second layer of Dolby Vision films from a 4K Blu-ray.
    static var addsSecondLayer: Bool { UserDefaults.standard.object(forKey: Key.secondLayer) as? Bool ?? true }

    /// Whether black bars that are part of a film go off the screen where that makes the film larger.
    static var cutsBars: Bool { UserDefaults.standard.object(forKey: Key.bars) as? Bool ?? true }

    /// Whether PPlay itself makes films in HDR and Dolby Vision as large as the screen. On unless the viewer turned it off.
    static var sharpensHDR: Bool { UserDefaults.standard.object(forKey: Key.sharpHDR) as? Bool ?? true }

    static var room: FilmRoom { UserDefaults.standard.string(forKey: Key.room).flatMap(FilmRoom.init(rawValue:)) ?? .usual }

    static var grain: FilmGrain { UserDefaults.standard.string(forKey: Key.grain).flatMap(FilmGrain.init(rawValue:)) ?? .off }

    static var smoothsMotion: Bool {
        get { UserDefaults.standard.bool(forKey: Key.motion) }
        set { UserDefaults.standard.set(newValue, forKey: Key.motion) }
    }

    /// Whether "Upscale anime" is on for whoever never touched it.
    static let usuallyUpscalesAnime = false

    /// Whether PPlay's network for anime enlarges all anime below 4K, whatever else is chosen.
    static var upscalesAnime: Bool { UserDefaults.standard.object(forKey: Key.anime) as? Bool ?? usuallyUpscalesAnime }

    /// How bold it makes them.
    static var animeLines: AnimeLines { AnimeLines(rawValue: UserDefaults.standard.integer(forKey: Key.animeLines)) ?? .natural }

    static var hdr: HDRMode { UserDefaults.standard.string(forKey: Key.hdr).flatMap(HDRMode.init(rawValue:)) ?? .automatic }
}
