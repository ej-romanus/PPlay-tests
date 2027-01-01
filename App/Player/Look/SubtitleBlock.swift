import SwiftUI

/// How lines fit into a screen from where their middle is. Near a side they break into more and shorter lines, as a ball gets higher
/// that is pressed against a wall. MediaBridge.c does the same for the film's own lines.
struct SubtitleSpread: Equatable {
    /// Which words are on each line.
    var lines: [[Int]]
    /// Below 1 where even the whole screen is too small for them.
    var small = 1.0
    var size: CGSize
    /// How wide they may be there.
    var room: Double
    /// Whether the side of the screen has pressed them together.
    var isPressed: Bool
    /// Whether the viewer says how wide they may be.
    var isWide = false

    /// The narrowest they get, in heights of a line.
    private static let leastWide = 4.5

    static func gap(in screen: CGSize) -> Double { 0.018 * min(screen.width, screen.height) }

    /// - Parameters:
    ///   - words: how large each word is.
    ///   - breaks: the words that begin a line in any case, as long as there is room.
    ///   - middle: from the left. Lines may be as wide as that leaves on both sides.
    ///   - wide: how wide the viewer wants them at most. The breaks don't count then.
    static func of(_ words: [CGSize], breaks: Set<Int> = [], space: Double, middle: Double, wide: Double? = nil, screen: CGSize) -> SubtitleSpread {
        let breaks = wide == nil ? breaks : []
        let gap = gap(in: screen), full = max(1, screen.width - 2 * gap), highest = max(1, screen.height - 2 * gap)
        let line = max(1, words.map(\.height).max() ?? 1)
        // A hair more than wanted, so that rounding doesn't break a line that just fits.
        var room = min(full, max(min(leastWide * line, full), min(2 * (min(middle, screen.width - middle) - gap), (wide ?? .infinity) + 0.5)))
        var small = 1.0
        while true {
            let widths = words.map { $0.width * small }
            let natural = broken(widths, breaks: breaks, space: space * small)
            let fits = natural.allSatisfy { width(of: $0, widths, space * small) <= room }
            let lines = fits ? natural : balanced(widths, space: space * small, room: room)
            let size = CGSize(width: lines.map { width(of: $0, widths, space * small) }.max() ?? 0, height: Double(lines.count) * line * small)
            if small > 0.03 {
                if size.height > highest {
                    if room < full { room = min(full, room * 1.1) } else { small *= 0.95 }
                    continue
                }
                if size.width > full {
                    small *= 0.95
                    continue
                }
            }
            return SubtitleSpread(lines: lines, small: small, size: size, room: room, isPressed: !fits && room < full, isWide: wide != nil)
        }
    }

    /// Where the middle of the lines goes that somebody wants there, so that all of them stay on the screen.
    func middle(near wanted: CGPoint, in screen: CGSize) -> CGPoint {
        let gap = Self.gap(in: screen)
        func inside(_ value: Double, _ size: Double, _ all: Double) -> Double { size + 2 * gap >= all ? all / 2 : min(all - gap - size / 2, max(gap + size / 2, value)) }
        return CGPoint(x: inside(wanted.x, size.width, screen.width), y: inside(wanted.y, size.height, screen.height))
    }

    /// The middle, from how `SubtitleLook.Place` keeps it.
    func middle(x: Double, y: Double, in screen: CGSize) -> CGPoint {
        let gap = Self.gap(in: screen)
        return middle(near: CGPoint(x: x * screen.width, y: gap + size.height / 2 + y * max(0, screen.height - 2 * gap - size.height)), in: screen)
    }

    /// The reverse.
    func share(of middle: CGPoint, in screen: CGSize) -> (x: Double, y: Double) {
        let gap = Self.gap(in: screen), left = screen.height - 2 * gap - size.height
        return (min(1, max(0, middle.x / max(1, screen.width))), left > 1 ? min(1, max(0, (middle.y - gap - size.height / 2) / left)) : 0.5)
    }

