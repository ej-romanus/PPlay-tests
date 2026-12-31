import AVFoundation

/// How subtitles look. Pictures can only change their size and height, and so can ASS unless the viewer wants another look for it.
enum SubtitleStyle: String, Codable, CaseIterable {
    case clean, boxed, yellow, bold, soft

    var name: String {
        switch self {
        case .clean: tr("Clean")
        case .boxed: tr("Boxed")
        case .yellow: tr("Yellow")
        case .bold: tr("Bold")
        case .soft: tr("Soft")
        }
    }

    var letters: SubtitleLook.Letters {
        switch self {
        case .clean: .init(colour: "FFFFFF", edge: 1.8, edgeOpacity: 0.8, shadow: 1.6, shadowOpacity: 0.6, blur: 0.8, isBold: true)
        case .yellow: .init(colour: "FFE45C", edge: 1.8, edgeOpacity: 0.8, shadow: 1.6, shadowOpacity: 0.6, blur: 0.8, isBold: true)
        case .soft: .init(colour: "E6DDC9", edge: 1.6, edgeOpacity: 0.55, shadow: 1.2, shadowOpacity: 0.4, blur: 1.6, isBold: false)
        case .bold: .init(colour: "FFFFFF", edge: 4, edgeOpacity: 1, shadow: 0, shadowOpacity: 0, blur: 0, isBold: true)
        case .boxed: .init(colour: "FFFFFF", edge: 0, edgeOpacity: 1, box: 0.76, shadow: 0, shadowOpacity: 0, blur: 0, isBold: false)
        }
    }
}

/// What is done with subtitles that bring a look of their own, as those of anime often do.
enum StyledSubtitles: String, Codable, CaseIterable {
    case own, mine, plain

    var name: String {
        switch self {
        case .own: tr("As they were made")
        case .mine: tr("In my style")
        case .plain: tr("As plain text")
        }
    }

    var about: String {
        switch self {
        case .own: tr("Fonts and colours stay as the film’s makers chose them. The size and height follow yours, and signs keep their places.")
        case .mine: tr("What people say looks like your other subtitles. Openings, songs and signs stay as they were made.")
        case .plain: tr("Only the words are left, all in your style and in one place. Signs and songs are among them.")
        }
    }
}

struct SubtitleLook: Codable, Equatable {
    /// What the viewer changed about the style's letters. `nil` for what is as the style has it.
    struct Own: Codable, Equatable {
        /// Six digits, as all colours here.
        var colour: String?
        /// Of the edge, or of the box.
        var edgeColour: String?
        var edge: Double?
        var box: Double?
        var shadow: Double?
        var spacing: Double?
        var isBold: Bool?
        var isSlanted: Bool?
        /// How much of the letters, of their edge and of their shadow can be seen, each up to 1.
        var opacity: Double?
        var edgeOpacity: Double?
        var shadowOpacity: Double?
        var shadowColour: String?
        /// How soft the edge is.
        var blur: Double?
    }

    /// The letters with everything about them. Sizes are for a picture of 720 lines.
    struct Letters: Equatable {
        var colour: String
        var edgeColour = "000000"
        var edge: Double
        var edgeOpacity: Double
        /// How strong the box is, or `nil` without one.
        var box: Double?
        var shadow: Double
        var shadowOpacity: Double
        var blur: Double
        var spacing = 0.0
        var isBold: Bool
        var isSlanted = false
        var opacity = 1.0
        var shadowColour = "000000"
    }

