import Foundation

/// A mouse's wheel over the film on the Mac. Up and down is the volume, across skips. Only the sums, without a view. Two fingers on a
/// trackpad are a swipe instead, as on an iPad.
struct ScrollKeys {
    private var x = 0.0, y = 0.0
    /// How far a wheel without notches turns for one step.
    private static let up = 18.0, across = 90.0

    /// - Parameters:
    ///   - x: to the right is more, and `y` up, whichever way the Mac scrolls.
    ///   - isFine: from a wheel without notches.
    mutating func keys(x: Double, y: Double, isFine: Bool) -> [FilmKey] {
        // One that spins fast doesn't jump all the way.
        guard isFine else { return x == 0 && y == 0 ? [] : Self.keys(x: x, y: y, Int(min(3, max(1, max(abs(x), abs(y)).rounded())))) }
        self.x += x
        self.y += y
        guard abs(self.x) >= Self.across || abs(self.y) >= Self.up else { return [] }
        defer { (self.x, self.y) = (0, 0) }
        return Self.keys(x: self.x / Self.across, y: self.y / Self.up, 1)
    }

    private static func keys(x: Double, y: Double, _ count: Int) -> [FilmKey] {
        Array(repeating: abs(x) > abs(y) ? x > 0 ? .forward : .back : y > 0 ? .louder : .quieter, count: count)
    }
}
