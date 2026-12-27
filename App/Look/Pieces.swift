import SwiftUI

// What every page is put together from. Sizes and colours are the design's.

// MARK: Buttons

/// A button in one of the theme's looks. Its label brings the text and the icon.
struct ThemeButtonStyle: ButtonStyle {
    enum Look {
        /// The one thing to do.
        case main
        /// Beside it.
        case quiet
        /// In the accent, but not filled with it.
        case tinted
        /// The same two over artwork.
        case heroMain, hero
        /// Over a film, on whatever it shows.
        case film
    }

    var look: Look
    var height = 52.0
    /// As wide as there is room for.
    var fills = false
    var padding = 20.0
    /// With round ends, in a theme with round corners.
    var isPill = false

    func makeBody(configuration: Configuration) -> some View { Box(style: self, configuration: configuration) }

    private struct Box: View {
        let style: ThemeButtonStyle
        let configuration: Configuration
        @Environment(\.theme) private var theme
        @Environment(\.isEnabled) private var isEnabled

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: style.isPill && theme.corner >= 10 ? style.height / 2 : min(theme.corner, style.height / 2))
            let (back, front) = colours
            configuration.label
                .lettering(isLarge ? 17 : 16, style.look == .quiet || style.look == .hero || style.look == .film ? .semibold : .bold)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
                .foregroundStyle(front)
                .padding(.horizontal, style.padding)
                .frame(maxWidth: style.fills ? .infinity : nil, minHeight: style.height)
                .background(back, in: shape)
                .overlay { if isEnabled, style.look == .main, let edge = theme.edge { shape.strokeBorder(edge, lineWidth: 2) } }
                .contentShape(shape)
                .dimsUnderPointer()
                .pressed(configuration.isPressed)
        }

        /// The page's one large button.
        private var isLarge: Bool { style.look == .main && style.height >= 50 || style.look == .heroMain && style.height > 50 }

        private var colours: (Tone, Tone) {
            guard isEnabled else { return (theme.surface, theme.muted) }
            return switch style.look {
            case .main: (theme.accent, theme.onAccent)
            case .quiet: (theme.surface, theme.text)
            case .tinted: (theme.selected, theme.ink)
            case .heroMain: (theme.heroMain, theme.onHeroMain)
            case .hero: (theme.heroButton, theme.onHeroButton)
            case .film: (.white.opacity(0.18), .white)
            }
        }
    }
}

extension ButtonStyle where Self == ThemeButtonStyle {
    static func theme(_ look: ThemeButtonStyle.Look, height: Double = 52, fills: Bool = false, padding: Double = 20) -> ThemeButtonStyle {
        ThemeButtonStyle(look: look, height: height, fills: fills, padding: padding)
    }
}

/// For what has a look of its own, such as a poster or a line in a list.
struct PlainPress: ButtonStyle {
    /// Grows a little under a pointer.
    var lifts = false
    /// Goes a little paler under a finger.
    var pales = true

    func makeBody(configuration: Configuration) -> some View { Box(configuration: configuration, lifts: lifts, pales: pales) }

    private struct Box: View {
        let configuration: Configuration
        let lifts: Bool
        let pales: Bool
        @State private var isUnderPointer = false
        @Environment(\.accessibilityReduceMotion) private var reducesMotion

        var body: some View {
            let label = configuration.label.contentShape(Rectangle())
            Group {
                if lifts {
                    label
                        .scaleEffect(isUnderPointer && !reducesMotion ? 1.03 : 1)
                        .animation(Motion.quick(reduced: reducesMotion), value: isUnderPointer)
                        .onHover { isUnderPointer = $0 }
                } else {
                    label.dimsUnderPointer()
                }
            }
            .pressed(configuration.isPressed, pales: pales)
        }
    }
}

extension ButtonStyle where Self == PlainPress {
    static var press: PlainPress { PlainPress() }
    static var lift: PlainPress { PlainPress(lifts: true) }
}

private struct Pressed: ViewModifier {
    let isPressed: Bool
    let pales: Bool
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Environment(\.feelsPress) private var feelsPress

