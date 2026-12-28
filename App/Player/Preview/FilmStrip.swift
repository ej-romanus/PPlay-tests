import SwiftUI

/// What is before and after the place under the finger, with the chapter it is in.
struct FilmStrip: View {
    let previews: Previews
    let chapters: [Chapter]
    let layout: PlayerLayout
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        if let scrub = previews.scrub, scrub.isFine, !previews.isOff {
            VStack(spacing: layout.isBig ? 16 : 11) {
                chapter(at: scrub.to)
                HStack(spacing: layout.isBig ? 12 : 8) {
                    ForEach(places(scrub), id: \.self) { picture(of: $0, isMiddle: $0 == Int(scrub.to.rounded()), in: scrub) }
                }
                .animation(Motion.quick(reduced: reducesMotion), value: scrub.to)
            }
            .frame(width: layout.size.width)
            .padding(.bottom, layout.dockTop + (layout.isBig ? 60 : 12))
            .frame(maxHeight: .infinity, alignment: .bottom)
            .sensoryFeedback(.selection, trigger: scrub.to)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }

    /// Also those before the start and after the end, which leave their place empty.
    private func places(_ scrub: Scrub) -> [Int] { (-scrub.reach...scrub.reach).map { Int((scrub.to + Double($0) * scrub.step).rounded()) } }

    @ViewBuilder private func chapter(at time: TimeInterval) -> some View {
        if let place = chapters.lastIndex(where: { $0.start <= time }) {
            HStack(spacing: 10) {
                if !chapters[place].title.isEmpty { Text(chapters[place].title).lettering(layout.isBig ? 17 : 15, .bold) }
                Text(tr("Chapter \(place + 1) of \(chapters.count)")).lettering(layout.isBig ? 17 : 15, .medium).layoutPriority(1)
            }
            .lineLimit(1)
            .foregroundStyle(.white)
            .padding(.horizontal, 16).padding(.vertical, 7)
            .background(.black.opacity(0.7), in: .rect(cornerRadius: 18))
            .padding(.horizontal, layout.side)
        }
    }

    private func picture(of place: Int, isMiddle: Bool, in scrub: Scrub) -> some View {
        let width: Double = isMiddle ? (layout.isBig ? 268 : 212) : layout.isBig ? 150 : 124
        let isThere = place >= 0 && Double(place) <= scrub.duration
        return PreviewPicture(picture: previews.pictures[place], width: width, border: isMiddle ? 2.5 : 0)
            .overlay(alignment: .bottom) {
                Text(Clock.text(TimeInterval(place))).lettering(isMiddle ? 16 : 13, .bold).monospacedDigit()
                    .foregroundStyle(.white)
                    .padding(.horizontal, 8).padding(.vertical, 2)
                    .background(.black.opacity(0.76), in: .rect(cornerRadius: theme.smallCorner))
                    .padding(.bottom, isMiddle ? 9 : 6)
            }
            .opacity(isThere ? 1 : 0)
    }
}

/// One small picture. It is dark until there is one.
struct PreviewPicture: View {
    let picture: CGImage?
    let width: Double
    let border: Double
    @Environment(\.theme) private var theme

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: theme.stillCorner)
        Color.black.opacity(0.7)
            .overlay { if let picture { Image(decorative: picture, scale: 1).resizable().scaledToFill() } }
            .frame(width: width, height: (width * 9 / 16).rounded())
            .clipShape(shape)
            .overlay { if border > 0 { shape.strokeBorder(.white, lineWidth: border) } }
    }
}
