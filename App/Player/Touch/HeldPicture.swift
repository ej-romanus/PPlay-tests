import Foundation
#if os(iOS)
import UIKit
#endif

/// The film's picture while fingers move it. Only its view is moved as a whole, so nothing in it is laid out or drawn again, and it
/// is as it always was once they have let go. The Mac has none of this.
@MainActor final class HeldPicture {
    #if os(iOS)
    /// Has nothing but the picture in it.
    weak var view: UIView?
    /// How often the picture was turned a quarter to the left. The view lies in what is turned.
    var turns = 0

    /// Goes up with everything that begins, so that what was on its way before doesn't finish it.
    private var turn = 0
    /// Where the picture still was when a finger caught it.
    private var caught = CGPoint.zero

    /// What a pinch still has to do once the picture has come to rest.
    private var settling: (() -> Void)?

    /// Whose layout waits. It can move to a television while a finger has it, and mustn't wait for ever then.
    private weak var surface: AppleSurface?

    private func hold() {
        surface?.isHeld = false
        surface = view?.subviews.first as? AppleSurface
        surface?.isHeld = true
    }

    func begins() {
        settling?()
        caught = .zero
        turn += 1
        guard let view else { return }
        // It may be on its way back.
        if let now = view.layer.presentation()?.affineTransform(), !now.isIdentity { caught = upright(CGPoint(x: now.tx, y: now.ty)) }
        view.layer.removeAllAnimations()
        hold()
    }

    /// - Parameters: how far the finger has come, to the right and down.
    /// - Returns: how far down the picture is.
    @discardableResult func follows(x: Double, y: Double) -> Double {
        let x = x + caught.x, y = y + caught.y
        guard let view else { return y }
        if UIAccessibility.isReduceMotionEnabled {
            view.alpha = 1 - 0.4 * Swipe.part(y: y)
        } else {
            // Rounding its corners costs another pass over the picture, so that ends with the movement.
            view.layer.masksToBounds = true
            view.layer.cornerRadius = 22 * Swipe.part(y: y)
            view.transform = place(x: x, y: Swipe.follows(y: y), scale: Swipe.scale(y: y))
        }
        return y
    }

    /// - Parameter speed: of the finger that let go, down, in points a second.
    func comesBack(speed: Double) {
        guard let view else { return }
        let now = turn, down = upright(CGPoint(x: view.transform.tx, y: view.transform.ty)).y
        UIView.animate(springDuration: 0.32, bounce: 0.12, initialSpringVelocity: Swipe.carriesOn(speed: speed, from: down), options: .allowUserInteraction) {
            view.transform = .identity
            view.layer.cornerRadius = 0
            view.alpha = 1
        } completion: { [weak self] _ in
            if self?.turn == now { self?.rest() }
        }
    }

    /// Away, and then the film closes.
    /// - Parameter ifStill: something kept it open, and the picture is back.
    func goes(then close: @escaping () -> Void, ifStill: @escaping () -> Void) {
        guard let view else { return close() }
        turn += 1
        let now = turn, place = upright(CGPoint(x: view.transform.tx, y: view.transform.ty))
        UIView.animate(withDuration: 0.22, delay: 0, options: .curveEaseOut) {
            if !UIAccessibility.isReduceMotionEnabled { view.transform = self.place(x: place.x, y: place.y + 120, scale: 0.8) }
            view.alpha = 0
        } completion: { [weak self] _ in
            close()
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                guard let self, self.turn == now, self.view?.window != nil else { return }
                self.rest()
                ifStill()
            }
        }
    }

    // MARK: Two fingers

    /// - Returns: `nil` where the picture can't follow them: with Reduce Motion, or when it isn't Apple's.
    func pinchBegins(fills: Bool) -> Pinch? {
        guard !UIAccessibility.isReduceMotionEnabled, let view, let growth = (view.subviews.first as? AppleSurface)?.growth else { return nil }
        turn += 1
        var pinch = Pinch(growth: growth, fills: fills)
        if settling != nil, let now = view.layer.presentation()?.affineTransform() { pinch.start = now.a }
        settling = nil
        view.layer.removeAllAnimations()
        // A swipe that was on its way back leaves these.
        (view.layer.masksToBounds, view.layer.cornerRadius, view.alpha) = (false, 0, 1)
        hold()
        surface?.uncrop()
        surface?.hideSubtitles(true)
        return pinch
    }

    func pinches(to scale: Double) { view?.transform = CGAffineTransform(scaleX: scale, y: scale) }

    /// - Parameter change: lays the film out as large as it is by then. In the same turn the view goes back to its own size, so that
    ///   one sees nothing of it.
    func settles(at scale: Double, change: @escaping () -> Void) {
        guard let view else { return change() }
        turn += 1
        let now = turn
        settling = { [weak self] in
            guard let self else { return }
            settling = nil
            self.view?.layer.removeAllAnimations()
            UIView.performWithoutAnimation(change)
            rest()
            surface?.hideSubtitles(false)
        }
        UIView.animate(springDuration: 0.3, bounce: 0.1, options: .allowUserInteraction) {
            view.transform = CGAffineTransform(scaleX: scale, y: scale)
        } completion: { [weak self] _ in
            if self?.turn == now { self?.settling?() }
        }
    }

    private func rest() {
        guard let view else {
            surface?.isHeld = false
            return
        }
        UIView.performWithoutAnimation {
            view.transform = .identity
            view.alpha = 1
            view.layer.cornerRadius = 0
            view.layer.masksToBounds = false
            surface?.isHeld = false
        }
    }

    private func place(x: Double, y: Double, scale: Double) -> CGAffineTransform {
        let way = CGPoint(x: x, y: y).applying(CGAffineTransform(rotationAngle: Double(turns) * .pi / 2))
        return CGAffineTransform(a: scale, b: 0, c: 0, d: scale, tx: way.x, ty: way.y)
    }

    /// The other way round: from the turned view to the screen.
    private func upright(_ way: CGPoint) -> CGPoint { way.applying(CGAffineTransform(rotationAngle: Double(turns) * -.pi / 2)) }
    #else
    func begins() {}
    @discardableResult func follows(x: Double, y: Double) -> Double { y }
    func comesBack(speed: Double) {}
    func goes(then close: @escaping () -> Void, ifStill: @escaping () -> Void) { close() }
    func pinchBegins(fills: Bool) -> Pinch? { nil }
    func pinches(to scale: Double) {}
    func settles(at scale: Double, change: @escaping () -> Void) { change() }
    #endif
}
