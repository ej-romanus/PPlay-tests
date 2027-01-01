import SwiftUI

/// The look the viewer chose: one of the themes, and maybe an accent of their own. Main thread only.
@MainActor @Observable
final class Look {
    static let shared = Look()

    /// The colours to choose from, beside the theme's own and any other.
    static let accents: [(name: String, tone: Tone)] = [
        (tr("Tomato"), Tone("#FF6A4D")), (tr("Marigold"), Tone("#FFB931")), (tr("Mint"), Tone("#4FD6B4")), (tr("Sky"), Tone("#5CB8FF")), (tr("Violet"), Tone("#B794FF")),
    ]

    var name: Theme.Name {
        didSet {
            guard name != oldValue else { return }
            Lettering.load(name)
            saved.set(name.rawValue, forKey: "Theme")
        }
    }

    /// `nil` for the theme's own.
    var accent: Tone? { didSet { saved.set(accent?.hex, forKey: "Accent") } }

    var posterSize: PosterSize { didSet { saved.set(posterSize == .usual ? nil : posterSize.rawValue, forKey: "PosterSize") } }

    /// Of the page on screen, for the bar beside or below it.
    var tint: Tone?
    /// The page on screen was moved so far that nothing of its tint is left at its top. The bar there goes over to the page's own colour with it.
    var isPastGlow = false
    /// The page on screen is dark in every theme, and the bar goes on in this colour.
    var barTone: Tone?
    /// The page on screen has artwork under the clock.
    var isOverArtwork = false

    @ObservationIgnored private let saved: UserDefaults

    init(saved: UserDefaults = .standard) {
        self.saved = saved
        name = saved.string(forKey: "Theme").flatMap(Theme.Name.init) ?? .cinema
        accent = saved.string(forKey: "Accent").flatMap(Tone.init(read:))
        posterSize = saved.string(forKey: "PosterSize").flatMap(PosterSize.init) ?? .usual
        Lettering.load(name)
    }

    /// Something else changed what is saved.
    func readAgain() {
        name = saved.string(forKey: "Theme").flatMap(Theme.Name.init) ?? .cinema
        accent = saved.string(forKey: "Accent").flatMap(Tone.init(read:))
        posterSize = saved.string(forKey: "PosterSize").flatMap(PosterSize.init) ?? .usual
    }

    /// Of the bar beside or below the page on screen.
    var barTheme: Theme {
        guard let barTone else { return theme(tint: tint) }
        var theme = theme(tint: tint).onFilm
        (theme.background, theme.glow, theme.line) = (barTone, barTone, .white.opacity(0.14))
        // The page's own ink is made for the page's own ground. This one is for dark ones already.
        theme.ink = theme.heroPlay
        for _ in 0..<14 where theme.ink.contrast(with: barTone) < 4.5 { theme.ink = theme.ink.mixed(with: .white, by: 0.18) }
        theme.edge = nil
        return theme
    }

    func theme(tint: Tone? = nil) -> Theme { Theme(name, tint: tint, accent: accent) }
}

extension EnvironmentValues {
    /// What the views take their colours, lettering and shapes from. A page with a tint of its own passes its own on.
    @Entry var theme = Theme(.cinema)
    /// Buttons answer a finger with a light tap from the device. Only the player's do, where nobody looks at the button.
    @Entry var feelsPress = false
}

extension View {
    /// Everything inside looks like the chosen theme, with the colour of the title it is about.
    func themed(tint: Tone? = nil) -> some View { modifier(Themed(tint: tint)) }
}

/// Suits a theme to what the viewer asked for in the device's settings for everything they look at: `eyes(theme)`.
@propertyWrapper
struct ViewersEyes: DynamicProperty {
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var isSolid

    var wrappedValue: (Theme) -> Theme {
        let isClearer = contrast == .increased, isSolid = isSolid
        return { theme in
            let theme = isClearer ? theme.clearer : theme
            return isSolid ? theme.solid : theme
        }
    }
}

/// Whether someone uses PPlay through VoiceOver or Switch Control. The tests can say so too.
@propertyWrapper struct Assisted: DynamicProperty {
    @Environment(\.accessibilityVoiceOverEnabled) private var hasVoiceOver
    @Environment(\.accessibilitySwitchControlEnabled) private var hasSwitches

    var wrappedValue: Bool {
        #if DEBUG
        if UserDefaults.standard.bool(forKey: "assisted") { return true }
        #endif
        return hasVoiceOver || hasSwitches
    }
}

/// For whoever can't rely on colours alone: a tick beside what is chosen, where otherwise only the colour behind it says so.
struct ChosenTick: View {
    let isOn: Bool
    var size = 15.0
    @Environment(\.accessibilityDifferentiateWithoutColor) private var needsShapes

    var body: some View { if isOn, needsShapes { IconView(.check, size: size) } }
}

private struct Themed: ViewModifier {
    let tint: Tone?
    @Environment(Look.self) private var look
    @ViewersEyes private var eyes

    func body(content: Content) -> some View {
        let theme = eyes(look.theme(tint: tint))
        content
            .environment(\.theme, theme)
            .environment(\.colorScheme, theme.isLight ? .light : .dark)
            .tint(theme.ink.color)
            .foregroundStyle(theme.text)
    }
}

extension Tone: ShapeStyle {
    var color: Color { Color(.sRGB, red: Double(red) / 255, green: Double(green) / 255, blue: Double(blue) / 255, opacity: opacity) }

    func resolve(in environment: EnvironmentValues) -> Color.Resolved { color.resolve(in: environment) }
}

extension Theme.Fade {
    var gradient: LinearGradient { stops.gradient(across: across) }
}

extension [Theme.Stop] {
    func gradient(across: Bool = false) -> LinearGradient {
        LinearGradient(stops: map { Gradient.Stop(color: $0.tone.color, location: $0.at) },
                       startPoint: across ? .leading : .top, endPoint: across ? .trailing : .bottom)
    }
}

extension AnyTransition {
    /// Comes and goes softly by itself, also where nothing around it may move along.
    static var fade: AnyTransition { .opacity.animation(Motion.fade) }
}

/// Motion is short, and only of place, size and opacity. Give it to `withAnimation` or `.animation` through `Motion.quick(reduced:)`.
/// With Reduce Motion nothing changes its place, but what only comes and goes still does so softly.
enum Motion {
    /// Where nothing but opacity or a colour changes.
    static let fade = Animation.easeOut(duration: 0.18)
    static func quick(reduced: Bool) -> Animation? { reduced ? nil : .easeOut(duration: 0.18) }
    static func page(reduced: Bool) -> Animation? { reduced ? nil : .easeOut(duration: 0.26) }
    /// The mark in a bar, on its way to the place that was chosen.
    static func bar(reduced: Bool) -> Animation? { reduced ? nil : .spring(duration: 0.3, bounce: 0.18) }
}
