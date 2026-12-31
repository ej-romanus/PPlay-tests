import SwiftUI

/// How far a page is pulled down, and what becomes of it then. Apart from the views, so that it can be tested.
struct Pull: Equatable {
    /// Letting go from here on closes the page.
    static let far = 110.0
    /// In points a second. A flick closes it sooner.
    private static let quick = 1100.0
    /// Someone who scrolls up in haste flicks once more when the page is at its top already. That isn't a pull.
    private static let rest = Duration.milliseconds(500)

    /// The way of the finger.
    var distance = 0.0

    var isFar: Bool { distance >= Self.far }
    /// From 0 to 1, for what goes along with it.
    var part: Double { min(1, max(0, distance) / 380) }
    var scale: Double { 1 - 0.18 * part }
    /// Quite round after a short way, as the screen's own corners are.
    var corner: Double { 36 * min(1, max(0, distance) / 60) }
    /// How dark what lies below it is.
    var dim: Double { 0.5 - 0.35 * part }

    /// Where the page is then. What is under the finger stays under it.
    func area(of page: CGRect, finger: CGPoint) -> CGRect {
        let x: Double = finger.x - (finger.x - page.minX) * scale
        let y: Double = finger.y + distance - (finger.y - page.minY) * scale
        return CGRect(x: x, y: y, width: page.width * scale, height: page.height * scale)
    }

    /// - Parameters:
    ///   - above: how much of the page is above its top.
    ///   - speed: of the finger, to the right and down.
    ///   - still: how long ago the page was last scrolled. `nil` if it never was.
    static func begins(above: Double, speed: CGPoint, still: Duration?) -> Bool {
        guard above <= 1, speed.y > 0, speed.y > abs(speed.x) * 1.5 else { return false }
        return still.map { $0 > rest } ?? true
    }

    /// - Parameter speed: down, as the finger let go.
    static func closes(distance: Double, speed: Double) -> Bool {
        // Whoever goes back up at the end has thought better of it.
        guard speed > -200 else { return false }
        return distance >= far || distance > 30 && speed > quick
    }
}

/// A page as it was on the screen, maybe pulled down and let go, for `Openings` to take it from there.
struct PulledPage {
    /// Where it was before, in the window.
    var page: CGRect
    /// Where it was let go.
    var area: CGRect
    var corner: Double
    /// How dark what is below it was by then.
    var dim = 0.0
    /// Of the whole page, of the size it had.
    var picture: AnyView
    /// The page is gone, so nothing has to cover it any longer.
    var isGone: () -> Void = {}

    /// Where something is now that was on the page.
    func place(of part: CGRect) -> CGRect {
        let scale: Double = area.width / max(1, page.width)
        return CGRect(x: area.minX + (part.minX - page.minX) * scale, y: area.minY + (part.minY - page.minY) * scale,
                      width: part.width * scale, height: part.height * scale)
    }
}
