import CoreText
import SwiftUI

/// A poster with its place in the list, in large outlines half behind it.
struct RankedPoster: View {
    let number: Int
    let poster: Poster
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let size = measures.rankedPoster, width = (size.width * 1.64).rounded()
        PosterView(title: TitleRef(poster), size: size, isNew: Newness.isNew(poster.day))
            .frame(width: width, alignment: .trailing)
            .background(alignment: .topLeading) {
                Numeral(number: number, family: theme.lettering.family)
                    .fill(theme.background)
                    .stroke(theme.muted.opacity(0.8), lineWidth: 2)
                    .frame(width: width * 0.76, height: size.height - 4)
                    .padding(.vertical, 2)
            }
            .accessibilityElement()
            .accessibilityLabel(tr("Number \(number), \(poster.name)"))
    }
}

/// Says over artwork that a title is among the ten that most people watch. Nothing for any other.
struct TopTenLine: View {
    let title: TitleRef
    @Environment(\.theme) private var theme

    var body: some View {
        if let rank = HomeShown.rank(of: title.id, type: title.type, in: HomeShelf.shared.rows) {
            HStack(spacing: 8) {
                VStack(spacing: -2) {
                    Text("TOP").lettering(8, .bold)
                    Text("10").lettering(13, .bold)
                }
                .foregroundStyle(theme.onAccent)
                .frame(width: 25, height: 27)
                .background(theme.accent, in: RoundedRectangle(cornerRadius: min(4, theme.corner)))
                Text(title.type == HomeKind.series.rawValue ? tr("Number \(rank) in popular series") : tr("Number \(rank) in popular films")).lettering(15, .semibold).foregroundStyle(theme.heroText)
            }
            // The badge keeps its size.
            .dynamicTypeSize(...DynamicTypeSize.xLarge)
            .accessibilityElement()
            .accessibilityLabel(title.type == HomeKind.series.rawValue ? tr("Number \(rank) in popular series") : tr("Number \(rank) in popular films"))
        }
    }
}

/// A number in the theme's big lettering, as high as its frame, from the frame's left edge on.
struct Numeral: Shape {
    let number: Int
    /// The first part of the font's name.
    let family: String

    func path(in area: CGRect) -> Path {
        let font = CTFontCreateWithName("\(family)-Title" as CFString, 200, nil), letters = Array(String(number).utf16)
        var glyphs = [CGGlyph](repeating: 0, count: letters.count)
        guard CTFontGetGlyphsForCharacters(font, letters, &glyphs, letters.count) else { return Path() }
        let outline = CGMutablePath()
        var place = 0.0
        for index in glyphs.indices {
            if let shape = CTFontCreatePathForGlyph(font, glyphs[index], nil) { outline.addPath(shape, transform: CGAffineTransform(translationX: place, y: 0)) }
            place += CTFontGetAdvancesForGlyphs(font, .horizontal, &glyphs[index], nil, 1)
        }
        let box = outline.boundingBoxOfPath
        guard box.width > 0, box.height > 0 else { return Path() }
        // A little narrower than the font has it, and both digits of 10 have to fit.
        let high = area.height / box.height, wide = min(high * 0.84, area.width / box.width)
        // Fonts count upwards from the line, the screen downwards.
        return Path(outline).applying(CGAffineTransform(a: wide, b: 0, c: 0, d: -high, tx: area.minX + 1 - box.minX * wide, ty: area.maxY + box.minY * high))
    }
}
