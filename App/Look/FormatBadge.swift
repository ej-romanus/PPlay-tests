import SwiftUI

/// A format of picture or sound as its makers show it: with its own mark, such as Dolby's, or its name in a fine line where it
/// has none. Where nothing is lost it says so, instead of how it is stored.
struct FormatBadge: Equatable {
    enum Shape: Equatable {
        /// A picture among the icons, before the text.
        case mark(String)
        case line, plain
    }

    /// Its full name, "Dolby Vision" or "DTS-HD Master Audio, 5.1, lossless". For VoiceOver, and for a pointer that stands on it.
    var words: String
    var shape: Shape
    /// What stands beside the mark, "Vision".
    var text: String

    init(words: String, shape: Shape, text: String) { (self.words, self.shape, self.text) = (words, shape, text) }

    /// - Parameter words: as `SourceFacts.tags` and `FilmLabels` have them.
    init(_ words: String) {
        self.words = switch words {
        case "Remux": tr("Lossless, Blu-ray remux")
        case "Full disc": tr("Lossless, Blu-ray full disc")
        case "DVD remux": tr("Lossless, DVD remux")
        case "Blu-ray", "DVD": tr("\(words) encode")
        case "WEB-DL": tr("WEB-DL, as the service streams it")
        case "WEBRip": tr("WEBRip, recorded from a stream")
        case "TV": tr("TV recording")
        case "Re-encode": tr("Re-encode, compressed twice")
        case "HDR": tr("HDR, high dynamic range")
        case "HEVC": "HEVC, H.265"
        case "H.264": "H.264, AVC"
        default: tr(known: words)
        }
        (shape, text) = switch words {
        case "Dolby Vision": (.mark("mark-dolby"), "Vision")
        case "Blu-ray": (.mark("mark-bluray"), tr("Encode"))
        case "Remux", "Full disc": (.mark("mark-bluray"), tr("Lossless"))
        case "DVD": (.mark("mark-dvd"), tr("Encode"))
        case "DVD remux": (.mark("mark-dvd"), tr("Lossless"))
        case "HDR", "HDR10", "HDR10+", "H.264", "HEVC", "VVC", "AV1", "VP9", "VC-1", "MPEG-2", "XviD", "DivX": (.line, words)
        default: (.plain, tr(known: words))
        }
    }

    init(_ sound: SoundFormat) {
        let full = sound.words.replacingOccurrences(of: "DTS-HD MA", with: "DTS-HD Master Audio")
            .replacingOccurrences(of: "DTS-HD HRA", with: "DTS-HD High Resolution Audio")
        words = [full, sound.isLossless ? tr("lossless") : ""].filter { !$0.isEmpty }.joined(separator: ", ")
        let name: String
        switch (sound.height, sound.codec) {
        case (.dtsX, _): (shape, name) = (.mark("mark-dtsx"), "")
        case (.atmos, _): (shape, name) = (.mark("mark-dolby"), "Atmos")
        case (nil, .trueHD): (shape, name) = (.mark("mark-dolby"), "")
        case (nil, .dolbyDigitalPlus): (shape, name) = (.mark("mark-dolby"), "Digital Plus")
        case (nil, .dolbyDigital): (shape, name) = (.mark("mark-dolby"), "Digital")
        case (nil, .dolbyAC4): (shape, name) = (.mark("mark-dolby"), "AC-4")
        case (nil, .dtsHDMA): (shape, name) = (.mark("mark-dts"), "")
        case (nil, .dtsHDHRA): (shape, name) = (.mark("mark-dts"), "HD HRA")
        case (nil, .dts): (shape, name) = (.mark("mark-dts"), "")
        case (nil, let codec?): (shape, name) = codec.isLossless ? (.plain, sound.shape.isEmpty ? tr("sound") : "") : (.line, codec.name)
        case (nil, nil): (shape, name) = (.plain, "")
        }
        text = [sound.isLossless ? tr("Lossless") : "", name, sound.shape].filter { !$0.isEmpty }.joined(separator: " ")
    }