    func body(content: Content) -> some View {
        content
            .opacity(isPressed && pales ? 0.75 : 1)
            .scaleEffect(isPressed && !reducesMotion ? 0.97 : 1)
            .animation(Motion.quick(reduced: reducesMotion), value: isPressed)
            .sensoryFeedback(.impact(weight: .light, intensity: 0.7), trigger: isPressed) { _, isPressed in feelsPress && isPressed }
    }
}

extension View {
    fileprivate func pressed(_ isPressed: Bool, pales: Bool = true) -> some View { modifier(Pressed(isPressed: isPressed, pales: pales)) }
}

/// An icon and a word, as they stand on a button.
struct Caption: View {
    let text: String
    let icon: Icon
    var size = 21.0

    init(_ text: String, _ icon: Icon, size: Double = 21) { (self.text, self.icon, self.size) = (text, icon, size) }

    var body: some View {
        HStack(spacing: 9) {
            ChangingIcon(icon, size: size)
            Text(text)
        }
    }
}

/// Only an icon, with room for a finger.
struct IconButton: View {
    let label: String
    let icon: Icon
    var size = 24.0
    /// Behind it, for one that stands on a disc.
    var disc: Tone?
    let action: () -> Void

    init(_ label: String, _ icon: Icon, size: Double = 24, disc: Tone? = nil, action: @escaping () -> Void) {
        (self.label, self.icon, self.size, self.disc, self.action) = (label, icon, size, disc, action)
    }

    var body: some View {
        Button(action: action) {
            IconView(icon, size: size)
                .frame(minWidth: 44, minHeight: 44)
                .background { if let disc { Circle().fill(disc) } }
        }
        .buttonStyle(.press)
        // The icon would grow out of its disc. As in the system's own bars, it shows large when it is held.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityLabel(label)
        .accessibilityShowsLargeContentViewer { Label { Text(label) } icon: { Image("icon-\(icon.rawValue)") } }
    }
}

/// One of a few choices beside each other.
struct Chip: View {
    let text: String
    let isOn: Bool
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: min(theme.corner, 22))
        Button(action: action) {
            Text(text).lettering(15, .semibold).lineLimit(1)
                .foregroundStyle(isOn ? theme.onAccent : theme.text)
                .padding(.horizontal, 17)
                .frame(minHeight: 44)
                .background(isOn ? theme.accent : theme.surface, in: shape)
                .overlay { if isOn, let edge = theme.edge { shape.strokeBorder(edge, lineWidth: 2) } }
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

// MARK: Rows of pictures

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
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let size = size ?? measures.poster
        VStack(alignment: .leading, spacing: 7) {
            Artwork(address: address, size: size, shape: .poster, name: name).tellsPlace()
            if theme.namesPosters {
                Text(name).lettering(13, .semibold).foregroundStyle(theme.text).lineLimit(1).frame(width: size.width, alignment: .leading)
            }
        }
        .accessibilityElement()
        .accessibilityLabel(name)
    }
}

// MARK: Heroes

/// The large picture at the top of a page, with its shade and the lower edge its theme gives it. Below the bar at the top it
/// is a card between the margins.
struct Hero<Content: View>: View {
    let address: URL?
    let height: Double
    /// For a card of this width, wherever it is.
    var card: Double?
    var anchor = UnitPoint(x: 0.5, y: 0.2)
    /// Its picture stays until the artwork is there.
    var before: PageOrigin?
    @ViewBuilder let content: Content
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View { if let width = card ?? (measures.hasTopBar ? measures.column : nil) { asCard(width) } else { full } }

