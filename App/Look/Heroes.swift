import SwiftUI

/// The large picture at the top of a page, with its shade and the lower edge its theme gives it. Below the bar at the top it
/// is a card between the margins.
struct Hero<Content: View>: View {
    let title: TitleRef
    /// Off while more may become known of its pictures.
    let isDecided: Bool
    let height: Double
    /// For a card of this width, wherever it is.
    var card: Double?
    var anchor = UnitPoint(x: 0.5, y: 0.2)
    /// Its picture stays until the artwork is there.
    var before: PageOrigin?
    /// For a tap on the artwork, where no words or buttons are.
    var onTap: (() -> Void)?
    /// The artwork is this high and goes over into the page, in themes where it can.
    var spread: Double?
    @ViewBuilder let content: Content
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let (size, shape) = measures.heroArt(height: height, card: card, spread: spread, theme)
        switch shape {
        case .melting: melting(size)
        case .card: asCard(size)
        default: full(size)
        }
    }

    /// The name stands over it.
    private func art(_ size: CGSize, _ shape: Artwork.Shape) -> some View {
        TitlePicture(title: title, kind: .wide, size: size, shape: shape, anchor: anchor, before: before, writesName: false, isDecided: isDecided, isUrgent: true)
    }

    /// Everything has the card's corners, so nothing has to be cut while the page moves.
    private func asCard(_ size: CGSize) -> some View {
        // The picture's corners are parts of a circle. The shades go half a point past them, or bright artwork shines through
        // along the edge.
        let shape = RoundedRectangle(cornerRadius: theme.cardCorner, style: .circular), shade = shape.inset(by: -0.5)
        let fades = theme.cardFades(isWide: measures.hasWideHero)
        return ZStack(alignment: .bottomLeading) {
            ZStack {
                art(size, .card).tellsPlace()
                ForEach(fades.indices, id: \.self) { shade.fill(fades[$0].gradient) }
            }
            .tapped(onTap)
            content.foregroundStyle(theme.heroText)
        }
        .frame(width: size.width, height: height)
        .overlay { if let border = theme.posterBorder { shape.strokeBorder(border.tone, lineWidth: border.width).allowsHitTesting(false) } }
        .overlay(alignment: .bottom) { if theme.heroIsTorn { torn(beside: theme.cardCorner) } }
        .accessibilityElement(children: .contain)
        .frame(width: measures.page)
    }

    /// The words and buttons are where the card has them. What comes below them lies over the rest of the artwork.
    private func melting(_ size: CGSize) -> some View {
        content.foregroundStyle(theme.heroText)
            .frame(width: size.width, height: height, alignment: .bottomLeading)
            .background(alignment: .top) { art(size, .melting).tellsPlace().tapped(onTap) }
            .accessibilityElement(children: .contain)
            .frame(width: measures.page)
    }

    private func torn(beside corner: Double = 0) -> some View { TornEdge(corner: corner).fill(theme.background).frame(height: 7).offset(y: 0.5).accessibilityHidden(true) }

    private func full(_ size: CGSize) -> some View {
        ZStack(alignment: .bottomLeading) {
            ZStack {
                art(size, .plain)
                    .staysBehind()
                    .clipShape(UpFromBelow())
                    .tellsPlace()
                if measures.hasWideHero { ForEach(theme.heroWideFades.indices, id: \.self) { theme.heroWideFades[$0].gradient } }
                else { theme.heroFade.gradient }
            }
            .tapped(onTap)
            content.foregroundStyle(theme.heroText)
        }
        .frame(width: measures.page, height: height)
        // Laid over the picture in the page's colour, which costs less than cutting it.
        .overlay(alignment: .bottom) {
            if theme.heroIsTorn { torn() }
            if theme.heroCorner > 0 { CornersBelow(radius: theme.heroCorner).fill(theme.background).frame(height: theme.heroCorner).offset(y: 0.5).accessibilityHidden(true) }
        }
        .accessibilityElement(children: .contain)
    }
}

extension Measures {
    /// How large the artwork at the top of a page is, and how it is cut.
    /// - Parameters:
    ///   - card: how wide it is, for a card wherever it is.
    ///   - spread: how high it is in themes where it goes over into the page.
    func heroArt(height: Double, card: Double? = nil, spread: Double? = nil, _ theme: Theme) -> (size: CGSize, shape: Artwork.Shape) {
        guard let width = card ?? (hasTopBar ? column : nil) else { return (CGSize(width: page, height: height), .plain) }
        if let spread, theme.meltsArt { return (CGSize(width: width, height: spread), .melting) }
        return (CGSize(width: width, height: height), .card)
    }

