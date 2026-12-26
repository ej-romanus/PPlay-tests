import SwiftUI

/// The full name of the badge that a pointer or a Pencil stands on.
private struct BadgeNameKey: PreferenceKey {
    struct Shown {
        var words: String
        var bounds: Anchor<CGRect>
    }

    static var defaultValue: Shown? { nil }

    static func reduce(value: inout Shown?, nextValue: () -> Shown?) { value = value ?? nextValue() }
}

/// Tells whoever has `showsBadgeNames()` around it, which has the room to show it.
private struct Named: ViewModifier {
    let words: String
    @State private var isUnderPointer = false
    @State private var isShown = false
    private var isForced: Bool { words.contains("TrueHD with Atmos") }

    func body(content: Content) -> some View {
        content
            .contentShape(Rectangle())
            .onHover { isUnderPointer = $0 }
            // Not for a pointer that only passes by.
            .task(id: isUnderPointer) {
                guard isUnderPointer else { return isShown = false }
                try? await Task.sleep(for: .seconds(0.35))
                if !Task.isCancelled { isShown = true }
            }
            .anchorPreference(key: BadgeNameKey.self, value: .bounds) { isShown || isForced ? BadgeNameKey.Shown(words: words, bounds: $0) : nil }
    }
}

extension View {
    /// Has a name that shows under a pointer.
    func named(_ words: String) -> some View { modifier(Named(words: words)) }

    /// Shows the names of the badges in it. A button's label can't do that itself, because the next row would lie over it.
    /// - Parameter standsOutside: there is room around it, so the name may be above it.
    func showsBadgeNames(standsOutside: Bool = false) -> some View {
        overlayPreferenceValue(BadgeNameKey.self) { shown in
            GeometryReader { space in
                if let shown {
                    let badge = space[shown.bounds]
                    BesideBadge(badge: badge, standsOutside: standsOutside) {
                        Text(shown.words).lettering(13, .medium).foregroundStyle(.white)
                            .padding(.horizontal, 9).padding(.vertical, 5)
                            .background(.black.opacity(0.88), in: .rect(cornerRadius: 7))
                            .overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(.white.opacity(0.2)) }
                    }
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }
}

private struct BesideBadge: Layout {
    let badge: CGRect
    let standsOutside: Bool

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { proposal.replacingUnspecifiedDimensions() }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for view in subviews {
            let size = view.sizeThatFits(ProposedViewSize(width: max(200, bounds.width - 16), height: nil))
            let corner = BadgeNamePlace.corner(of: size, badge: badge, width: bounds.width, standsOutside: standsOutside)
            view.place(at: CGPoint(x: bounds.minX + corner.x, y: bounds.minY + corner.y), proposal: ProposedViewSize(size))
        }
    }
}

enum BadgeNamePlace {
    /// Above the middle of the badge, or below it where there is no room above, and never past the sides.
    static func corner(of size: CGSize, badge: CGRect, width: Double, standsOutside: Bool) -> CGPoint {
        let x = min(max(badge.midX - size.width / 2, 8), max(8, width - size.width - 8))
        let above = badge.minY - size.height - 6
        return CGPoint(x: x, y: standsOutside || above >= 0 ? above : badge.maxY + 6)
    }
}
