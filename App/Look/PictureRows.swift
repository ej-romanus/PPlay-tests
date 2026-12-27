import SwiftUI

/// The name of a row or of a part of a page.
struct RowHead: View {
    let text: String
    /// Leads to everything in the row.
    var all: PageStep?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    init(_ text: String, all: PageStep? = nil) { (self.text, self.all) = (text, all) }

    var body: some View {
        Group {
            if let all {
                NavigationLink(value: all) {
                    HStack(spacing: 5) {
                        name.multilineTextAlignment(.leading)
                        IconView(.right, size: (measures.rowHead * 0.85).rounded()).foregroundStyle(theme.muted)
                    }
                    .frame(minHeight: 44)
                }
                .buttonStyle(.press)
                // Room for a finger, without moving what is above and below.
                .padding(.vertical, -10)
                .accessibilityHint("Shows all of them")
            } else {
                name
            }
        }
        .padding(.horizontal, measures.margin)
        .accessibilityAddTraits(.isHeader)
    }

    private var name: some View { Text(text).lettering(measures.rowHead, .bold).tracking(-0.01 * measures.rowHead) }
}

/// Pictures beside each other, from edge to edge.
struct Strip<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.measures) private var measures
    @Environment(\.theme) private var theme

    var body: some View {
        ScrollView(.horizontal) {
            LazyHStack(alignment: .top, spacing: theme.gap) { content }
        }
        .scrollIndicators(.hidden)
        .contentMargins(.horizontal, measures.margin, for: .scrollContent)
        .scrollClipDisabled()
        .showsArrows()
    }
}

/// How far someone is, inside the picture and with a margin, so that a round corner never cuts it.
struct ProgressLine: View {
    /// From 0 to 1.
    let part: Double
    var margin = 10.0
    @Environment(\.theme) private var theme

    var body: some View {
        GeometryReader { area in
            ZStack(alignment: .leading) {
                RoundedRectangle(cornerRadius: 2).fill(Tone.white.opacity(0.38))
                RoundedRectangle(cornerRadius: 2).fill(theme.heroPlay).frame(width: max(6, area.size.width * min(1, part)))
            }
        }
        .frame(height: 4)
        .padding(.horizontal, margin)
        .padding(.bottom, margin - 1)
        .accessibilityHidden(true)
    }
}

/// A film or series in a row or a grid.
struct PosterView: View {
    let name: String
    let address: URL?
    var size: CGSize?
    /// It came out a short while ago.
    var isNew = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let size = size ?? measures.poster
        VStack(alignment: .leading, spacing: 7) {
            Artwork(address: address, size: size, shape: .poster, name: name).tellsPlace()
                .overlay(alignment: .bottom) { if isNew { NewBadge() } }
            if theme.namesPosters {
                Text(name).lettering(13, .semibold).foregroundStyle(theme.text).lineLimit(1).frame(width: size.width, alignment: .leading)
            }
        }
        .accessibilityElement()
        .accessibilityLabel(isNew ? "\(name), new" : name)
    }
}

/// At the bottom edge of a poster. The poster keeps its size when the text grows, so this nearly does too.
private struct NewBadge: View {
    @Environment(\.theme) private var theme

    var body: some View {
        let corner = min(5, theme.posterCorner)
        Text("New").lettering(12, .bold).foregroundStyle(theme.onAccent)
            .padding(.horizontal, 9).padding(.top, 3).padding(.bottom, 2)
            .background(theme.accent, in: UnevenRoundedRectangle(topLeadingRadius: corner, topTrailingRadius: corner))
            .dynamicTypeSize(...DynamicTypeSize.xLarge)
    }
}