    /// Where they stand, and how large they are.
    struct Place: Codable, Equatable {
        var scale = 1.0
        /// From -100 at the lowest to 100 at the highest, with 0 for the usual place.
        var up = 0
        /// From -100 at the left to 100 at the right, with 0 for the middle.
        var side = 0
        /// Anywhere on the screen, once the viewer has put them somewhere. Both are parts of the screen: `x` is where their middle
        /// is, and `y` shares out the room that they leave, with 0 at the top and 1 at the bottom, so they are never cut off.
        /// Apple's player goes by these. mpv goes by `up` and `side`, which `put` keeps as near to them as those go.
        var x: Double?
        var y: Double?
        /// How wide the lines may be there, as a part of the screen's width, once the viewer has pulled at a side. The breaks that
        /// a film brings don't count then. Only for Apple's player, too.
        var wide: Double?
    }

    var style = SubtitleStyle.clean
    /// `nil` for the system's own.
    var font: String?
    /// Of the film's ordinary white, for HDR films.
    var brightness = 1.0
    var sideways = Place()
    var upright = Place()

    /// From after the styles. What was kept before them has none of these.
    var own: Own?
    var styled: StyledSubtitles?

    /// Where the screen is too small for them, they are drawn as large as it takes them.
    static let sizes = 0.1...12.0
    /// mpv would draw larger ones off the screen.
    static let largestInMPV = 3.0
    static let heights = -100...100
    static let sides = -100...100
    static let brightnesses = 0.2...1.0
    /// Families that every device has.
    static let fonts = ["Avenir Next", "Helvetica Neue", "Verdana", "Georgia", "Rockwell"]

    static let edges = 0.0...16.0
    static let shadows = 0.0...16.0
    static let spacings = -4.0...30.0
    static let blurs = 0.0...10.0
    static let colours: [(name: String, hex: String)] = [(tr("White"), "FFFFFF"), (tr("Light grey"), "D8D8D8"), (tr("Grey"), "B3B3B3"), (tr("Yellow"), "FFE45C"), (tr("Blue"), "7CE8FF"), (tr("Green"), "7EF2C8")]
    static let edgeColours: [(name: String, hex: String)] = [(tr("Black"), "000000"), (tr("Dark blue"), "14142E"), (tr("Dark grey"), "2C2C2E"), (tr("Slate"), "4A4A5A"), (tr("White"), "FFFFFF")]

    var letters: Letters {
        var letters = style.letters
        guard let own else { return letters }
        letters.colour = own.colour ?? letters.colour
        letters.edgeColour = own.edgeColour ?? letters.edgeColour
        letters.edge = own.edge ?? letters.edge
        if letters.box != nil { letters.box = own.box ?? letters.box }
        if let shadow = own.shadow {
            letters.shadow = shadow
            // A style without a shadow has no strength for one either.
            if shadow > 0, letters.shadowOpacity == 0 { letters.shadowOpacity = 0.6 }
        }
        letters.spacing = own.spacing ?? letters.spacing
        letters.opacity = own.opacity ?? letters.opacity
        letters.edgeOpacity = own.edgeOpacity ?? letters.edgeOpacity
        letters.shadowOpacity = own.shadowOpacity ?? letters.shadowOpacity
        letters.shadowColour = own.shadowColour ?? letters.shadowColour
        letters.blur = own.blur ?? letters.blur
        letters.isBold = own.isBold ?? letters.isBold
        letters.isSlanted = own.isSlanted ?? letters.isSlanted
        return letters
    }

    /// Changes one thing about the letters.
    mutating func set<Value>(_ part: WritableKeyPath<Own, Value?>, to value: Value) {
        var changed = own ?? Own()
        changed[keyPath: part] = value
        own = changed
    }

    /// The style as it is, without what was changed about the one before.
    mutating func choose(_ style: SubtitleStyle) { (self.style, own) = (style, nil) }

    /// The style counts for these. The size and the height count for all.
    func shapes(_ kind: SubtitleKind) -> Bool { kind == .plain || kind == .styled && (styled ?? .own) != .own }

