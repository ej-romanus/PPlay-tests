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
            ForEach(0..<Int(measures.page / (size.width + theme.gap)) + 1, id: \.self) { _ in
                if isStill { Artwork(address: nil, size: size, shape: .still) } else { PosterView(name: " ", address: nil, size: size) }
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
        let isPhone = measures.kind == .phone
        ZStack(alignment: .bottomLeading) {
            RoundedRectangle(cornerRadius: measures.hasTopBar ? theme.cardCorner : 0).fill(theme.surface)
            if !measures.hasTopBar { [Theme.Stop(tone: theme.background.opacity(0), at: 0.45), Theme.Stop(tone: theme.background, at: 0.98)].gradient() }
            VStack(alignment: .leading, spacing: 14) {
                box(width: 250, height: 46, corner: theme.smallCorner)
                box(width: 300, height: 16, corner: theme.smallCorner)
                box(width: isPhone ? nil : 206, height: isPhone ? 52 : 54, corner: theme.corner)
            }
            .frame(maxWidth: isPhone ? measures.column : 440, alignment: .leading)
            .padding(.horizontal, measures.margin)
            .padding(.bottom, isPhone ? 26 : measures.hasTopBar ? 32 : 44)
        }
        .frame(width: measures.hasTopBar ? measures.column : measures.page, height: height)
        .frame(width: measures.page)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Loading")
        .overlay(alignment: .top) { if !measures.hasTopBar { HomeHead(isOverPicture: false) } }
    }

    private func box(width: Double?, height: Double, corner: Double) -> some View {
        RoundedRectangle(cornerRadius: min(corner, height / 2))
            .fill(theme.surface)
            .frame(maxWidth: width ?? .infinity)
            .frame(height: height)
    }
}
