import CoreText
import SwiftUI

/// The fonts in App/Look/Fonts, which scripts/fonts.py makes. Their line heights are the design's.
@MainActor
enum Lettering {
    private static var loaded: Set<Theme.Name> = []

    /// Makes a theme's fonts known to the system. Only the chosen theme's are, because every font costs a little at launch.
    static func load(_ name: Theme.Name) {
        guard loaded.insert(name).inserted else { return }
        let family = Theme(name).lettering.family
        for style in ["Title"] + Weight.allCases.map(\.rawValue) {
            guard let file = Bundle.main.url(forResource: "\(family)-\(style)", withExtension: "ttf") else { continue }
            CTFontManagerRegisterFontsForURL(file as CFURL, .process, nil)
        }
    }

    enum Weight: String, CaseIterable, Sendable {
        case regular = "Regular", medium = "Medium", semibold = "SemiBold", bold = "Bold"

        /// For someone who has bold text on in the device's settings. The system does this only with its own font.
        var bolder: Weight { self == .regular ? .semibold : .bold }
    }

    /// The system's own heavy letters, for a title that a theme's title font has no letters for, such as a Japanese one. It would get
    /// them anyway, but in a size and with a line height made for the theme's font. `nil` where that font has them all.
    static func substitute(for text: String, _ size: Double, _ theme: Theme) -> CTFont? {
        if covers(text, theme.lettering.family) { return nil }
        // Cinema's titles are wide, and of these the system has wide letters too.
        let isWide = theme.name == .cinema && text.unicodeScalars.contains { (0x400...0x52F).contains($0.value) }
        #if os(iOS)
        return UIFont.systemFont(ofSize: size, weight: .heavy, width: isWide ? .expanded : .standard) as CTFont
        #else
        return NSFont.systemFont(ofSize: size, weight: .heavy, width: isWide ? .expanded : .standard) as CTFont
        #endif
    }

    private static var covered: [String: [String: Bool]] = [:]

    /// Whether a theme's title font has every letter of a text.
    static func covers(_ text: String, _ family: String) -> Bool {
        if let known = covered[family]?[text] { return known }
        let letters = Array(text.precomposedStringWithCanonicalMapping.filter(\.isLetter).utf16)
        var glyphs = [CGGlyph](repeating: 0, count: letters.count)
        let covers = letters.isEmpty || CTFontGetGlyphsForCharacters(CTFontCreateWithName("\(family)-Title" as CFString, 20, nil), letters, &glyphs, letters.count)
        covered[family, default: [:]][text] = covers
        return covers
    }
}

extension Theme {
    /// Text that grows with the size the viewer set for all apps.
    func font(_ size: Double, _ weight: PPlay.Lettering.Weight = .regular) -> Font {
        .custom("\(lettering.family)-\(weight.rawValue)", size: size, relativeTo: size < 13.5 ? .footnote : size < 15.5 ? .subheadline : size < 18 ? .body : .title3)
    }

    /// Text in a place that can't grow, such as a number inside an icon.
    func fixedFont(_ size: Double, _ weight: PPlay.Lettering.Weight = .regular) -> Font {
        .custom("\(lettering.family)-\(weight.rawValue)", fixedSize: size)
    }

    /// The lettering of big titles. They are large already, and `BigTitle` sees to it that they fit.
    func titleFont(_ size: Double) -> Font { .custom("\(lettering.family)-Title", fixedSize: size * lettering.scale) }
}

private struct Lettered: ViewModifier {
    @Environment(\.theme) private var theme
    @Environment(\.legibilityWeight) private var wanted
    @Environment(\.letters) private var letters
    let size: Double
    let weight: Lettering.Weight

    func body(content: Content) -> some View { content.font(theme.font(size * letters, wanted == .bold ? weight.bolder : weight)) }
}

private struct Titled: ViewModifier {
    @Environment(\.theme) private var theme
    @Environment(\.letters) private var letters
    let size: Double
    let text: String?

    func body(content: Content) -> some View {
        let size = size * letters, substitute = text.flatMap { Lettering.substitute(for: $0, size, theme) }
        content
            .font(substitute.map { Font($0) } ?? theme.titleFont(size))
            .tracking(substitute == nil ? size * theme.lettering.scale * theme.lettering.tracking : 0)
            .textCase(theme.lettering.capitals ? .uppercase : nil)
    }
}

extension View {
    /// The theme's text in this size, which grows with the size the viewer set. One line is 1.3 times as high.
    func lettering(_ size: Double, _ weight: Lettering.Weight = .regular) -> some View { modifier(Lettered(size: size, weight: weight)) }

    /// The theme's big lettering, for the name of a page, a title or a quality.
    /// - Parameter text: the words, where they may be in a language that the theme's title font has no letters for.
    func titleLettering(_ size: Double, for text: String? = nil) -> some View { modifier(Titled(size: size, text: text)) }
}

/// The name of a film or series, as large as two lines allow.
struct BigTitle: View {
    let text: String
    let size: Double
    /// The room it has.
    let width: Double
    var isCentred = false
    @Environment(\.theme) private var theme
    @Environment(\.letters) private var letters

    var body: some View {
        let fit = Self.fit(text, size * letters, width, theme)
        Text(Self.broken(text, after: fit.firstLine))
            .titleLettering(size * fit.size, for: text)
            .lineSpacing(Lettering.substitute(for: text, size, theme) == nil ? size * letters * fit.size * theme.lettering.scale * theme.lettering.lineGap : 0)
            .lineLimit(3)
            .minimumScaleFactor(0.6)
            .fixedSize(horizontal: false, vertical: true)
            .multilineTextAlignment(isCentred ? .center : .leading)
            .frame(maxWidth: width, alignment: isCentred ? .center : .leading)
            .accessibilityLabel(text)
            .accessibilityAddTraits(.isHeader)
    }

    private static func broken(_ text: String, after words: Int?) -> String {
        guard let words else { return text }
        let parts = text.split(separator: " ")
        return parts.prefix(words).joined(separator: " ") + "\n" + parts.dropFirst(words).joined(separator: " ")
    }

    private static func fit(_ text: String, _ size: Double, _ width: Double, _ theme: Theme) -> TitleFit {
        let lettering = theme.lettering, substitute = Lettering.substitute(for: text, size, theme)
        let font = substitute ?? CTFontCreateWithName("\(lettering.family)-Title" as CFString, size * lettering.scale, nil)
        let look: [NSAttributedString.Key: Any] = [.init(kCTFontAttributeName as String): font,
                                                  .init(kCTKernAttributeName as String): substitute == nil ? size * lettering.scale * lettering.tracking : 0]
        func measure(_ text: String) -> Double {
            CTLineGetTypographicBounds(CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: look)), nil, nil, nil)
        }
        let text = lettering.capitals ? text.uppercased() : text
        return TitleFit(words: text.split(separator: " ").map { measure(String($0)) }, space: measure(" "), width: width)
    }
}
