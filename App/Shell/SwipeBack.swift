import SwiftUI

/// Something on the page on screen that is swiped sideways, and isn't a scroll view. A page takes it away when it is no longer on top.
@MainActor
final class SwipesAcross {
    static let shared = SwipesAcross()
    weak var place: CardPlace?
}

extension View {
    /// Put this on the first page of a stack. Without the system's bar, iOS would no longer go back with a swipe.
    @ViewBuilder func swipesBack() -> some View {
        #if os(iOS)
        background { SwipeBack().accessibilityHidden(true) }
        #else
        self
        #endif
    }
}

#if os(iOS)
/// Finds the stack it is in, and lets its swipes begin when there is something to go back to.
private struct SwipeBack: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> Finder { Finder() }
    func updateUIViewController(_ finder: Finder, context: Context) {}

    final class Finder: UIViewController, UIGestureRecognizerDelegate {
        override func loadView() {
            view = UIView()
            view.isUserInteractionEnabled = false
        }

        override func didMove(toParent parent: UIViewController?) {
            super.didMove(toParent: parent)
            watch()
        }

        override func viewWillAppear(_ animated: Bool) {
            super.viewWillAppear(animated)
            watch()
        }

        private func watch() {
            guard let stack = navigationController else { return }
            stack.interactivePopGestureRecognizer?.delegate = self
            stack.interactivePopGestureRecognizer?.isEnabled = true
            if #available(iOS 26, *) {
                stack.interactiveContentPopGestureRecognizer?.delegate = self
                stack.interactiveContentPopGestureRecognizer?.isEnabled = true
            }
        }

        func gestureRecognizerShouldBegin(_ swipe: UIGestureRecognizer) -> Bool {
            guard let stack = navigationController, stack.viewControllers.count > 1, stack.transitionCoordinator == nil else { return false }
            return swipe === stack.interactivePopGestureRecognizer || isFree(swipe, in: stack.view)
        }

        /// The swipe that begins anywhere on the page. A row of posters under the finger moves instead.
        private func isFree(_ swipe: UIGestureRecognizer, in page: UIView) -> Bool {
            if let pan = swipe as? UIPanGestureRecognizer {
                let speed = pan.velocity(in: page), back = page.effectiveUserInterfaceLayoutDirection == .rightToLeft ? -speed.x : speed.x
                guard back > abs(speed.y) else { return false }
            }
            if let area = SwipesAcross.shared.place?.area, area.contains(swipe.location(in: nil)) { return false }
            var touched = page.hitTest(swipe.location(in: page), with: nil)
            while let view = touched {
                if let row = view as? UIScrollView, row.contentSize.width > row.bounds.width + 1 { return false }
                touched = view.superview
            }
            return true
        }

        /// The edge comes first, also over a row of posters.
        func gestureRecognizer(_ swipe: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
            swipe === navigationController?.interactivePopGestureRecognizer && other.view is UIScrollView
        }
    }
}
#endif
