import SwiftUI

/// What is drawn for a title that has no picture anywhere. Each title keeps colours of its own.
struct Drawing: Equatable {
    var name: String
    var isSeries: Bool
    /// Off where the name stands over the picture or beside it.
    var writesName = true
    /// Of the episode it stands in for, in place of the name.
    var number: String?

    init(_ title: TitleRef, writesName: Bool = true, number: String? = nil) {
        (name, isSeries, self.writesName, self.number) = (title.name, title.isSeries, writesName && number == nil, number)
    }

    /// From 0 to 1. Swift's own hashes are others at each launch.
    var hue: Double {
        let sum = name.lowercased().utf8.reduce(UInt32(2_166_136_261)) { ($0 ^ UInt32($1)) &* 16_777_619 }
        return Double(sum % 360) / 360
    }

    /// From the upper left to the lower right, dark enough for white words.
    var tones: [Tone] {
        [Tint.tone(hue: hue, strength: 0.5, brightness: 0.1), Tint.tone(hue: (hue + 0.09).truncatingRemainder(dividingBy: 1), strength: 0.55, brightness: 0.014)]
    }
}

/// A drawn picture of a title: its colours, a large film or television half out of sight, and its name or the number of an episode.
struct DrawnArt: View {
    let drawing: Drawing
    let size: CGSize

    var body: some View {
        let isUpright = size.height > size.width, margin = (min(size.width, size.height) * 0.09).rounded()
        ZStack(alignment: .bottomLeading) {
            LinearGradient(colors: drawing.tones.map(\.color), startPoint: .topLeading, endPoint: .bottomTrailing)
            sign
            if drawing.writesName {
                BigTitle(text: drawing.name, size: lettering, width: size.width * (isUpright ? 1 : 0.8) - 2 * margin)
                    .foregroundStyle(.white)
                    .padding(.horizontal, margin)
                    // Clear of the line that says how far someone is.
                    .padding(.bottom, margin + 8)
            }
            if let number = drawing.number { EpisodeNumber(number: number, size: size) }
        }
        .frame(width: size.width, height: size.height)
        // It is a picture, so its words don't grow with the text.
        .dynamicTypeSize(.large)
    }

    private var sign: some View {
        let side = max(size.width, size.height) * 0.66
        return Image("icon-\((drawing.isSeries ? Icon.tv : .film).rawValue)").resizable().scaledToFit()
            .foregroundStyle(.white.opacity(0.09))
            .frame(width: side, height: side)
            .rotationEffect(.degrees(-12))
            .position(x: size.width * 0.8, y: size.height * 0.26)
    }

    /// Long names are smaller, so that all of them fits.
    private var lettering: Double {
        let usual = min(size.width * 0.19, size.height * 0.24)
        return drawing.name.count > 36 ? usual * 0.7 : drawing.name.count > 20 ? usual * 0.85 : usual
    }
}

/// An episode's number on a picture that isn't its own.
struct EpisodeNumber: View {
    let number: String
    let size: CGSize

    var body: some View {
        Text(number).titleLettering(size.width > 150 ? 60 : 34).lineLimit(1).minimumScaleFactor(0.5).padding(8)
            .foregroundStyle(.white)
            .frame(width: size.width, height: size.height)
    }
}