    /// Where there is little room: "Atmos" or "5.1" beside the mark, without the codec's name.
    init(short sound: SoundFormat) {
        let long = FormatBadge(sound)
        self.init(words: long.words, shape: long.shape, text: sound.height == .atmos ? "Atmos" : sound.shape)
    }

    /// For over the film, where small words stand in no box.
    var withoutLine: FormatBadge { shape == .line ? FormatBadge(words: words, shape: .plain, text: text) : self }
}

/// As high as the text beside it, and in its colour.
struct FormatBadgeView: View {
    let badge: FormatBadge
    @ScaledMetric private var scaled: Double
    @Environment(\.letters) private var letters

    init(_ badge: FormatBadge, size: Double = 16) {
        self.badge = badge
        _scaled = ScaledMetric(wrappedValue: size, relativeTo: .body)
        plainSize = size
    }

    private let plainSize: Double
    /// As large as its words.
    private var size: Double { scaled * letters }

    var body: some View {
        Group {
            switch badge.shape {
            case .mark(let mark):
                HStack(spacing: size * 0.35) {
                    Image(mark).resizable().scaledToFit().frame(height: size * Self.height(of: mark))
                    if !badge.text.isEmpty { Text(badge.text).lettering(plainSize, .semibold) }
                }
            case .line:
                Text(badge.text).lettering(plainSize * 0.8, .bold)
                    .padding(.horizontal, size * 0.3)
                    .overlay { RoundedRectangle(cornerRadius: size * 0.24).strokeBorder(lineWidth: 1.2).opacity(0.55) }
            case .plain: Text(badge.text).lettering(plainSize, .semibold)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(badge.words)
        .named(badge.words)
    }

    /// So that all of them look equally large beside each other.
    private static func height(of mark: String) -> Double {
        switch mark {
        case "mark-dolby": 0.72
        case "mark-dtsx": 0.7
        case "mark-dvd": 1
        default: 0.86
        }
    }
}

/// Things beside each other, on as many lines as they need.
struct Wrap: Layout {
    var gap = 12.0
    var lineGap = 5.0

    private func lines(_ subviews: Subviews, within width: Double) -> [(items: [(at: Int, x: Double, size: CGSize)], height: Double)] {
        var lines: [(items: [(at: Int, x: Double, size: CGSize)], height: Double)] = [], x = 0.0
        for (at, view) in subviews.enumerated() {
            let size = view.sizeThatFits(ProposedViewSize(width: width.isFinite ? width : nil, height: nil))
            // A width that was rounded down to whole pixels still holds what it was made for.
            if lines.isEmpty || x > 0 && x + size.width > width + 1 { lines.append(([], 0)); x = 0 }
            lines[lines.count - 1].items.append((at, x, size))
            lines[lines.count - 1].height = max(lines[lines.count - 1].height, size.height)
            x += size.width + gap
        }
        return lines
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let lines = lines(subviews, within: proposal.width ?? .infinity)
        let width = lines.map { $0.items.last.map { $0.x + $0.size.width } ?? 0 }.max() ?? 0
        // Whole, so that a sum with other widths comes out the same again and this still fits.
        return CGSize(width: width.rounded(.up), height: lines.map(\.height).reduce(0, +) + Double(max(0, lines.count - 1)) * lineGap)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for line in lines(subviews, within: bounds.width) {
            for item in line.items {
                // A hair more than it asked for, or words beside a mark can lose their last letters to the last digit of a sum.
                subviews[item.at].place(at: CGPoint(x: bounds.minX + item.x, y: y + line.height / 2), anchor: .leading,
                                        proposal: ProposedViewSize(width: item.size.width + 0.01, height: item.size.height))
            }
            y += line.height + lineGap
        }
    }
}
