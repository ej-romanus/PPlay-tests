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
                Group { if isStill { Artwork(address: nil, size: size, shape: .still) } else { PosterView(title: nil, size: size) } }
                    .breathes(place)
            }
        }
        .scrollDisabled(true)
        .accessibilityHidden(true)
    }
}

/// A whole row that is on its way. Nobody knows its name yet, or whether it will be there.
struct BlankSection: View {
    let size: CGSize
    var isStill = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        // As `HomeSection` has it, so that the pictures come in exactly where these are.
        VStack(alignment: .leading, spacing: 11) {
            RoundedRectangle(cornerRadius: 5).fill(theme.surface).frame(width: 150, height: 15)
                .frame(height: (measures.rowHead * 1.26).rounded())
                .breathes()
                .padding(.horizontal, measures.margin)
            BlankStrip(size: size, isStill: isStill)
        }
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
            // On the card, which has the colour of a surface itself.
            .fill(theme.faint(0.1))
            .frame(maxWidth: width ?? .infinity)
            .frame(height: height)
    }
}
