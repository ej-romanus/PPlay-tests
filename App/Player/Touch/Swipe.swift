import Foundation

/// What one finger does with the film once it moves. Only the sums, without a view or a clock.
enum Swipe: Equatable {
    case across, brightness, volume

    /// `nil` while that isn't clear yet. Hardly any finger goes straight up, and hardly anyone means to turn the sound up while
    /// moving across.
    static func begins(x: Double, y: Double, onLeft: Bool, changesLevels: Bool) -> Swipe? {
        guard hypot(x, y) >= 12 else { return nil }
        if abs(x) >= abs(y) { return .across }
        return changesLevels && abs(y) > abs(x) * 1.2 ? onLeft ? .brightness : .volume : nil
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

    /// Which way two taps skip there, or `nil` for the middle.
    static func side(at part: Double) -> Int? { part < 0.34 ? -1 : part > 0.66 ? 1 : nil }
}
