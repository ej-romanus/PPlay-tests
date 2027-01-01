import CoreText
import SwiftUI

/// A poster with its place in the list, in large outlines half behind it.
struct RankedPoster: View {
    let number: Int
    let poster: Poster
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let size = measures.rankedPoster, numeral = Self.numeral(number), width = (size.width * (1 + numeral.seen)).rounded()
        PosterView(title: TitleRef(poster), size: size, isNew: Newness.isNew(poster.day))
            .frame(width: width, alignment: .trailing)
            .background(alignment: .topLeading) {
                OutlinedNumeral(number: number, theme: theme)
                    .frame(width: size.width * numeral.width, height: size.height - 4)
                    .padding(.vertical, 2)
            }
            .accessibilityElement()
            .accessibilityLabel(tr("Number \(number), \(poster.name)"))
    }

    /// The widest that a number gets, and how much of that is beside the poster, both in widths of the poster. One digit can go far behind it,
    /// but of 10 the second one would be gone.
    static func numeral(_ number: Int) -> (width: Double, seen: Double) { number < 10 ? (1.25, 0.64) : (1.1, 0.95) }
}

/// Some digits are made of parts that lie over each other. The lines that they have inside of the digit go under its filling.
struct OutlinedNumeral: View {
    let number: Int
    let theme: Theme

    var body: some View {
        Numeral(number: number, family: theme.lettering.family)
            .stroke(theme.muted.opacity(0.8), style: StrokeStyle(lineWidth: 4, lineJoin: .round))
            .fill(theme.background)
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
            guard let shape = CTFontCreatePathForGlyph(font, glyphs[index], nil) else { continue }
            // Closer together than words are written.
            outline.addPath(shape, transform: CGAffineTransform(translationX: place - shape.boundingBoxOfPath.minX, y: 0))
            place = outline.boundingBoxOfPath.maxX + 6
        }
        let box = outline.boundingBoxOfPath
        guard box.width > 0, box.height > 0 else { return Path() }
        // A little narrower than the font has it, and both digits of 10 have to fit.
        let high = area.height / box.height, wide = min(high * 0.84, (area.width - 2) / box.width)
        // Fonts count upwards from the line, the screen downwards.
        return Path(outline).applying(CGAffineTransform(a: wide, b: 0, c: 0, d: -high, tx: area.minX + 2 - box.minX * wide, ty: area.maxY + box.minY * high))
    }
}
