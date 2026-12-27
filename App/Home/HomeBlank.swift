import SwiftUI

// Shapes in real sizes for what isn't there yet, so that nothing moves when it arrives.

/// Pictures that are on their way.
struct BlankStrip: View {
    let size: CGSize
    var isStill = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        Strip {
            ForEach(0..<Int(measures.page / (size.width + theme.gap)) + 1, id: \.self) { place in
                Group { if isStill { Artwork(address: nil, size: size, shape: .still) } else { PosterView(name: " ", address: nil, size: size) } }
                    .breathes(place)
            }
        }
        .scrollDisabled(true)
        .accessibilityHidden(true)
    }
}

/// The top of Home on the very first launch.
struct BlankHero: View {
    let height: Double
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let isTall = measures.isHomeCardTall
        ZStack(alignment: isTall ? .bottom : .bottomLeading) {
            RoundedRectangle(cornerRadius: theme.cardCorner).fill(theme.surface)
            VStack(alignment: isTall ? .center : .leading, spacing: 14) {
                box(width: 250, height: 46, corner: theme.smallCorner)
                box(width: 230, height: 16, corner: theme.smallCorner)
                box(width: isTall ? nil : 206, height: 46, corner: isTall ? theme.corner : theme.corner * 2)
            }
            .frame(maxWidth: isTall ? .infinity : 440, alignment: isTall ? .center : .leading)
            .padding(measures.homeInset)
            .breathes()
        }
        .frame(width: measures.homeCard, height: height)
        .frame(width: measures.page)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Loading")
    }

    private func box(width: Double?, height: Double, corner: Double) -> some View {
        RoundedRectangle(cornerRadius: min(corner, height / 2))
            .fill(theme.surface)
            .frame(maxWidth: width ?? .infinity)
            .frame(height: height)
    }
}
