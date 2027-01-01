import SwiftUI

/// A film or episode the viewer is in the middle of. The arrow goes on with it, and everything around the arrow opens its page.
struct KeptCard: View {
    let kept: HomeKept
    /// An add-on has sources.
    let canPlay: Bool
    /// Off without a connection, when it isn't on the device either.
    var isHere = true

    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        ZStack(alignment: .top) {
            card
            if canPlay, isHere {
                // VoiceOver has it among the card's actions.
                Button { play() } label: { PlayBadge() }
                    .buttonStyle(.press)
                    .frame(width: measures.still.width, height: measures.still.height)
                    .accessibilityHidden(true)
            }
        }
        .titleMenu(poster, begun: begun, showsMore: false, corner: theme.stillCorner)
    }

    private var card: some View {
        TitleCard(title: kept.next, isStill: true, art: { art }) {
            VStack(alignment: .leading, spacing: 7) {
                art.opacity(isHere ? 1 : 0.5).tellsPlace()
                KeptLine(id: "home/\(kept.id)/\(kept.title.video ?? "")", part: kept.hasStarted ? kept.title.progress : nil)
                VStack(alignment: .leading, spacing: 2) {
                    Text(kept.title.name).lettering(15, .semibold).foregroundStyle(theme.text)
                    if let detail = kept.detail { Text(detail).lettering(13).foregroundStyle(theme.muted) }
                }
                .lineLimit(textSize.isAccessibilitySize ? 2 : 1)
                .multilineTextAlignment(.leading)
                // The next card's words begin right after the picture.
                .padding(.trailing, 10)
            }
            .frame(width: measures.still.width, alignment: .leading)
        }
        .accessibilityLabel(isHere ? kept.spoken : "\(kept.spoken), \(tr("not on this device"))")
        .speaksMenu(of: poster, begun: begun)
    }

    /// The arrow is in the middle, and the name below.
    @ViewBuilder private var art: some View {
        if let still = kept.still {
            EpisodePicture(wanted: still, title: kept.next, size: measures.still, shape: .still, writesName: false)
        } else {
            TitlePicture(title: kept.next, kind: .wide, size: measures.still, shape: .still, writesName: false, isDecided: !kept.isDeciding)
        }
    }

    private var poster: Poster { Poster(kept.title) }

    private var begun: BegunTitle {
        BegunTitle(play: canPlay && isHere ? (kept.playLabel, kept.spokenPlay, { play() }) : nil,
                   restart: canPlay && isHere && kept.hasStarted ? { play(fromStart: true) } : nil) { Keeping.shared.unlist(Listed(TitleRef(kept.title), shape: kept.title.shape), with: core) }
    }

    private func play(fromStart: Bool = false) { stage.play(kept.next, about: kept.film, fromStart: fromStart, with: core) }
}

/// How far someone is, under the picture. One that wasn't started keeps the room, so that all names stand on one line.
private struct KeptLine: View {
    let id: String
    let part: Double?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 1.5)
        ZStack(alignment: .leading) {
            if let part {
                shape.fill(theme.faint(0.22))
                MovingLine(id: id, part: part) { FilledPart(part: $0, width: measures.still.width, tone: theme.progress) }
            }
        }
        .frame(height: 3)
        .accessibilityHidden(true)
    }
}

/// In the middle of a picture of fixed size, so it doesn't grow with the text. Nothing stands around it. A soft shade behind it and
/// a thin dark rim keep it in sight on bright pictures. The shade is a finished picture from scripts/play-shade.sh, so nothing is
/// blurred while a row moves.
struct PlayBadge: View {
    var body: some View {
        ZStack {
            Image("icon-play-shade")
            play(43).foregroundStyle(Tone.black.opacity(0.4))
            play(38).foregroundStyle(Tone.white)
        }
        // More room for a finger than one sees.
        .frame(width: 76, height: 76)
    }

    private func play(_ size: Double) -> some View { Image("icon-play").resizable().scaledToFit().frame(width: size, height: size) }
}
