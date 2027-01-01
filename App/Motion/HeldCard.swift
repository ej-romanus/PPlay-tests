#if os(iOS)
import SwiftUI

/// Above the menu of a poster that is held: its wide artwork and what it is about, as a pointer gets it. The buttons are in the menu.
struct HeldCard: View {
    let poster: Poster
    // From outside, because the system shows it in a place of its own.
    let core: Core
    let measures: Measures

    var body: some View {
        Inside(poster: poster, core: core, width: width)
            .themed(tint: PageOrigin.tint(of: poster.poster, on: Look.shared))
            .environment(Look.shared)
            .environment(\.measures, measures)
            .environment(\.isOffline, core.isOffline)
            // The row's list doesn't say much of it.
            .onAppear { HomeShelf.shared.tellMore(about: Described(type: poster.type, id: poster.id)) }
    }

    private var width: Double {
        let window: Double = measures.window.width
        return min(340, window - 48).rounded()
    }

    private struct Inside: View {
        let poster: Poster
        let core: Core
        let width: Double
        @Environment(\.theme) private var theme
        @Environment(\.accessibilityReduceMotion) private var reducesMotion

        var body: some View {
            let glance = TitleGlance(poster, core)
            VStack(alignment: .leading, spacing: 0) {
                GlanceArtwork(glance: glance, size: CGSize(width: width, height: (width * 9 / 16).rounded()), before: before)
                VStack(alignment: .leading, spacing: 9) {
                    // It has its room from the start, as the system doesn't make the card larger later.
                    ZStack(alignment: .leading) {
                        Text(verbatim: " ").lettering(15).hidden()
                        if !glance.facts.isEmpty || glance.imdb != nil { GlanceFacts(glance: glance) }
                    }
                    story(glance)
                }
                .padding(.horizontal, 16).padding(.top, 13).padding(.bottom, 16)
                .animation(Motion.quick(reduced: reducesMotion), value: glance.isAsking)
            }
            .dynamicTypeSize(...DynamicTypeSize.large)
            .frame(width: width)
            .background(theme.sheet)
        }

        private func story(_ glance: TitleGlance) -> some View {
            ZStack(alignment: .topLeading) {
                Text(glance.story ?? " ").lettering(13).foregroundStyle(theme.muted)
                    .lineLimit(2, reservesSpace: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if glance.isAsking {
                    VStack(alignment: .leading, spacing: 8) {
                        TitleBlank(height: 11)
                        TitleBlank(width: width * 0.55, height: 11)
                    }
                    .padding(.top, 2)
                }
            }
        }

        /// The poster, which is there already.
        private var before: PageOrigin {
            let size = CGSize(width: 116, height: 174)
            return PageOrigin(area: CGRect(origin: .zero, size: size), art: AnyView(TitlePicture(title: TitleRef(poster), size: size)), corner: theme.posterCorner, poster: poster.poster)
        }
    }
}
#endif
