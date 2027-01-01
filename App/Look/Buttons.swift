import SwiftUI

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
    var height = 50.0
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
                .overlay { if isEnabled, style.look == .main, let edge = theme.mainEdge { shape.strokeBorder(edge, lineWidth: 2) } }
                .contentShape(shape)
                .answersPointer(in: shape)
                .pressed(configuration.isPressed)
        }

        /// The page's one large button.
        private var isLarge: Bool { style.look == .main && style.height >= 50 || style.look == .heroMain && style.height > 50 }

        private var colours: (Tone, Tone) {
            guard isEnabled else { return style.look == .main ? (theme.mainOff, theme.onMainOff) : (theme.surface, theme.muted) }
            return switch style.look {
            case .main: (theme.mainBack, theme.onMain)
            case .quiet: (theme.surface, theme.text)
            case .tinted: (theme.selected, theme.ink)
            case .heroMain: (theme.heroMain, theme.onHeroMain)
            case .hero: (theme.heroButton, theme.onHeroButton)
            case .film: (theme.isSolid ? Theme.solidOverFilm : .white.opacity(0.18), .white)
            }
        }
    }
}

extension ButtonStyle where Self == ThemeButtonStyle {
    static func theme(_ look: ThemeButtonStyle.Look, height: Double = 50, fills: Bool = false, padding: Double = 20, isPill: Bool = false) -> ThemeButtonStyle {
        ThemeButtonStyle(look: look, height: height, fills: fills, padding: padding, isPill: isPill)
    }
}

/// For what has a look of its own, such as a poster or a line in a list.
struct PlainPress: ButtonStyle {
    /// Grows a little under a pointer.
    var lifts = false
    /// Goes a little paler under a finger.
    var pales = true
    /// For a small icon alone.
    var isRound = false
    /// How much it grows under a pointer, for what stands on a film by itself. The system would lay a box behind it.
    var grows: Double?

    func makeBody(configuration: Configuration) -> some View { Box(configuration: configuration, lifts: lifts, pales: pales, isRound: isRound, grows: grows) }

    private struct Box: View {
        let configuration: Configuration
        let lifts: Bool
        let pales: Bool
        let isRound: Bool
        let grows: Double?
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
                } else if let grows, !Device.isMac {
                    label
                        .scaleEffect(isUnderPointer && !reducesMotion ? grows : 1)
                        .opacity(isUnderPointer && reducesMotion ? 0.8 : 1)
                        .animation(Motion.quick(reduced: reducesMotion), value: isUnderPointer)
                        .onHover { isUnderPointer = $0 }
                } else {
                    label.answersPointer(in: RoundedRectangle(cornerRadius: isRound ? 22 : 8))
                }
            }
            // Only posters and other cards lift. They are larger, so they go a little deeper too.
            .pressed(configuration.isPressed, pales: pales, isCard: lifts)
        }
    }
}

extension ButtonStyle where Self == PlainPress {
    static var press: PlainPress { PlainPress() }
    static var lift: PlainPress { PlainPress(lifts: true) }
    /// An icon on a film, without anything behind it.
    static var bare: PlainPress { PlainPress(grows: 1.1) }
    /// The same for words.
    static var bareWords: PlainPress { PlainPress(grows: 1.04) }
}

/// How something gives way under a finger: down at once, and back with a small spring, as if it had some weight.
enum Press {
    static func depth(isCard: Bool) -> Double { isCard ? 0.95 : 0.97 }

    static func motion(isPressed: Bool) -> Animation { isPressed ? .easeOut(duration: 0.1) : .spring(duration: 0.3, bounce: 0.28) }
}

private struct Pressed: ViewModifier {
    let isPressed: Bool
    let pales: Bool
    let isCard: Bool
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Environment(\.feelsPress) private var feelsPress

    func body(content: Content) -> some View {
        content
            .opacity(isPressed && pales ? 0.75 : 1)
            .scaleEffect(isPressed && !reducesMotion ? Press.depth(isCard: isCard) : 1)
            .animation(reducesMotion ? nil : Press.motion(isPressed: isPressed), value: isPressed)
            .feels(.press, when: isPressed) { _, isPressed in feelsPress && isPressed }
    }
}

extension View {
    fileprivate func pressed(_ isPressed: Bool, pales: Bool = true, isCard: Bool = false) -> some View {
        modifier(Pressed(isPressed: isPressed, pales: pales, isCard: isCard))
    }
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
        .buttonStyle(PlainPress(isRound: true))
        // The icon would grow out of its disc. As in the system's own bars, it shows large when it is held.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityLabel(label)
        .helped(label)
        .accessibilityShowsLargeContentViewer { Label { Text(label) } icon: { Image("icon-\(icon.rawValue)") } }
    }
}

/// One of a few choices beside each other.
struct Chip: View {
    let text: String
    let isOn: Bool
    var icon: Icon?
    var leading = ChipFace.round, trailing = ChipFace.round
    let action: () -> Void

    var body: some View {
        Button(action: action) { ChipFace(text: text, isOn: isOn, icon: icon, leading: leading, trailing: trailing) }
            .buttonStyle(.press)
            .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// How it looks, also for a menu. What is chosen stands in the page's colour on the text's, because the accent is for what is on.
struct ChipFace: View {
    /// Empty for an icon alone.
    let text: String
    var isOn = false
    var icon: Icon?
    /// Of the icon, if it isn't the text's.
    var tone: Tone?
    /// Something goes on in the place of the icon.
    var isBusy = false
    /// A menu, which a small arrow says.
    var opens = false
    /// The corners at each end. Two that belong together have small ones where they meet.
    var leading = ChipFace.round, trailing = ChipFace.round
    @Environment(\.theme) private var theme

    static let height = 38.0, round = height / 2

    var body: some View {
        let shape = UnevenRoundedRectangle(topLeadingRadius: leading, bottomLeadingRadius: leading, bottomTrailingRadius: trailing, topTrailingRadius: trailing)
        let words = isOn ? theme.background : theme.text
        HStack(spacing: 6) {
            ChosenTick(isOn: isOn)
            if isBusy { ProgressView().controlSize(.small).tint(theme.ink.color) }
            else if let icon { IconView(icon, size: 17).foregroundStyle(tone ?? words) }
            if !text.isEmpty { Text(text).lettering(15, .semibold).lineLimit(1).animation(Motion.fade, value: isOn) }
            if opens { IconView(.down, size: 14) }
        }
        .foregroundStyle(words.color)
        .padding(.horizontal, text.isEmpty ? 13.5 : 17)
        .frame(minHeight: Self.height)
        // Only the colours, not the room that a tick takes.
        .animation(Motion.fade) { label in
            label
                .background((isOn ? theme.text : theme.faint(0.08)).color, in: shape)
                .overlay { shape.strokeBorder(theme.faint(0.22).color, lineWidth: 1).opacity(isOn ? 0 : 1) }
        }
        // Room for a finger.
        .frame(minWidth: 44, minHeight: 44)
        .contentShape(Rectangle())
    }
}
