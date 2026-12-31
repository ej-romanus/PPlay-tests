import SwiftUI

struct AppearancePage: View {
    let goBack: () -> Void
    @Environment(\.measures) private var measures

    @MainActor init(goBack: @escaping () -> Void) {
        self.goBack = goBack
        // Each preview is written in its own theme's lettering, which has to be there before the text is.
        for name in Theme.Name.allCases { Lettering.load(name) }
    }

    var body: some View {
        NamedPage(name: tr("Appearance"), goBack: goBack) {
            part(tr("Theme")) { ThemeChoice() }
            part(tr("Accent colour")) { AccentChoice() }
            part(tr("Posters")) { PosterSizeChoice() }
            if measures.hasTopBar { part(tr("With a pointer")) { PreviewSwitch() } }
            #if os(iOS)
            if UIApplication.shared.supportsAlternateIcons { part(tr("App icon")) { AppIconChoice() } }
            #endif
        }
    }

    private func part(_ name: String, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 13) {
            RowHead(name)
            content()
        }
    }
}

private struct PreviewSwitch: View {
    @AppStorage(Glances.key) private var shows = true

    var body: some View {
        Card { Toggle(isOn: $shows) { LineWords(name: tr("Preview titles"), note: tr("A larger card comes up when the pointer rests on a poster")) } }
            .toggleStyle(SwitchLook())
            .frame(maxWidth: 640)
    }
}

/// Small choices beside each other: spread over a phone's width, and side by side in a larger window.
struct Spread<Item: Identifiable, Choice: View>: View {
    let items: [Item]
    /// The width of one.
    let size: Double
    @ViewBuilder let choice: (Item) -> Choice
    @Environment(\.measures) private var measures

    var body: some View {
        Group {
            if measures.kind == .phone {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 0) {
                        ForEach(Array(items.enumerated()), id: \.element.id) { place, item in
                            if place > 0 { Spacer(minLength: 0) }
                            choice(item)
                        }
                    }
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: size), spacing: 6)], spacing: 6) { ForEach(items) { choice($0) } }
                }
            } else {
                HStack(spacing: 16) { ForEach(items) { choice($0) } }
            }
        }
        // The ring around the first one stands out, and what is in it lines up with the text.
        .padding(.horizontal, measures.margin - 6)
    }
}

// MARK: Themes

private struct ThemeChoice: View {
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    /// The ring takes this much around a preview.
    private static let ring = 11.0

    var body: some View {
        if measures.kind == .phone {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 0), count: textSize.isAccessibilitySize ? 2 : 3), spacing: 14) { previews(CGSize(width: 100, height: 142)) }
                .padding(.horizontal, 12)
        } else {
            let room = min(720, measures.page) - 2 * (measures.margin - 5), width = min(158, ((room - 4 * 8) / 5 - Self.ring).rounded(.down))
            HStack(alignment: .top, spacing: 0) {
                ForEach(Theme.Name.allCases, id: \.self) { name in
                    if name != Theme.Name.allCases.first { Spacer(minLength: 0) }
                    ThemePreview(name: name, size: CGSize(width: width, height: width * 1.5))
                }
            }
            .padding(.horizontal, measures.margin - 5)
        }
    }

    private func previews(_ size: CGSize) -> some View { ForEach(Theme.Name.allCases, id: \.self) { ThemePreview(name: $0, size: size) } }
}

private struct ThemePreview: View {
    let name: Theme.Name
    let size: CGSize
    @Environment(Look.self) private var look
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let isChosen = look.name == name, title = Theme(name).title
        Button { look.name = name } label: {
            VStack(spacing: 7) {
                SmallHome(theme: Theme(name, tint: Pictures.shared.knownTint(of: HomeShelf.shared.featured?.title.poster)), size: size)
                    .padding(5.5)
                    .overlay { RoundedRectangle(cornerRadius: 17).strokeBorder(isChosen ? theme.ink : theme.ink.opacity(0), lineWidth: 2.5) }
                Text(title).lettering(size.width > 120 ? 15 : 14, .semibold).foregroundStyle(theme.text).lineLimit(2).multilineTextAlignment(.center)
                    // On a phone very large letters get all of the column, or the names would break in the middle.
                    .frame(maxWidth: measures.kind == .phone && textSize.isAccessibilitySize ? .infinity : size.width + 11)
            }
        }
        .buttonStyle(.press)
        .accessibilityElement()
        .accessibilityLabel(title)
        .accessibilityAddTraits(isChosen ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { look.name = name }
    }
}

/// Home in one theme, drawn small from the same values that the real page uses.
private struct SmallHome: View {
    let theme: Theme
    let size: CGSize

