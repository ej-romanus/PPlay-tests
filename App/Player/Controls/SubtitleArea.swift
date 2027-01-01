import Foundation

/// Where subtitles may be while the screen is upright: in the black under the picture, above the player's dock.
enum SubtitleArea {
    /// The part of the player's view that the film and its subtitles get. The subtitles stand at its lower edge. It has
    /// the same middle as the view, so the picture stays where it is.
    /// - Parameters:
    ///   - shape: how wide the picture is for its height, or `nil` while that isn't known.
    ///   - below: what the home bar takes at the lower edge.
    ///   - place: the size and height that the viewer chose.
    ///   - hasSecond: a second language needs room below the first.
    static func canvas(shape: Double?, in size: CGSize, below: Double, place: SubtitleLook.Place, hasSecond: Bool = false, fills: Bool) -> CGRect {
        let whole = CGRect(origin: .zero, size: size)
        guard let shape, isUpright(shape: shape, in: size, fills: fills) else { return whole }
        let picture = size.width / shape, black = (size.height - picture) / 2
        // Subtitles are as large as the picture makes them: a line is 0.072 of its height. The margin that both players
        // keep below them is about 0.08. A second language takes its part of this whole area, which grows with the room.
        func room(lines: Double) -> Double { picture * (hasSecond ? 0.3 + 0.11 * lines * place.scale : 0.09 + 0.09 * lines * place.scale) }
        let free = black - PlayerLayout(size: size, safe: .init(bottom: below)).dockTop - 8
        // Two languages need room for two lines of the first, or those would stand on the picture.
        let most = free >= room(lines: hasSecond ? 2 : 1) ? free : black, usual = min(room(lines: 4), most), least = min(usual, room(lines: 2))
        let up = Double(place.up) / 100
        let taken = up > 0 ? usual - (usual - least) * up : usual + (most - usual) * -up
        let top = max(0, black - taken).rounded(.down)
        return CGRect(x: 0, y: top, width: size.width, height: size.height - 2 * top)
    }

    /// Between which heights Apple's player keeps the lines, as parts of the view, or `nil` where they stand as the film has them.
    /// Lines that don't fit in there get smaller.
    static func between(shape: Double?, in size: CGSize, below: Double, place: SubtitleLook.Place, hasSecond: Bool, fills: Bool) -> ClosedRange<Double>? {
        guard size.width > 0, size.height > 0 else { return nil }
        if place.isFree { return 0...1 }
        let isUpright = isUpright(shape: shape, in: size, fills: fills)
        guard isUpright || place.scale > 1.5 else { return nil }
        let foot = foot(shape: shape ?? 16 / 9, in: size, below: below, place: place, hasSecond: hasSecond, isLowest: true, fills: fills) / size.height
        let picture = isUpright ? (size.height + size.width / (shape ?? 1)) / 2 / size.height : 0
        return min(picture, foot)...min(1, max(0.05, foot))
    }

    /// The lower edge of the lines that nobody has put anywhere, from the top.
    /// - Parameter isLowest: of whatever stands lowest, which is the second language if there is one.
    static func foot(shape: Double, in size: CGSize, below: Double, place: SubtitleLook.Place, hasSecond: Bool, isLowest: Bool = false, fills: Bool) -> Double {
        let isUpright = isUpright(shape: shape, in: size, fills: fills)
        let area = canvas(shape: shape, in: size, below: below, place: place, hasSecond: hasSecond, fills: fills)
        return area.maxY - area.height * Double(100 - place.position(isUpright: isUpright, hasSecond: hasSecond && !isLowest)) / 100 - picture(shape: shape, in: size, fills: fills) * 28 / 720
    }

    /// How high the picture is.
    static func picture(shape: Double, in size: CGSize, fills: Bool) -> Double {
        fills ? max(size.height, size.width / shape) : min(size.height, size.width / shape)
    }

    /// How high letters are at least on an upright screen, in points. About 44 of them fit beside each other on an iPhone, and the lines of
    /// most films have up to 42.
    static let leastLetters = 16.0

    /// How much larger than the picture asks for they are drawn. A wide film is so low on an upright iPhone that they would be smaller than
    /// the words under the buttons.
    static func enlarges(shape: Double?, in size: CGSize, fills: Bool) -> Double {
        guard let shape, isUpright(shape: shape, in: size, fills: fills) else { return 1 }
        return max(1, leastLetters / max(1, SubtitleSample.letters(picture: picture(shape: shape, in: size, fills: fills), scale: 1)))
    }

    /// The viewer's look as Apple's player gets it there. What they set stays as it is, and so do pictures and subtitles with a look of their own.
    static func drawn(_ look: SubtitleLook, shape: Double?, in size: CGSize, fills: Bool, kind: SubtitleKind, isApple: Bool = true) -> SubtitleLook {
        guard isApple, look.shapes(kind) else { return look }
        var look = look
        look.upright.scale *= enlarges(shape: shape, in: size, fills: fills)
        return look
    }

    /// How far lines stay above the black below the picture, in hundredths of the height, or 0 to leave them where they are. Between
    /// 8 and 18 hundredths two lines would lie half on the picture and half on the black, as with most series on an iPad. Where the
    /// black is higher, it has room for both.
    static func edge(shape: Double?, in size: CGSize, place: SubtitleLook.Place, fills: Bool) -> Int {
        // Whoever moved them wants them there.
        guard let shape, shape > 0, !fills, place.up == 0, size.height > 0, !isUpright(shape: shape, in: size, fills: fills) else { return 0 }
        let black = (1 - size.width / shape / size.height) / 2 * 100
        // Both players leave a margin of 4 below them.
        return black > 7 && black < 8 + 10 * place.scale ? Int(black.rounded(.up)) - 2 : 0
    }

    /// How high the shade behind the controls is. In the black below an upright picture it would only dim the subtitles.
    static func shade(shape: Double, in size: CGSize, fills: Bool) -> Double {
        isUpright(shape: shape, in: size, fills: fills) ? (size.width / shape).rounded(.up) : size.height
    }

    /// Whether the subtitles get the black below the picture to themselves.
    static func isUpright(shape: Double?, in size: CGSize, fills: Bool) -> Bool {
        guard let shape, shape > 0, !fills else { return false }
        return size.height > size.width && size.height > size.width / shape
    }
}
