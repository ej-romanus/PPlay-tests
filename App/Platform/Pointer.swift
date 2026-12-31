import SwiftUI

// What a pointer gets and a finger has no use for. On an iPhone these do nothing.

extension View {
    /// Goes a little darker under a Mac's pointer. An iPad's goes over into the button, as it does everywhere there.
    /// - Parameter shape: of what one sees of the button.
    @ViewBuilder func answersPointer(in shape: some Shape) -> some View {
        #if os(macOS)
        modifier(Dimmed())
        #else
        if Device.canHavePointer { modifier(Joined(shape: shape)) } else { self }
        #endif
    }

    /// For a row that moves sideways: arrows at its ends while the pointer is on it. Many mice have a wheel for up and down only.
    /// - Parameter size: of the disc behind an arrow.
    @ViewBuilder func showsArrows(_ size: Double = 40) -> some View {
        #if os(macOS)
        // Before that, SwiftUI can't move a row by a distance.
        if #available(macOS 15, *) { modifier(RowArrows(size: size)) } else { self }
        #else
        self
        #endif
    }
}

extension View {
    /// The words that a pointer gets when it rests on a button.
    @ViewBuilder func helped(_ text: String) -> some View {
        #if os(macOS)
        help(text)
        #else
        self
        #endif
    }
}

#if os(iOS)
private struct Joined<Form: Shape>: ViewModifier {
    let shape: Form
    @Environment(\.isEnabled) private var isEnabled

    /// The system picks what suits the size: a small button takes the pointer in, and a long line only lights up.
    func body(content: Content) -> some View { content.contentShape(.hoverEffect, shape).hoverEffect(.automatic, isEnabled: isEnabled) }
}
#endif

#if os(macOS)
private struct Dimmed: ViewModifier {
    @State private var isUnderPointer = false
    @Environment(\.isEnabled) private var isEnabled

    func body(content: Content) -> some View {
        content
            .opacity(isUnderPointer && isEnabled ? 0.82 : 1)
            .animation(Motion.fade, value: isUnderPointer)
            .onHover { isUnderPointer = $0 }
    }
}

/// How far a row moves for one click. Apart from the view, so that it can be tested.
struct RowPlace: Equatable {
    /// How far the row has moved, from 0.
    var offset = 0.0
    /// What can be seen of it, and all of it, with the margins at its ends.
    var width = 0.0, whole = 0.0

    var last: Double { max(0, whole - width) }
    var hasBefore: Bool { offset > 1 }
    var hasAfter: Bool { offset < last - 1 }

    /// Most of what is seen gives way, and the rest shows where one was.
    /// - Parameter start: where the row is still going. `nil` for where it is.
    func next(_ way: Double, from start: Double? = nil) -> Double { min(last, max(0, (start ?? offset) + way * width * 0.8)) }
}

@available(macOS 15, *)
private struct RowArrows: ViewModifier {
    private struct Ends: Equatable { var before = false, after = false }
    /// Changes with every step of the scrolling, so nothing is drawn again for it.
    private final class Kept {
        var place = RowPlace()
        /// Where the last click sends the row, and until when it is on its way.
        private var going: (to: Double, way: Double, until: ContinuousClock.Instant)?

        /// Another click meanwhile goes on from there, so quick ones go all the way.
        func next(_ way: Double) -> Double {
            let now = ContinuousClock.now, start = going.flatMap { $0.way == way && now < $0.until ? $0.to : nil }, target = place.next(way, from: start)
            going = (target, way, now + .milliseconds(400))
            return target
        }
    }

    let size: Double
    @State private var position = ScrollPosition()
    @State private var kept = Kept()
    @State private var ends = Ends()
    /// The tests have no pointer, and look at the arrows.
    @State private var isUnderPointer = Device.isTesting
    @Environment(\.isScrollEnabled) private var canMove
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        content
            .scrollPosition($position)
            .onScrollGeometryChange(for: RowPlace.self) {
                // The container's size is without the margins.
                RowPlace(offset: $0.contentOffset.x + $0.contentInsets.leading, width: $0.visibleRect.width,
                         whole: $0.contentSize.width + $0.contentInsets.leading + $0.contentInsets.trailing)
            } action: { _, place in
                kept.place = place
                let now = Ends(before: place.hasBefore, after: place.hasAfter)
                if now != ends { ends = now }
            }
            .overlay(alignment: .leading) { arrow(.back, -1, isUnderPointer && canMove && ends.before) }
            .overlay(alignment: .trailing) { arrow(.right, 1, isUnderPointer && canMove && ends.after) }
            .onHover { isUnderPointer = $0 }
    }

    private func arrow(_ icon: Icon, _ way: Double, _ shows: Bool) -> some View {
        RowArrow(icon: icon, size: size) {
            withAnimation(reducesMotion ? nil : .spring(duration: 0.4, bounce: 0)) { position.scrollTo(x: kept.next(way)) }
        }
        .opacity(shows ? 1 : 0)
        .allowsHitTesting(shows)
        .animation(Motion.fade, value: shows)
        // VoiceOver goes along the row by itself.
        .accessibilityHidden(true)
    }
}

private struct RowArrow: View {
    let icon: Icon
    let size: Double
    let move: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: move) {
            IconView(icon, size: (size * 0.5).rounded())
                .foregroundStyle(theme.text)
                .frame(width: size, height: size)
                .background(theme.sheet, in: .circle)
                .overlay { Circle().strokeBorder(theme.line, lineWidth: 1) }
                .contentShape(.circle)
        }
        .buttonStyle(.press)
        .focusable(false)
        .padding(.horizontal, 10)
    }
}
#endif
