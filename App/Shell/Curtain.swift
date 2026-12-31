import SwiftUI

/// Films come up and go away softly. The system would push them up from below, like a sheet.
@MainActor enum Curtain {
    #if os(iOS)
    /// What was there before, until what comes next is laid out below it.
    private static var held: UIView?

    static func fade(_ change: () -> Void) {
        var plain = Transaction()
        plain.disablesAnimations = true
        guard !Device.isTesting, held == nil, Device.appIsActive,
              let window = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).flatMap(\.windows).first(where: \.isKeyWindow),
              let before = window.snapshotView(afterScreenUpdates: false) else { return withTransaction(plain, change) }
        before.isUserInteractionEnabled = false
        // The film's page goes into the window after this one, but not over it.
        before.layer.zPosition = 1000
        window.addSubview(before)
        held = before
        withTransaction(plain, change)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.07) {
            held = nil
            UIView.animate(withDuration: 0.3, delay: 0, options: .curveEaseOut) { before.alpha = 0 } completion: { _ in before.removeFromSuperview() }
        }
    }
    #else
    /// There the film only lies over the page and fades in by itself.
    static func fade(_ change: () -> Void) { change() }
    #endif
}