    subscript(isUpright: Bool) -> Place {
        get { isUpright ? upright : sideways }
        set {
            var place = newValue
            place.scale = min(Self.sizes.upperBound, max(Self.sizes.lowerBound, (place.scale * 1000).rounded() / 1000))
            place.up = min(Self.heights.upperBound, max(Self.heights.lowerBound, place.up))
            place.side = min(Self.sides.upperBound, max(Self.sides.lowerBound, place.side))
            place.wide = place.wide.map { min(1, max(0.05, $0)) }
            if isUpright { upright = place } else { sideways = place }
        }
    }
}

extension SubtitleLook.Place {
    /// What two lines of the second language take, in hundredths of the area's height.
    static let second = 12

    /// The first subtitles' place as mpv counts, from 0 at the top. With the screen upright the area itself is higher instead,
    /// because they may not go onto the picture.
    /// - Parameter covered: how much of the area something lies over, from below and in hundredths.
    func position(isUpright: Bool, hasSecond: Bool, covered: Int = 0) -> Int {
        rest(isUpright: isUpright, covered: covered) - (hasSecond ? Self.second : 0)
    }

    /// The second language stands below the first.
    func rest(isUpright: Bool, covered: Int = 0) -> Int {
        let usual = MPVSubtitleRest
        if isUpright { return usual }
        return min(100 - covered, up > 0 ? usual - Int((Double(up) * 0.8).rounded()) : usual + Int((Double(-up) * 0.04).rounded()))
    }

    /// The reverse, for a finger that moves the line there.
    static func up(for rest: Double) -> Int {
        let usual = Double(MPVSubtitleRest)
        return Int((rest <= usual ? (usual - rest) / 0.8 : (usual - rest) / 0.04).rounded())
    }

    /// How far a line goes at most, as a part of the picture's width. Half of that width is left for it there.
    static let farthest = 0.25

    /// How far right of the middle, as a part of the picture's width. Upright they stay in the middle: narrower lines would be
    /// more lines, and those would reach the picture.
    func aside(isUpright: Bool) -> Double { isUpright ? 0 : Double(side) / 100 * Self.farthest }

    var isFree: Bool { x != nil && y != nil }

    mutating func put(x: Double, y: Double, isUpright: Bool) {
        let x = min(1, max(0, x)), y = min(1, max(0, y))
        (self.x, self.y) = (x, y)
        guard !isUpright else { return (up, side) = (0, 0) }
        // The lowest line ends about a tenth lower than it begins, and mpv leaves a margin below it.
        up = min(100, max(-100, Self.up(for: 10 + 90 * y)))
        side = min(100, max(-100, Int(((x - 0.5) / Self.farthest * 100).rounded())))
    }

    /// Back to where mpv and the older settings count from.
    mutating func leave() { (x, y, wide) = (nil, nil, nil) }

    /// A step to the right or down, in hundredths of the screen.
    mutating func step(right: Double = 0, down: Double = 0, isUpright: Bool) {
        guard let x, let y else { return }
        put(x: x + right / 100, y: y + down / 100, isUpright: isUpright)
    }

    /// Wider or narrower around their middle, in twentieths of the screen. Near a side they move away from it for that.
    mutating func widen(_ steps: Double, isUpright: Bool) {
        guard let x, let y else { return }
        let next = min(1, max(0.1, (wide ?? 2 * min(x, 1 - x)) + steps * 0.05)), least = min(0.5, next / 2 + 0.01)
        put(x: min(1 - least, max(least, x)), y: y, isUpright: isUpright)
        wide = next
    }

    /// Larger or smaller than they were. A width of the viewer's own goes along, so that the lines break where they did.
    mutating func size(_ scale: Double, from start: SubtitleLook.Place) {
        self.scale = min(SubtitleLook.sizes.upperBound, max(SubtitleLook.sizes.lowerBound, scale))
        wide = start.wide.map { min(1, $0 * self.scale / max(0.01, start.scale)) }
    }

    /// Steps grow with the size, so that both ends are near.
    mutating func grow(_ steps: Double) {
        size(scale < 1.5 || steps < 0 && scale <= 1.5 ? scale + steps * 0.05 : max(1.5, scale + steps * 0.25), from: self)
    }

