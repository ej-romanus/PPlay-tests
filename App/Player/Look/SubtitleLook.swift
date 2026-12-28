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
    }

    /// Where they stand, and how large they are.
    struct Place: Codable, Equatable {
        var scale = 1.0
        /// From -100 at the lowest to 100 at the highest, with 0 for the usual place.
        var up = 0
        /// From -100 at the left to 100 at the right, with 0 for the middle.
        var side = 0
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

    static let sizes = 0.5...3.0
    static let heights = -100...100
    static let sides = -100...100
    static let brightnesses = 0.2...1.0
    /// Families that every device has.
    static let fonts = ["Avenir Next", "Helvetica Neue", "Verdana", "Georgia", "Rockwell"]

    static let edges = 0.0...8.0
    static let shadows = 0.0...6.0
    static let spacings = -2.0...6.0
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
            place.scale = min(Self.sizes.upperBound, max(Self.sizes.lowerBound, (place.scale * 100).rounded() / 100))
            place.up = min(Self.heights.upperBound, max(Self.heights.lowerBound, place.up))
            place.side = min(Self.sides.upperBound, max(Self.sides.lowerBound, place.side))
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

    var sizeWords: String { scale.formatted(.percent.precision(.fractionLength(0))) }
    var heightWords: String { up == 0 ? tr("Usual") : up > 0 ? "+\(up)" : "−\(-up)" }
    var sideWords: String { side == 0 ? tr("Middle") : side > 0 ? tr("\(side) right") : tr("\(-side) left", "side") }
}

extension SubtitleLook {
    /// For the engine and for the drawing over Apple's player.
    func engine(isUpright: Bool, hasSecond: Bool, covered: Int = 0) -> MPVSubtitleStyle {
        let look = MPVSubtitleStyle(), place = self[isUpright]
        look.fontFamily = font ?? ""
        look.scale = place.scale
        look.pos = place.position(isUpright: isUpright, hasSecond: hasSecond, covered: covered)
        look.covered = isUpright ? 0 : covered
        look.side = place.aside(isUpright: isUpright)
        let letters = self.letters
        look.textColorHex = "#" + letters.colour
        look.borderColorHex = "#" + letters.edgeColour
        (look.bold, look.italic, look.spacing, look.blur) = (letters.isBold, letters.isSlanted, letters.spacing, letters.blur)
        (look.borderOpacity, look.borderSize) = (letters.edgeOpacity, letters.edge)
        if let box = letters.box {
            // The box takes the place of the edge, and what is a shadow otherwise is the room around the letters.
            look.borderStyle = "background-box"
            (look.backColorHex, look.backOpacity, look.shadowOffset, look.borderSize) = ("#" + letters.edgeColour, box, 6, 0)
        } else {
            (look.backColorHex, look.backOpacity, look.shadowOffset) = ("#000000", letters.shadowOpacity, letters.shadow)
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
            kCMTextMarkupAttribute_ForegroundColorARGB as String: Self.parts(of: letters.colour, opacity: 1),
            kCMTextMarkupAttribute_BoldStyle as String: letters.isBold,
            kCMTextMarkupAttribute_ItalicStyle as String: letters.isSlanted,
            kCMTextMarkupAttribute_CharacterBackgroundColorARGB as String: Self.parts(of: letters.edgeColour, opacity: letters.box ?? 0),
            kCMTextMarkupAttribute_CharacterEdgeStyle as String: edge,
        ]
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
