import SwiftUI

/// A film or series with its wide artwork, and its name on that in its own lettering.
struct WideCard: View {
    let poster: Poster
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let size = measures.wideCard, corner = theme.stillCorner
        TitleCard(title: TitleRef(poster), isStill: true, preview: poster, art: { art(size) }) {
            art(size)
                .tellsPlace()
                .overlay(alignment: .bottomLeading) {
                    ZStack(alignment: .bottomLeading) {
                        UnevenRoundedRectangle(bottomLeadingRadius: corner, bottomTrailingRadius: corner)
                            .fill(LinearGradient(colors: [.black.opacity(0), .black.opacity(0.4), .black.opacity(0.72)], startPoint: .top, endPoint: .bottom))
                            .frame(height: size.height * 0.62)
                        TitleName(name: poster.name, logo: poster.logo, size: measures.kind == .phone ? 20 : 25, width: (size.width * 0.62).rounded())
                            .foregroundStyle(.white)
                            .padding(.horizontal, 14).padding(.bottom, 12)
                    }
                    .dynamicTypeSize(...DynamicTypeSize.xLarge)
                }
                .overlay(alignment: .topLeading) { if poster.hasOscar == true { PosterBadge(text: tr("Oscar winner")).dynamicTypeSize(...DynamicTypeSize.xxLarge) } }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(poster.hasOscar == true ? tr("\(poster.name), Oscar winner") : poster.name)
        .accessibilityAddTraits(.isButton)
        .titleMenu(poster)
    }

    /// The name stands over it.
    private func art(_ size: CGSize) -> some View { TitlePicture(title: TitleRef(poster), kind: .wide, size: size, shape: .still, writesName: false) }
}
