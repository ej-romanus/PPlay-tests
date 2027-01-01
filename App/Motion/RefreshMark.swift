import SwiftUI

/// How the mark's halves come together while a page is pulled down to load again.
enum RefreshPull {
    /// Where they meet. The system begins to load a little further down.
    static let whole = 80.0

    static func distance(at pull: Double) -> Double { 26 * (1 - min(1, max(0, pull / whole))) }
    static func opacity(at pull: Double) -> Double { min(1, max(0, pull / 40)) }
}

enum RefreshStep { case still, loading, leaving }

extension EnvironmentValues {
    /// `nil` on a page that can't be pulled to load again, or that shows the system's wheel for it.
    @Entry var refreshStep: RefreshStep?
}

extension View {
    /// Pulling the page down loads it again, with PPlay's mark in the place of the system's wheel. All else is the system's own: when it
    /// begins, what one feels then, and what VoiceOver says. The page has to have `showsRefreshMark` on what it scrolls.
    func refreshesWithMark(_ load: @escaping () async -> Void) -> some View { modifier(RefreshesWithMark(load: load)) }

    /// - Parameter top: how much of the page's top lies under the clock.
    @ViewBuilder func showsRefreshMark(below top: Double) -> some View {
        #if os(iOS)
        overlay(alignment: .top) { RefreshMark(top: top) }
        #else
        self
        #endif
    }
}

private struct RefreshesWithMark: ViewModifier {
    let load: () async -> Void
    @State private var step = RefreshStep.still

    func body(content: Content) -> some View {
        content
            .refreshable { await run() }
            .environment(\.refreshStep, step)
    }

    @MainActor private func run() async {
        step = .loading
        await load()
        withAnimation(.easeOut(duration: 0.2)) { step = .leaving }
        // The page is back at its top by then. This isn't part of the loading, which would hold the page down.
        Task {
            try? await Task.sleep(for: .milliseconds(700))
            if step == .leaving { step = .still }
        }
    }
}

#if os(iOS)
/// Lies in the room that opens above the page's first line. It follows the page's place by itself, so nothing is laid out while one pulls.
private struct RefreshMark: View {
    let top: Double
    @Environment(\.refreshStep) private var step
    /// The system's wheel can't be seen. As long as it can, there is only that.
    @State private var isAlone = false

    var body: some View {
        if let step {
            ZStack {
                WheelHider { isAlone = $0 }
                if isAlone { MarkHalves(place: top - 45, step: step) }
            }
            .frame(width: 35, height: 30)
            // In the middle of the room of 60 points that the system keeps free while it loads.
            .offset(y: top - 45)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }
}

private struct MarkHalves: View {
    /// Its upper edge on the page.
    let place: Double
    let step: RefreshStep
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        ZStack {
            half("icon-markback", theme.muted, side: 1)
            if step == .loading { half("icon-markfront", theme.ink, side: -1).breathes() } else { half("icon-markfront", theme.ink, side: -1) }
        }
        .opacity(step == .leaving ? 0 : 1)
        .scaleEffect(step == .leaving && !reducesMotion ? 0.9 : 1)
    }

    private func half(_ name: String, _ tone: Tone, side: Double) -> some View {
        Image(name).resizable().foregroundStyle(tone)
            .visualEffect { [place, step, reducesMotion] picture, area in
                let pull = area.frame(in: .scrollView).minY - place
                return picture
                    .offset(x: reducesMotion || step != .still ? 0 : side * RefreshPull.distance(at: pull))
                    .opacity(RefreshPull.opacity(at: pull))
            }
    }
}

/// Finds the wheel of the scroll view that it is in, and gives it no colour. SwiftUI has no way to do that, and `UIRefreshControl.appearance()`
/// would do it to all pages.
private struct WheelHider: UIViewRepresentable {
    /// Whether it was found.
    let onFound: (Bool) -> Void

    func makeUIView(context: Context) -> Finder { Finder() }

    func updateUIView(_ finder: Finder, context: Context) {
        finder.onFound = onFound
        // SwiftUI may have made another one.
        finder.look()
    }

    final class Finder: UIView {
        var onFound: (Bool) -> Void = { _ in }
        private var looking: Task<Void, Never>?

        override init(frame: CGRect) {
            super.init(frame: frame)
            isUserInteractionEnabled = false
        }

        required init?(coder: NSCoder) { fatalError("Not from a file") }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            look()
        }

        func look() {
            looking?.cancel()
            guard window != nil else { return }
            looking = Task { [weak self] in
                // It comes a moment after the page. A view can't change another one while both are put together, so this waits in any case.
                for wait in [0, 300, 1500] {
                    do { try await Task.sleep(for: .milliseconds(wait)) } catch { return }
                    guard let self, !Task.isCancelled else { return }
                    if hide() { return onFound(true) }
                }
                self?.onFound(false)
            }
        }

        private func hide() -> Bool {
            var above = superview
            while let view = above, !(view is UIScrollView) { above = view.superview }
            guard let wheel = (above as? UIScrollView)?.refreshControl else { return false }
            if wheel.tintColor != .clear { wheel.tintColor = .clear }
            return true
        }
    }
}
#endif