    /// Everything has the card's corners, so nothing has to be cut while the page moves.
    private func asCard(_ width: Double) -> some View {
        // The picture's corners are parts of a circle. The shades go half a point past them, or bright artwork shines through
        // along the edge.
        let shape = RoundedRectangle(cornerRadius: theme.cardCorner, style: .circular), shade = shape.inset(by: -0.5)
        let fades = theme.cardFades(isWide: measures.hasWideHero)
        return ZStack(alignment: .bottomLeading) {
            Artwork(address: address, size: CGSize(width: width, height: height), shape: .card, anchor: anchor, before: before).tellsPlace()
            ForEach(fades.indices, id: \.self) { shade.fill(fades[$0].gradient) }
            content.foregroundStyle(theme.heroText)
        }
        .frame(width: width, height: height)
        .overlay { if let border = theme.posterBorder { shape.strokeBorder(border.tone, lineWidth: border.width).allowsHitTesting(false) } }
        .overlay(alignment: .bottom) { if theme.heroIsTorn { torn(beside: theme.cardCorner) } }
        .accessibilityElement(children: .contain)
        .frame(width: measures.page)
    }

    private func torn(beside corner: Double = 0) -> some View { TornEdge(corner: corner).fill(theme.background).frame(height: 7).offset(y: 0.5).accessibilityHidden(true) }

    private var full: some View {
        ZStack(alignment: .bottomLeading) {
            ZStack {
                Artwork(address: address, size: CGSize(width: measures.page, height: height), anchor: anchor, before: before)
                    .staysBehind()
                    .clipShape(UpFromBelow())
                if measures.hasWideHero { ForEach(theme.heroWideFades.indices, id: \.self) { theme.heroWideFades[$0].gradient } }
                else { theme.heroFade.gradient }
            }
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

// MARK: Lists

/// A card with lines in it.
struct Card<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(theme.surface)
            .clipShape(.rect(cornerRadius: theme.stillCorner))
            .padding(.horizontal, measures.margin)
    }
}

/// Between two lines of a card.
struct Rule: View {
    @Environment(\.theme) private var theme

    var body: some View { Rectangle().fill(theme.line).frame(height: 1).accessibilityHidden(true) }
}

/// A name with its value at the end of the line, or below it when the text is very large.
struct NamedValue<Value: View>: View {
    let name: String
    @ViewBuilder let value: Value
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 13))
        layout {
            // It only takes what it needs, or half of the line would be its own while a longer value is cut off.
            Text(name).lettering(16, .medium).frame(maxWidth: isLarge ? .infinity : nil, alignment: .leading)
            if !isLarge { Spacer(minLength: 0) }
            value.lineLimit(isLarge ? nil : 1)
        }
        .multilineTextAlignment(.leading)
    }
}

/// A line that opens something.
struct Line: View {
    let text: String
    var icon: Icon?
    var value = ""
    /// The small arrow at the end.
    var opens = true
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 13) {
            if let icon { IconView(icon, size: 22) }
            NamedValue(name: text) { if !value.isEmpty { Text(value).lettering(15).foregroundStyle(theme.muted) } }
            if opens { IconView(.right, size: 16).foregroundStyle(theme.muted) }
        }
        .foregroundStyle(theme.text)
        .padding(.horizontal, 14).padding(.vertical, 10)
        .frame(minHeight: 54)
        .contentShape(Rectangle())
    }
}

/// Nothing here yet, or nothing found: what happened, what to do, and the buttons that do it.
struct Notice<Buttons: View>: View {
    let icon: Icon
    let title: String
    let text: String
    @ViewBuilder let buttons: Buttons
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(spacing: 14) {
            IconView(icon, size: 40).foregroundStyle(theme.ink)
            Text(title).lettering(21, .bold).accessibilityAddTraits(.isHeader)
            Text(text).lettering(16).lineSpacing(2.4).foregroundStyle(theme.muted).frame(maxWidth: 300)
            VStack(spacing: 10) { buttons }.frame(maxWidth: 320).padding(.top, 6)
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: .infinity)
    }
}

/// Text to type into, in a box of the theme's.
struct BoxedField: ViewModifier {
    @Environment(\.theme) private var theme

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: min(theme.corner, 26))
        content
            .textFieldStyle(.plain)
            .lettering(17, .medium)
            .foregroundStyle(theme.text)
            .padding(.horizontal, 16)
            .frame(minHeight: 52)
            .background(theme.surface, in: shape)
            .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
    }
}

extension View {
    func boxed() -> some View { modifier(BoxedField()) }
}