    /// Where they are while a finger pulls at one side of their box. The other side stays where it is.
    /// - Parameters:
    ///   - from: the left and right side of the box when that began.
    ///   - by: how far to the right the finger has gone.
    func stretched(from: ClosedRange<Double>, by: Double, isRight: Bool, in screen: CGSize) -> (middle: Double, wide: Double) {
        let gap = Self.gap(in: screen), line = size.height / Double(max(1, lines.count)) / max(0.01, small)
        let least = min(Self.leastWide * line, max(1, screen.width - 2 * gap))
        let left = isRight ? from.lowerBound : max(min(gap, from.lowerBound), min(from.upperBound - least, from.lowerBound + by))
        let right = isRight ? min(max(screen.width - gap, from.upperBound), max(from.lowerBound + least, from.upperBound + by)) : from.upperBound
        return ((left + right) / 2, right - left)
    }

    /// The box around them. Pressed against a side it touches that side, and gets narrower with every bit that it is moved on.
    func box(at middle: CGPoint, in screen: CGSize) -> CGSize {
        guard isPressed || isWide else { return size }
        let free = 2 * (min(middle.x, screen.width - middle.x) - Self.gap(in: screen))
        return CGSize(width: max(size.width, min(room, free)), height: size.height)
    }

    /// The same with a little room on all sides, but never off the screen.
    func frame(at middle: CGPoint, in screen: CGSize) -> CGRect {
        let size = box(at: middle, in: screen)
        return CGRect(x: middle.x - size.width / 2, y: middle.y - size.height / 2, width: size.width, height: size.height)
            .insetBy(dx: -14, dy: -6).intersection(CGRect(origin: .zero, size: screen).insetBy(dx: 8, dy: 8))
    }

    /// Where the middle of each word is, from the middle of all.
    func offsets(_ words: [CGSize], space: Double) -> [CGSize] {
        var all = Array(repeating: CGSize.zero, count: words.count)
        let widths = words.map { $0.width * small }, high = size.height / Double(max(1, lines.count))
        for (row, line) in lines.enumerated() {
            var x = -Self.width(of: line, widths, space * small) / 2
            for word in line {
                all[word] = CGSize(width: x + widths[word] / 2, height: (Double(row) + 0.5) * high - size.height / 2)
                x += widths[word] + space * small
            }
        }
        return all
    }

    private static func width(of line: [Int], _ widths: [Double], _ space: Double) -> Double {
        line.reduce(0) { $0 + widths[$1] } + space * Double(max(0, line.count - 1))
    }

    private static func broken(_ widths: [Double], breaks: Set<Int>, space: Double, room: Double = .infinity) -> [[Int]] {
        var lines: [[Int]] = [], wide = 0.0
        for word in widths.indices {
            if lines.isEmpty || breaks.contains(word) || wide + space + widths[word] > room {
                lines.append([word])
                wide = widths[word]
            } else {
                lines[lines.count - 1].append(word)
                wide += space + widths[word]
            }
        }
        return lines
    }

    /// As few lines as there can be, and those as even as they get.
    private static func balanced(_ widths: [Double], space: Double, room: Double) -> [[Int]] {
        var best = broken(widths, breaks: [], space: space, room: room)
        var least = 0.0, most = room
        for _ in 0..<12 {
            let half = (least + most) / 2, lines = broken(widths, breaks: [], space: space, room: half)
            if lines.count == best.count, lines.allSatisfy({ width(of: $0, widths, space) <= half }) { (best, most) = (lines, half) } else { least = half }
        }
        return best
    }
}

/// Where a line stands on the screen.
enum SubtitleSpot: Equatable {
    /// As `SubtitleLook.Place` keeps it.
    case share(x: Double, y: Double)
    /// Under a finger.
    case middle(CGPoint)
    /// While nobody has put them anywhere.
    case foot(x: Double, y: Double)
}

/// A line in the viewer's style that stands on a screen where the film's own will. Its words glide to their new places when it breaks.
struct SubtitleBlock<Around: View>: View {
    let look: SubtitleLook
    /// All of the screen that they can be on.
    let screen: CGSize
    let picture: Double
    let scale: Double
    /// How wide they may be, as a part of the screen's width.
    let wide: Double?
    let spot: SubtitleSpot
    /// What is drawn around them. It has a little room on all sides, but never leaves the screen.
    let around: Around
    let tell: (SubtitleSpread, CGPoint) -> Void
    @State private var sizes: [Int: CGSize] = [:]
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    init(look: SubtitleLook, screen: CGSize, picture: Double, scale: Double, wide: Double? = nil, spot: SubtitleSpot,
         tell: @escaping (SubtitleSpread, CGPoint) -> Void = { _, _ in }, @ViewBuilder around: () -> Around) {
        (self.look, self.screen, self.picture, self.scale, self.wide, self.spot) = (look, screen, picture, scale, wide, spot)
        (self.tell, self.around) = (tell, around())
    }

