import SwiftUI

extension View {
    /// Goes softly paler and back while something loads. Beside each other, one follows the other like a wave.
    func breathes(_ place: Int = 0) -> some View { modifier(Breathes(place: place)) }

    /// A card at the top of a page steps back as the page moves on over it.
    func stepsBack() -> some View { modifier(StepsBack()) }

    /// One feels that something is done, but not that it is undone.
    func feelsDone(_ isDone: Bool) -> some View { feels(.done, when: isDone) { !$0 && $1 } }

    /// Jumps a little, once for each time that this value changes, or only when it changes in a certain way.
    func hops<Value: Equatable>(when value: Value, if counts: @escaping (_ old: Value, _ new: Value) -> Bool = { _, _ in true }) -> some View {
        modifier(Hops(value: value, counts: counts))
    }

    /// Artwork behind a page's first words moves more slowly than they do, and grows when the page is pulled down.
    func staysBehind() -> some View { modifier(StaysBehind()) }
}

extension Motion {
    /// What a finger moves. The spring that comes after letting go then carries on with the finger's speed.
    static func followed(_ change: () -> Void) {
        var finger = Transaction()
        finger.tracksVelocity = true
        withTransaction(finger, change)
    }
}

private struct Breathes: ViewModifier {
    let place: Int
    @State private var isPale = false
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        content
            .opacity(isPale ? 0.45 : 1)
            .onAppear {
                guard !reducesMotion else { return }
                withAnimation(.easeInOut(duration: 0.85).repeatForever(autoreverses: true).delay(Double(place) * 0.13)) { isPale = true }
            }
    }
}

private struct Hops<Value: Equatable>: ViewModifier {
    let value: Value
    let counts: (Value, Value) -> Bool
    @State private var hops = 0
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        let most = reducesMotion ? 1 : 1.18
        content
            // From the first size to the second, and by itself back to the first.
            .phaseAnimator([1, most], trigger: hops) { icon, size in
                icon.scaleEffect(size)
            } animation: { size in
                size > 1 ? .easeOut(duration: 0.12) : .spring(duration: 0.34, bounce: 0.3)
            }
            .onChange(of: value) { old, new in if counts(old, new) { hops += 1 } }
    }
}

// Both only change how a finished picture is put on screen, so no page is laid out again while it moves.

private struct StepsBack: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        content.visualEffect { [reducesMotion] card, area in
            let gone = reducesMotion ? 0 : min(1, max(0, -area.frame(in: .scrollView).minY / max(1, area.size.height)))
            return card.scaleEffect(1 - 0.07 * gone, anchor: .bottom).opacity(1 - 0.55 * gone)
        }
    }
}

private struct StaysBehind: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        content.visualEffect { [reducesMotion] art, area in
            let top = reducesMotion ? 0 : area.frame(in: .scrollView).minY
            return art
                .scaleEffect(1 + max(0, top) / max(1, area.size.height), anchor: .bottom)
                .offset(y: max(0, -top) * 0.35)
        }
    }
}

/// Everything above its lower edge.
struct UpFromBelow: Shape {
    func path(in area: CGRect) -> Path { Path(CGRect(x: area.minX, y: area.minY - 2000, width: area.width, height: area.height + 2000)) }
}

/// An icon that makes way for another with a small jump.
struct ChangingIcon: View {
    let icon: Icon
    let size: Double
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    init(_ icon: Icon, size: Double = 24) { (self.icon, self.size) = (icon, size) }

    var body: some View {
        // Both are there for a moment, one on the other.
        ZStack { IconView(icon, size: size).id(icon).transition(reducesMotion ? .opacity : .scale(scale: 0.3).combined(with: .opacity)) }
            .animation(.spring(duration: 0.34, bounce: 0.5), value: icon)
    }
}
