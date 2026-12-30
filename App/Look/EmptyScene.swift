import SwiftUI

/// Three outlined posters in a fan, for a page that has nothing to show yet. It opens once, a tap shuffles it, and otherwise it stands still.
struct EmptyScene: View {
    let icon: Icon
    /// Seen faintly in the outlines.
    var posters: [URL] = []

    /// Which poster lies in the middle, and which on its left and on its right.
    @State private var order = [0, 1, 2]
    @State private var isOpen = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let part = measures.window.height < 600 ? 0.7 : 1, size = CGSize(width: (84 * part).rounded(), height: (126 * part).rounded())
        ZStack {
            ForEach(0..<3, id: \.self) { poster in
                let place = order.firstIndex(of: poster) ?? 0, side = isOpen || reducesMotion ? [0.0, -1, 1][place] : 0
                card(poster, size)
                    .rotationEffect(.degrees(8 * side), anchor: .bottom)
                    .offset(x: 18 * part * side)
                    .zIndex(place == 0 ? 1 : 0)
            }
            IconView(icon, size: 34 * part).foregroundStyle(theme.ink).zIndex(2)
        }
        .frame(width: size.width + 80 * part, height: size.height + 16 * part)
        .dynamicTypeSize(.large)
        .contentShape(Rectangle())
        .onTapGesture {
            withAnimation(reducesMotion ? nil : .easeInOut(duration: 0.3)) { order = Array(order.dropFirst()) + order.prefix(1) }
        }
        .onAppear { withAnimation(.spring(duration: 0.4, bounce: 0.2).delay(0.15)) { isOpen = true } }
        .accessibilityHidden(true)
    }

    private func card(_ place: Int, _ size: CGSize) -> some View {
        // As `Artwork` has it for posters.
        let shape = theme.notch > 0 ? AnyShape(Notched(notch: theme.notch)) : AnyShape(RoundedRectangle(cornerRadius: theme.posterCorner))
        return ZStack {
            shape.fill(theme.background)
            if posters.indices.contains(place) { Artwork(address: posters[place], size: size, shape: .poster).opacity(0.3) }
            shape.stroke(theme.muted.opacity(0.6), lineWidth: 2)
        }
        .frame(width: size.width, height: size.height)
    }
}