    var body: some View {
        let sample = SubtitleWords(SubtitleSample.usual), words = sample.all, letters = SubtitleSample.letters(picture: picture, scale: scale), space = letters * sample.space
        let known = words.indices.compactMap { sizes[$0] }, isKnown = known.count == words.count
        let wanted: Double = switch spot {
        case .share(let x, _): x * screen.width
        case .middle(let point): point.x
        case .foot(let x, _): x
        }
        let fit = SubtitleSpread.of(isKnown ? known : [CGSize(width: 1, height: 1)], breaks: sample.breaks, space: space, middle: wanted, wide: wide.map { $0 * screen.width }, screen: screen)
        let middle: CGPoint = switch spot {
        case .share(let x, let y): fit.middle(x: x, y: y, in: screen)
        case .middle(let point): fit.middle(near: point, in: screen)
        case .foot(let x, let y): fit.middle(near: CGPoint(x: x, y: y - fit.size.height / 2), in: screen)
        }
        let box = fit.frame(at: middle, in: screen)
        let offsets = isKnown ? fit.offsets(known, space: space) : []
        ZStack {
            if let box = look.letters.box, isKnown {
                Color(hex: look.letters.edgeColour).opacity(box)
                    .frame(width: fit.size.width + letters * 0.6 * fit.small, height: fit.size.height + letters * 0.2 * fit.small)
            }
            ForEach(words.indices, id: \.self) { place in
                SubtitleSample(text: words[place], look: look, picture: picture, scale: scale, hasBox: false)
                    .fixedSize()
                    .onGeometryChange(for: CGSize.self) { $0.size } action: { sizes[place] = $0 }
                    .scaleEffect(fit.small)
                    .offset(isKnown ? offsets[place] : .zero)
                    .accessibilityHidden(true)
            }
            around
                .frame(width: box.width, height: box.height)
                .offset(x: box.midX - middle.x, y: box.midY - middle.y)
                // It keeps to the finger, and all of its parts stay together.
                .transaction { $0.animation = nil }
        }
        .opacity(isKnown ? 1 : 0)
        // Only what is inside glides. All of it stays under the finger.
        .animation(reducesMotion ? nil : .spring(duration: 0.34, bounce: 0.32), value: fit.lines)
        // A group has places of its own inside, which stay the same while a finger moves all of it. Without one, the next bit that the
        // finger moves would put words at once where they glide to.
        .frame(width: screen.width, height: screen.height)
        .geometryGroup()
        .offset(x: middle.x - screen.width / 2, y: middle.y - screen.height / 2)
        .onChange(of: Told(fit: fit, middle: middle, isKnown: isKnown), initial: true) { if $1.isKnown { tell($1.fit, $1.middle) } }
    }

    private struct Told: Equatable {
        let fit: SubtitleSpread
        let middle: CGPoint
        let isKnown: Bool
    }
}

extension SubtitleBlock where Around == EmptyView {
    init(look: SubtitleLook, screen: CGSize, picture: Double, scale: Double, wide: Double? = nil, spot: SubtitleSpot) {
        self.init(look: look, screen: screen, picture: picture, scale: scale, wide: wide, spot: spot) { EmptyView() }
    }
}

/// The parts of a text that can go to another line. Chinese and Japanese can break after any letter.
struct SubtitleWords {
    var all: [String] = []
    var breaks: Set<Int> = []
    /// How wide the space between them is, as a part of the letters' size.
    let space: Double

    init(_ text: String) {
        let hasSpaces = text.contains(" ")
        space = hasSpaces ? 0.27 : 0
        for line in text.split(separator: "\n") {
            if !all.isEmpty { breaks.insert(all.count) }
            if hasSpaces { all += line.split(separator: " ").map(String.init); continue }
            for (place, letter) in line.enumerated() {
                // No line begins with a full stop.
                if place > 0, letter.isPunctuation || letter.isSymbol { all[all.count - 1].append(letter) } else { all.append(String(letter)) }
            }
        }
    }
}