    var body: some View {
        let part = size.width / 128, hero = (size.height * 0.6).rounded()
        ZStack(alignment: .topLeading) {
            theme.background.color
            Artwork(address: HomeShelf.shared.artwork, size: CGSize(width: size.width, height: hero), anchor: UnitPoint(x: 0.5, y: 0.15))
            theme.heroFade.gradient.frame(height: hero + 1)
            Text("PPlay")
                .font(theme.titleFont(21 * part))
                .tracking(21 * part * theme.lettering.scale * theme.lettering.tracking)
                .textCase(theme.lettering.capitals ? .uppercase : nil)
                .foregroundStyle(theme.heroText)
                .fixedSize()
                .offset(x: 9 * part, y: size.height * 0.4)
            // How far someone is, in the theme's colour, above its button.
            Capsule().fill(theme.line)
                .overlay(alignment: .leading) { Capsule().fill(theme.progress).frame(width: (size.width - 18 * part) * 0.4) }
                .frame(width: size.width - 18 * part, height: 3 * part)
                .offset(x: 9 * part, y: size.height * 0.62)
            RoundedRectangle(cornerRadius: min(theme.corner, 7.5 * part)).fill(theme.mainBack)
                .frame(width: size.width - 18 * part, height: 15 * part)
                .offset(x: 9 * part, y: size.height * 0.66)
            HStack(spacing: 5 * part) {
                ForEach(0..<3, id: \.self) { poster($0).frame(width: 33.3 * part, height: 57 * part).clipShape(.rect(cornerRadius: min(6, theme.posterCorner))) }
            }
            .offset(x: 9 * part, y: size.height * 0.8)
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .clipShape(.rect(cornerRadius: 12))
        .environment(\.theme, theme)
        .accessibilityHidden(true)
    }

    @ViewBuilder private func poster(_ place: Int) -> some View {
        let posters = HomeShelf.shared.posters, part = size.width / 128
        if posters.indices.contains(place) {
            Artwork(address: posters[place], size: CGSize(width: (33.3 * part).rounded(.up), height: (57 * part).rounded(.up)))
        } else {
            theme.surface.color
        }
    }
}

// MARK: Posters

private struct PosterSizeChoice: View {
    @Environment(Look.self) private var look
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .bottom, spacing: 10) {
            ForEach(PosterSize.allCases) { size in
                let isChosen = look.posterSize == size, width = 46 * size.scale
                Button { look.posterSize = size } label: {
                    VStack(spacing: 8) {
                        HStack(spacing: 4) {
                            ForEach(0..<2, id: \.self) { _ in
                                RoundedRectangle(cornerRadius: min(6, theme.posterCorner)).fill(isChosen ? theme.ink : theme.muted.opacity(0.45))
                                    .frame(width: width * 0.72, height: width * 1.08)
                            }
                        }
                        Text(size.name).lettering(14, .semibold).foregroundStyle(theme.text)
                    }
                    .frame(maxWidth: .infinity, minHeight: 104, alignment: .bottom)
                    .padding(.vertical, 12)
                    .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
                    .overlay { RoundedRectangle(cornerRadius: theme.stillCorner).strokeBorder(isChosen ? theme.ink : theme.ink.opacity(0), lineWidth: 2.5) }
                }
                .buttonStyle(.press)
                .accessibilityLabel(tr("\(size.name) posters"))
                .accessibilityAddTraits(isChosen ? .isSelected : [])
            }
        }
        .frame(maxWidth: 460)
        .padding(.horizontal, measures.margin)
    }
}

// MARK: Accent

private struct AccentChoice: View {
    @Environment(Look.self) private var look

    private struct Option: Identifiable {
        var name: String
        /// `nil` for the theme's own, and for any other.
        var tone: Tone?
        var isAny = false
        var id: String { name }
    }

    var body: some View {
        let options = [Option(name: tr("The theme’s own colour"))] + Look.accents.map { Option(name: $0.name, tone: $0.tone) } + [Option(name: tr("Any colour"), isAny: true)]
        Spread(items: options, size: 46) { option in
            if option.isAny {
                AnyAccent()
            } else {
                Swatch(name: option.name, tone: option.tone ?? Theme(look.name).ownAccent, isChosen: look.accent == option.tone) { look.accent = option.tone }
            }
        }
    }
}

private struct Swatch: View {
    let name: String
    let tone: Tone
    let isChosen: Bool
    let choose: () -> Void

    var body: some View {
        Button(action: choose) {
            Circle().fill(tone).overlay { Circle().strokeBorder(Tone.black.opacity(0.18), lineWidth: 1) }.modifier(Ringed(isChosen: isChosen))
        }
        .buttonStyle(.press)
        .accessibilityLabel(name)
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }
}

private struct AnyAccent: View {
    @Environment(Look.self) private var look
    @Environment(\.self) private var environment

    private static let wheel = ["#FF5C5C", "#FFC93C", "#4BE08A", "#45C4FF", "#A07BFF", "#FF5FB0", "#FF5C5C"].map { Tone($0).color }

    var body: some View {
        let isChosen = look.accent.map { accent in !Look.accents.contains { $0.tone == accent } } ?? false
        Circle().fill(AngularGradient(colors: Self.wheel, center: .center, startAngle: .degrees(-90), endAngle: .degrees(270)))
            .modifier(Ringed(isChosen: isChosen))
            // The system's own well takes the touch, but it can't be drawn like the others.
            .overlay {
                ColorPicker("Any colour", selection: Binding { look.theme().accent.color } set: { look.accent = tone($0) }, supportsOpacity: false)
                    .labelsHidden()
                    .scaleEffect(1.5)
                    .opacity(0.02)
            }
            .frame(width: 46, height: 46)
            .clipShape(Circle())
            .contentShape(Circle())
            .accessibilityElement(children: .contain)
            .accessibilityAddTraits(isChosen ? .isSelected : [])
    }

    private func tone(_ colour: Color) -> Tone {
        let found = colour.resolve(in: environment)
        func step(_ part: Float) -> UInt8 { UInt8((max(0, min(1, part)) * 255).rounded()) }
        return Tone(red: step(found.red), green: step(found.green), blue: step(found.blue))
    }
}

/// The ring around a colour that is chosen.
private struct Ringed: ViewModifier {
    let isChosen: Bool
    @Environment(\.theme) private var theme

    func body(content: Content) -> some View {
        content
            .padding(6)
            .frame(width: 46, height: 46)
            .overlay { Circle().strokeBorder(isChosen ? theme.ink : theme.ink.opacity(0), lineWidth: 2) }
    }
}