    /// What the store makes for the page of a title, so that it can be asked for before the page is there.
    @MainActor func titleCut(_ theme: Theme, scale: Double) -> Cut {
        let art = heroArt(height: titleHero, spread: titleSpread, theme)
        return Artwork.cut(art.size, art.shape, scale: scale, anchor: titleAnchor, theme)
    }
}

private extension View {
    @ViewBuilder func tapped(_ action: (() -> Void)?) -> some View {
        if let action { contentShape(Rectangle()).onTapGesture(perform: action) } else { self }
    }
}

/// Half circles along the lower edge, where a ticket was torn off.
struct TornEdge: Shape {
    /// Where the edge has round ends, it is whole there.
    var corner = 0.0

    func path(in area: CGRect) -> Path {
        var path = Path()
        for middle in stride(from: area.minX + 15 + corner, through: area.maxX + (corner > 0 ? -corner - 6 : 10), by: 20) {
            path.addEllipse(in: CGRect(x: middle - 6, y: area.maxY - 6, width: 12, height: 12))
        }
        return path.intersection(Path(area))
    }
}

/// What two round lower corners leave over.
struct CornersBelow: Shape {
    var radius: Double

    func path(in area: CGRect) -> Path {
        var path = Path()
        path.move(to: CGPoint(x: area.minX, y: area.maxY))
        path.addArc(center: CGPoint(x: area.minX + radius, y: area.maxY - radius), radius: radius, startAngle: .degrees(180), endAngle: .degrees(90), clockwise: true)
        path.closeSubpath()
        path.move(to: CGPoint(x: area.maxX, y: area.maxY))
        path.addArc(center: CGPoint(x: area.maxX - radius, y: area.maxY - radius), radius: radius, startAngle: .degrees(90), endAngle: .degrees(0), clockwise: true)
        path.closeSubpath()
        return path
    }
}

/// Genre, length and year, or what is known of them, and then what IMDb and Metacritic think. Where there is little room, the
/// last ones stay.
struct Facts: View {
    let facts: [String]
    /// "8.4"
    var imdb: String?
    /// "82"
    var metacritic: String?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let isPhone = measures.kind == .phone, size = isPhone ? 14.0 : 15, gap = isPhone ? 7.0 : 9
        ViewThatFits(in: .horizontal) {
            ForEach(Array(0...max(0, facts.count - 1)), id: \.self) { first in
                let shown = facts.dropFirst(first)
                HStack(spacing: gap) {
                    ForEach(Array(shown.enumerated()), id: \.offset) { place, fact in
                        if place > 0 { Dot() }
                        Text(fact).lineLimit(1)
                    }
                    if let imdb {
                        if !shown.isEmpty { Dot() }
                        IMDbRating(value: imdb, size: size)
                    }
                    if let metacritic {
                        if !shown.isEmpty || imdb != nil { Dot() }
                        MetacriticRating(value: metacritic)
                    }
                }
            }
            // Very large text on a small screen.
            if let metacritic {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: gap) {
                        if let last = facts.last { Text(last).lineLimit(1) }
                        if !facts.isEmpty, imdb != nil { Dot() }
                        if let imdb { IMDbRating(value: imdb, size: size) }
                    }
                    MetacriticRating(value: metacritic)
                }
            }
        }
        .lettering(size, .medium)
        .foregroundStyle(theme.heroMuted)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel((facts + [imdb.map { "IMDb \($0)" }, metacritic.map { "Metacritic \($0)" }].compactMap { $0 }).joined(separator: ", "))
    }
}

/// Between two facts on one line.
struct Dot: View {
    var body: some View { Circle().frame(width: 3, height: 3).opacity(0.75) }
}

/// A rating and the site's yellow badge, which looks the same in every theme.
private struct IMDbRating: View {
    let value: String
    let size: Double
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .subheadline) private var scale = 1.0

    var body: some View {
        HStack(spacing: 7 * scale) {
            Text(value).foregroundStyle(theme.heroText)
            Text(verbatim: "IMDb")
                .font(.system(size: size * scale, weight: .black).width(.condensed))
                .foregroundStyle(.black)
                .padding(.horizontal, 5 * scale)
                .padding(.vertical, scale)
                .background(Color(red: 0.961, green: 0.773, blue: 0.094), in: .rect(cornerRadius: 3.5 * scale))
        }
        .lineLimit(1)
        .fixedSize()
    }
}

/// The critics' score and Metacritic's round mark, which looks the same in every theme too.
private struct MetacriticRating: View {
    let value: String
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .subheadline) private var scale = 1.0

    var body: some View {
        HStack(spacing: 6 * scale) {
            Text(value).foregroundStyle(theme.heroText)
            Image("mark-metacritic").resizable().scaledToFit().frame(width: 19 * scale, height: 19 * scale)
        }
        .lineLimit(1)
        .fixedSize()
    }
}