    var sizeWords: String { scale.formatted(.percent.precision(.fractionLength(0))) }
    var heightWords: String { if let y { (1 - y).formatted(.percent.precision(.fractionLength(0))) } else { usualHeightWords } }
    private var usualHeightWords: String { up == 0 ? tr("Usual") : up > 0 ? "+\(up)" : "−\(-up)" }
    var wideWords: String { wide?.formatted(.percent.precision(.fractionLength(0))) ?? tr("Usual") }
    var sideWords: String { Self.words(side: x.map { Int((($0 - 0.5) * 200).rounded()) } ?? side) }
    private static func words(side: Int) -> String { side == 0 ? tr("Middle") : side > 0 ? tr("\(side) right") : tr("\(-side) left", "side") }
}

extension SubtitleLook {
    /// For the engine and for the drawing over Apple's player.
    /// - Parameter area: for Apple's player, which can keep them between two heights of the screen, as parts of it.
    func engine(isUpright: Bool, hasSecond: Bool, covered: Int = 0, area: ClosedRange<Double>? = nil) -> MPVSubtitleStyle {
        let look = MPVSubtitleStyle(), place = self[isUpright]
        look.fontFamily = font ?? ""
        look.scale = area == nil ? min(Self.largestInMPV, place.scale) : place.scale
        look.pos = place.position(isUpright: isUpright, hasSecond: hasSecond, covered: covered)
        look.covered = isUpright ? 0 : covered
        look.side = place.aside(isUpright: isUpright)
        if let area {
            look.anywhere = true
            look.hasSecond = hasSecond
            (look.x, look.y) = (place.x ?? 0.5 + look.side, place.y ?? 1)
            look.wide = place.wide ?? 0
            if !place.isFree { (look.roof, look.floor) = (area.lowerBound, area.upperBound) }
            look.covered = covered
        }
        let letters = self.letters
        look.textColorHex = "#" + letters.colour
        look.textOpacity = letters.opacity
        look.borderColorHex = "#" + letters.edgeColour
        (look.bold, look.italic, look.spacing, look.blur) = (letters.isBold, letters.isSlanted, letters.spacing, letters.blur)
        (look.borderOpacity, look.borderSize) = (letters.edgeOpacity, letters.edge)
        if let box = letters.box {
            // The box takes the place of the edge, and what is a shadow otherwise is the room around the letters.
            look.borderStyle = "background-box"
            (look.backColorHex, look.backOpacity, look.shadowOffset, look.borderSize) = ("#" + letters.edgeColour, box, 6, 0)
        } else {
            (look.backColorHex, look.backOpacity, look.shadowOffset) = ("#" + letters.shadowColour, letters.shadowOpacity, letters.shadow)
        }
        look.assOverride = switch styled ?? .own {
        case .own: "no"
        case .mine: "spoken"
        case .plain: "strip"
        }
        return look
    }
}

extension SubtitleLook {
    /// For iOS's small window and a television, where Apple's player draws the subtitles itself. It knows fewer looks.
    var appleRules: [AVTextStyleRule] {
        let letters = self.letters
        // It has one width for all edges, so a faint one is only a shadow there.
        let edge = if letters.box == nil, letters.edge * letters.edgeOpacity > 1 { kCMTextMarkupCharacterEdgeStyle_Uniform }
            else if letters.box == nil, letters.shadow > 0 { kCMTextMarkupCharacterEdgeStyle_DropShadow }
            else { kCMTextMarkupCharacterEdgeStyle_None }
        var look: [String: Any] = [
            // What the same size comes to in our own drawing.
            kCMTextMarkupAttribute_BaseFontSizePercentageRelativeToVideoHeight as String: 5 * sideways.scale,
            kCMTextMarkupAttribute_ForegroundColorARGB as String: Self.parts(of: letters.colour, opacity: letters.opacity),
            kCMTextMarkupAttribute_BoldStyle as String: letters.isBold,
            kCMTextMarkupAttribute_CharacterBackgroundColorARGB as String: Self.parts(of: letters.edgeColour, opacity: letters.box ?? 0),
            kCMTextMarkupAttribute_CharacterEdgeStyle as String: edge,
        ]
        // Only for all of them. If it said no, a film's own thoughts and songs would lose their slant.
        if letters.isSlanted { look[kCMTextMarkupAttribute_ItalicStyle as String] = true }
        if let font { look[kCMTextMarkupAttribute_FontFamilyName as String] = font }
        return [AVTextStyleRule(textMarkupAttributes: look)].compactMap { $0 }
    }

