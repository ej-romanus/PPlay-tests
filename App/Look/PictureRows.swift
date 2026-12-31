import SwiftUI

/// The name of a row or of a part of a page.
struct RowHead: View {
    let text: String
    /// A few quiet words beside it.
    var note: String?
    /// Leads to everything in the row.
    var all: PageStep?
    /// The same, where that is another place.
    var open: (() -> Void)?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    init(_ text: String, note: String? = nil, all: PageStep? = nil, open: (() -> Void)? = nil) { (self.text, self.note, self.all, self.open) = (text, note, all, open) }

    var body: some View {
        Group {
            if all != nil || open != nil {
                Group { if let all { NavigationLink(value: all) { nameWithArrow } } else if let open { Button(action: open) { nameWithArrow } } }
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

    private var nameWithArrow: some View {
        HStack(spacing: 5) {
            name.multilineTextAlignment(.leading)
            IconView(.right, size: (measures.rowHead * 0.85).rounded()).foregroundStyle(theme.muted)
        }
        .frame(minHeight: 44)
    }

    private var name: some View {
        HStack(alignment: .firstTextBaseline, spacing: 9) {
            Text(text).lettering(measures.rowHead, .bold).tracking(-0.01 * measures.rowHead).layoutPriority(1)
            if let note { Text(note).lettering(measures.hasTopBar ? 14 : 13, .medium).foregroundStyle(theme.muted).lineLimit(1) }
        }
    }
}

/// Pictures beside each other, from edge to edge.
struct Strip<Content: View>: View {
    /// The empty room at the sides of each picture, which goes out into the margin.
    var outset = 0.0
    @ViewBuilder let content: Content
    @Environment(\.measures) private var measures
    @Environment(\.theme) private var theme

    var body: some View {
        ScrollView(.horizontal) {
            LazyHStack(alignment: .top, spacing: theme.gap) { content }.scrollTargetLayout()
        }
        .restsOnCard()
        .scrollIndicators(.hidden)
        .contentMargins(.horizontal, measures.margin - outset, for: .scrollContent)
        .scrollClipDisabled()
        .showsArrows()
    }
}

extension View {
    /// After a flick the row stops with a card at the margin, wherever the flick would have ended: not after one screen, as iOS has it
    /// otherwise on an iPhone. Under a pointer on a Mac a row stays where two fingers leave it.
    @ViewBuilder fileprivate func restsOnCard() -> some View {
        #if os(iOS)
        scrollTargetBehavior(.viewAligned(limitBehavior: .never))
        #else
        self
        #endif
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
                RoundedRectangle(cornerRadius: 2).fill(theme.rest)
                FilledPart(part: part, width: area.size.width, tone: theme.heroPlay)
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
    /// `nil` for one that is on its way.
    let title: TitleRef?
    var size: CGSize?
    /// It came out a short while ago.
    var isNew = false
    /// Below the picture there is room for how far the viewer is. Most posters have their lettering at the foot, so nothing lies on that.
    var hasLine = false
    /// From 0 to 1, or `nil` for one that isn't begun.
    var part: Double?
    /// Its picture is wide or square, and is shown whole.
    var isFitted = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let size = size ?? measures.poster, name = title?.name ?? " "
        VStack(alignment: .leading, spacing: 7) {
            Group {
                if let title { TitlePicture(title: title, size: size, isFitted: isFitted) } else { Artwork(address: nil, size: size, shape: .poster) }
            }
                .tellsPlace()
                .overlay(alignment: .topLeading) { if isNew { PosterBadge(text: tr("New")).dynamicTypeSize(...DynamicTypeSize.xxLarge) } }
                .padding(.bottom, hasLine ? 7 : 0)
                .overlay(alignment: .bottomLeading) {
                    if hasLine, let part {
                        ZStack(alignment: .leading) {
                            RoundedRectangle(cornerRadius: 1.5).fill(theme.faint(0.22))
                            FilledPart(part: part, width: size.width, tone: theme.progress)
                        }
                        .frame(width: size.width, height: 3)
                        .accessibilityHidden(true)
                    }
                }
            if theme.namesPosters {
                Text(name).lettering(13, .semibold).foregroundStyle(theme.text).lineLimit(1).frame(width: size.width, alignment: .leading)
            }
        }
        .accessibilityElement()
        .accessibilityLabel(isNew ? tr("\(name), new") : name)
    }
}

/// In the upper corner of a poster, because the names in the artwork are mostly at the bottom.
struct PosterBadge: View {
    let text: String
    @Environment(\.theme) private var theme

    var body: some View {
        Text(text).lettering(12, .bold).foregroundStyle(theme.onAccent)
            .lineLimit(1).minimumScaleFactor(0.7)
            .padding(.horizontal, 7).padding(.vertical, 3)
            .background(theme.accent, in: .rect(cornerRadius: min(theme.smallCorner, 6)))
            .padding(6)
    }
}
