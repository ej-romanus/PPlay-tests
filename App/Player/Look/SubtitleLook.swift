import AVFoundation

/// How subtitles look. Only those without a look of their own follow it: ASS keeps its own, and pictures can only change their
/// size and height.
enum SubtitleStyle: String, Codable, CaseIterable {
    case clean, boxed, yellow, bold, soft

    var name: String {
        switch self {
        case .clean: "Clean"
        case .boxed: "Boxed"
        case .yellow: "Yellow"
        case .bold: "Bold"
        case .soft: "Soft"
        }
    }

    /// Six digits.
    var colour: String {
        switch self {
        case .yellow: "FFE45C"
        case .soft: "E6DDC9"
        case .clean, .boxed, .bold: "FFFFFF"
        }
    }
}

struct SubtitleLook: Codable, Equatable {
    /// Where they stand, and how large they are.
    struct Place: Codable, Equatable {
        var scale = 1.0
        /// From -100 at the lowest to 100 at the highest, with 0 for the usual place.
        var up = 0
    }

    var style = SubtitleStyle.clean
    /// `nil` for the system's own.
    var font: String?
    /// Of the film's ordinary white, for HDR films.
    var brightness = 1.0
    var sideways = Place()
    var upright = Place()

    static let sizes = 0.5...3.0
    static let heights = -100...100
    static let brightnesses = 0.2...1.0
    /// Families that every device has.
    static let fonts = ["Avenir Next", "Helvetica Neue", "Verdana", "Georgia", "Rockwell"]

    subscript(isUpright: Bool) -> Place {
        get { isUpright ? upright : sideways }
        set {
            var place = newValue
            place.scale = min(Self.sizes.upperBound, max(Self.sizes.lowerBound, (place.scale * 100).rounded() / 100))
            place.up = min(Self.heights.upperBound, max(Self.heights.lowerBound, place.up))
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

    var sizeWords: String { scale.formatted(.percent.precision(.fractionLength(0))) }
    var heightWords: String { up == 0 ? "Usual" : up > 0 ? "+\(up)" : "−\(-up)" }
}

extension SubtitleLook {
    /// For the engine and for the drawing over Apple's player.
    func engine(isUpright: Bool, hasSecond: Bool, covered: Int = 0) -> MPVSubtitleStyle {
        let look = MPVSubtitleStyle(), place = self[isUpright]
        look.fontFamily = font ?? ""
        look.scale = place.scale
        look.pos = place.position(isUpright: isUpright, hasSecond: hasSecond, covered: covered)
        look.covered = isUpright ? 0 : covered
        look.textColorHex = "#" + style.colour
        look.borderColorHex = "#000000"
        look.backColorHex = "#000000"
        switch style {
        case .clean, .yellow:
            (look.bold, look.borderSize, look.borderOpacity, look.shadowOffset, look.backOpacity, look.blur) = (true, 1.8, 0.8, 1.6, 0.6, 0.8)
        case .soft:
            (look.bold, look.borderSize, look.borderOpacity, look.shadowOffset, look.backOpacity, look.blur) = (false, 1.6, 0.55, 1.2, 0.4, 1.6)
        case .bold:
            (look.bold, look.borderSize, look.borderOpacity, look.shadowOffset, look.backOpacity, look.blur) = (true, 4, 1, 0, 0, 0)
        case .boxed:
            look.borderStyle = "background-box"
            (look.bold, look.borderSize, look.borderOpacity, look.shadowOffset, look.backOpacity, look.blur) = (false, 0, 1, 6, 0.76, 0)
        }
        return look
    }
}

extension SubtitleLook {
    /// For iOS's small window and a television, where Apple's player draws the subtitles itself. It knows fewer looks.
    var appleRules: [AVTextStyleRule] {
        let edge = switch style {
        case .boxed: kCMTextMarkupCharacterEdgeStyle_None
        case .soft: kCMTextMarkupCharacterEdgeStyle_DropShadow
        case .clean, .yellow, .bold: kCMTextMarkupCharacterEdgeStyle_Uniform
        }
        var look: [String: Any] = [
            // What the same size comes to in our own drawing.
            kCMTextMarkupAttribute_BaseFontSizePercentageRelativeToVideoHeight as String: 5 * sideways.scale,
            kCMTextMarkupAttribute_ForegroundColorARGB as String: Self.parts(of: style.colour, opacity: 1),
            kCMTextMarkupAttribute_BoldStyle as String: style != .soft && style != .boxed,
            kCMTextMarkupAttribute_CharacterBackgroundColorARGB as String: Self.parts(of: "000000", opacity: style == .boxed ? 0.76 : 0),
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
    /// Files from add-ons move to where the film's own subtitles are.
    static var fitThemselves: Bool { UserDefaults.standard.object(forKey: fitsKey) as? Bool ?? true }

    static func look(in store: UserDefaults = .standard) -> SubtitleLook {
        Saved.read(store.data(forKey: key), like: SubtitleLook()) ?? SubtitleLook()
    }

    static func keep(_ look: SubtitleLook, in store: UserDefaults = .standard) { store.set(try? JSONEncoder().encode(look), forKey: key) }
}