    /// Opacity, red, green and blue, each up to 1.
    static func parts(of colour: String, opacity: Double) -> [Double] {
        let all = Int(colour, radix: 16) ?? 0xFFFFFF
        return [opacity] + [16, 8, 0].map { Double(all >> $0 & 255) / 255 }
    }
}

/// What the Subtitles page of Settings keeps.
enum SubtitleSettings {
    static let key = "SubtitleLook"
    static let fitsKey = "SubtitlesFitThemselves"
    /// Off until someone turns it on. Whoever never touched the switch has nothing stored, so this counts for them too.
    static let fitsUsually = false
    /// Files from add-ons move to where people talk in the film.
    static func fitThemselves(in store: UserDefaults = .standard) -> Bool { store.object(forKey: fitsKey) as? Bool ?? fitsUsually }

    static let hidesSoundsKey = "SubtitlesHideSounds"
    /// Many series only have subtitles that also say "[door creaks]" and who speaks. Only Apple's player can leave that out.
    static func hidesSounds(in store: UserDefaults = .standard) -> Bool { store.bool(forKey: hidesSoundsKey) && !PlaybackSettings.wantsSounds(in: store) }

    static let animeKey = "AnimeSubtitleLook"
    static let animeDiffersKey = "AnimeSubtitlesDiffer"

    /// - Parameter isAnime: for anime, which can have a look of its own.
    static func look(isAnime: Bool = false, in store: UserDefaults = .standard, given: SubtitleLook? = personal) -> SubtitleLook {
        // The viewer's own fonts have to be known before text is shown in them.
        MPVConfigManager.shared().registerCustomFontsOnce()
        let usual = Saved.read(store.data(forKey: key), like: SubtitleLook()) ?? SubtitleLook()
        guard isAnime, animeDiffers(in: store, given: given) else { return usual }
        if let kept = Saved.read(store.data(forKey: animeKey), like: SubtitleLook()) ?? given { return kept }
        // Most anime brings a look, and then this one would never be seen.
        var look = usual
        look.styled = .mine
        return look
    }

    /// For anime only once it has a look of its own.
    static func keep(_ look: SubtitleLook, isAnime: Bool = false, in store: UserDefaults = .standard, given: SubtitleLook? = personal) {
        store.set(try? JSONEncoder().encode(look), forKey: isAnime && animeDiffers(in: store, given: given) ? animeKey : key)
    }

    static func animeDiffers(in store: UserDefaults = .standard, given: SubtitleLook? = personal) -> Bool {
        store.object(forKey: animeDiffersKey) as? Bool ?? (given != nil)
    }

    static func setAnimeDiffers(_ differs: Bool, in store: UserDefaults = .standard) { store.set(differs, forKey: animeDiffersKey) }

    /// The look for anime that whoever built this app for their own devices put into it. See scripts/install.py.
    static let personal: SubtitleLook? = {
        let file = URL(filePath: MPVConfigManager.shared().personalDirectory).appending(path: "anime-subtitles.json")
        return Saved.read(try? Data(contentsOf: file), like: SubtitleLook())
    }()
}
