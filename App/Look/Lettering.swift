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
    let size: Double
    let weight: Lettering.Weight

    func body(content: Content) -> some View { content.font(theme.font(size, wanted == .bold ? weight.bolder : weight)) }
}

private struct Titled: ViewModifier {
    @Environment(\.theme) private var theme
    let size: Double

    func body(content: Content) -> some View {
        content
            .font(theme.titleFont(size))
            .tracking(size * theme.lettering.scale * theme.lettering.tracking)
            .textCase(theme.lettering.capitals ? .uppercase : nil)
    }
}

extension View {
    /// The theme's text in this size, which grows with the size the viewer set. One line is 1.3 times as high.
    func lettering(_ size: Double, _ weight: Lettering.Weight = .regular) -> some View { modifier(Lettered(size: size, weight: weight)) }

    /// The theme's big lettering, for the name of a page, a title or a quality.
    func titleLettering(_ size: Double) -> some View { modifier(Titled(size: size)) }
}

/// The name of a film or series, as large as two lines allow.
struct BigTitle: View {
    let text: String
    let size: Double
    /// The room it has.
    let width: Double
    var isCentred = false
    @Environment(\.theme) private var theme

    var body: some View {
        let fit = Self.fit(text, size, width, theme.lettering)
        Text(Self.broken(text, after: fit.firstLine))
            .titleLettering(size * fit.size)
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

    private static func fit(_ text: String, _ size: Double, _ width: Double, _ lettering: Theme.Lettering) -> TitleFit {
        let font = CTFontCreateWithName("\(lettering.family)-Title" as CFString, size * lettering.scale, nil)
        let look: [NSAttributedString.Key: Any] = [.init(kCTFontAttributeName as String): font,
                                                  .init(kCTKernAttributeName as String): size * lettering.scale * lettering.tracking]
        func measure(_ text: String) -> Double {
            CTLineGetTypographicBounds(CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: look)), nil, nil, nil)
        }
        let text = lettering.capitals ? text.uppercased() : text
        return TitleFit(words: text.split(separator: " ").map { measure(String($0)) }, space: measure(" "), width: width)
    }
}
