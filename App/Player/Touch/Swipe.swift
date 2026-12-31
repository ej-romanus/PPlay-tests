import Foundation

/// What one finger does with the film once it moves. Only the sums, without a view or a clock.
enum Swipe: Equatable {
    case across, brightness, volume
    /// Down in the middle takes the film away.
    case away

    /// `nil` while that isn't clear yet. Hardly any finger goes straight up, and hardly anyone means to turn the sound up while
    /// moving across.
    /// - Parameters:
    ///   - part: where the finger began, from 0 at the left edge to 1 at the right.
    ///   - leaves: the film can be swiped away now.
    static func begins(x: Double, y: Double, at part: Double, changesLevels: Bool, leaves: Bool = false) -> Swipe? {
        guard hypot(x, y) >= 12 else { return nil }
        if abs(x) >= abs(y) { return .across }
        guard abs(y) > abs(x) * 1.2 else { return nil }
        // Up there does nothing then. Whoever made it louder in the middle and went back down would lose the film.
        if leaves, side(at: part) == nil { return y > 0 ? .away : nil }
        return changesLevels ? part < 0.5 ? .brightness : .volume : nil
    }

    /// The outer edge belongs to the system, for its own swipes.
    static func isFree(_ place: CGPoint, in area: CGRect) -> Bool { area.insetBy(dx: 20, dy: 20).contains(place) }

    /// All the way across is two minutes, however long the film is. The timeline is for more.
    static func place(from start: TimeInterval, x: Double, width: Double, duration: TimeInterval) -> TimeInterval {
        min(duration, max(0, start + x / max(300, width) * 120))
    }

    /// Coming back to where it began leaves the film where it is.
    static func stays(x: Double) -> Bool { abs(x) < 12 }

    /// From 0 to 1, which is as far as a thumb reaches.
    static func level(from start: Double, y: Double) -> Double { min(1, max(0, start - y / 220)) }

    /// How many points the finger is past the end of that. Below 0 at the lower one.
    static func past(from start: Double, y: Double) -> Double {
        let wanted = start - y / 220
        return wanted > 1 ? (wanted - 1) * 220 : min(0, wanted) * 220
    }

    /// A bar gives way the less, the further the finger goes. In points.
    static func gives(past: Double) -> Double { 8 * tanh(abs(past) / 60) }

    // MARK: Away

    /// Letting go from here on closes the film.
    static let far = 160.0

    /// - Parameters: how far down the picture is, and how fast the finger still went that way, in points a second.
    static func leaves(y: Double, speed: Double) -> Bool {
        // A short flick by accident isn't enough.
        y >= 60 && y + speed * 0.2 >= far
    }

    /// From 0 to 1, for what goes along with it.
    static func part(y: Double) -> Double { min(1, max(0, y) / 260) }
    static func scale(y: Double) -> Double { 1 - 0.14 * part(y: y) }
    /// Under the finger, but it hardly goes up.
    static func follows(y: Double) -> Double { y < 0 ? y / 3 : y }

    /// What the way back starts with, so that it carries on from the finger: its speed in ways that are left a second, below 0 for further away.
    /// - Parameters: the speed down, in points a second, and how far down the picture is.
    static func carriesOn(speed: Double, from down: Double) -> Double { abs(down) < 8 ? 0 : min(10, max(-10, speed / -down)) }

    /// Which way two taps skip there, or `nil` for the middle.
    static func side(at part: Double) -> Int? { part < 0.34 ? -1 : part > 0.66 ? 1 : nil }
}

/// The end of a bar, which one feels once on reaching it, and again only after going back a little.
struct EndStop {
    private var isReached: Bool

    init(at level: Double) { isReached = level <= 0 || level >= 1 }

    /// - Returns: true when one feels it now.
    mutating func reaches(_ level: Double) -> Bool {
        if level <= 0 || level >= 1 {
            defer { isReached = true }
            return !isReached
        }
        if level >= 0.05, level <= 0.95 { isReached = false }
        return false
    }
}

/// Two fingers, and how large the picture is between them. 1 is as large as it was when they began.
struct Pinch: Equatable {
    /// How much larger the film is when it fills the screen than when all of it is seen.
    let growth: Double
    /// It filled the screen when they began.
    let fills: Bool
    /// How large it still was, if it was on its way when they caught it.
    var start = 1.0

    /// Otherwise the film has the screen's shape, and only gives way a little.
    private var hasRoom: Bool { growth > 1.02 }
    private var low: Double { hasRoom && fills ? 1 / growth : 1 }
    private var high: Double { hasRoom && !fills ? growth : 1 }

    /// Past either end the picture goes along with a third of the way, and not far.
    func scale(_ fingers: Double) -> Double {
        let wanted = fingers * start, most = hasRoom ? 0.2 : 0.06
        if wanted > high { return high + min(most, (wanted - high) / 3) }
        if wanted < low { return low - min(most, (low - wanted) / 3) }
        return wanted
    }

    /// Whichever end is nearer. A small tremble isn't enough where the two are close to each other.
    /// - Parameter speed: how much larger it would be after a second.
    func ends(_ fingers: Double, speed: Double = 0) -> Bool {
        let aim = (fingers + speed * 0.15) * start
        guard hasRoom else { return aim > 1.12 ? true : aim < 0.88 ? false : fills }
        let middle = (low + high) / 2
        // A wide film on an upright iPhone would grow five times, and nobody's fingers go half that far.
        return aim > (fills ? max(0.75, min(0.95, middle)) : min(1.35, max(1.05, middle)))
    }

    /// Where it comes to rest.
    func end(fills: Bool) -> Double { fills ? high : low }
}
