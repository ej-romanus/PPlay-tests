import SwiftUI

/// A film or episode the viewer is in the middle of. The arrow goes on with it, and everything around the arrow opens its page.
struct KeptCard: View {
    let kept: HomeKept
    let canPlay: Bool

    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        ZStack(alignment: .top) {
            card
            if canPlay {
                // VoiceOver has it among the card's actions.
                Button(action: play) { PlayBadge() }
                    .buttonStyle(.press)
                    .frame(width: measures.still.width, height: measures.still.height)
                    .accessibilityHidden(true)
            }
        }
        .contextMenu { actions }
    }

    private var card: some View {
        TitleCard(title: kept.next, isStill: true, art: { art }) {
            VStack(alignment: .leading, spacing: 7) {
                art.tellsPlace()
                KeptLine(id: "home/\(kept.id)/\(kept.title.video ?? "")", part: kept.hasStarted ? kept.title.progress : nil)
                VStack(alignment: .leading, spacing: 2) {
                    Text(kept.title.name).lettering(15, .semibold).foregroundStyle(theme.text)
                    if let detail = kept.detail { Text(detail).lettering(13).foregroundStyle(theme.muted) }
                }
                .lineLimit(textSize.isAccessibilitySize ? 2 : 1)
                .multilineTextAlignment(.leading)
            }
            .frame(width: measures.still.width, alignment: .leading)
        }
        .accessibilityLabel(kept.spoken)
        .accessibilityActions { actions }
    }

    /// The arrow is in the middle, and the name below.
    @ViewBuilder private var art: some View {
        if let still = kept.still {
            EpisodePicture(wanted: still, title: kept.next, size: measures.still, shape: .still, writesName: false)
        } else {
            TitlePicture(title: kept.next, kind: .wide, size: measures.still, shape: .still, writesName: false, isDecided: !kept.isDeciding)
        }
    }

    @ViewBuilder private var actions: some View {
        if canPlay { Button("Play", action: play) }
        Button("About") { openTitle(kept.next) }
        Button("Forget my place") { Keeping.shared.forget(listed, with: core) }
        Button("Remove from library", role: .destructive) { Keeping.shared.remove(listed, with: core) }
    }

    private var listed: Listed { Listed(TitleRef(kept.title), shape: kept.title.shape) }

    private func play() { stage.play(kept.next, about: kept.film, with: core) }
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

/// In the middle of a picture of fixed size, so it doesn't grow with the text. Nothing stands around it. The dark one behind it
/// is a thin rim that keeps it in sight on bright pictures, and costs less than a shadow.
struct PlayBadge: View {
    var body: some View {
        ZStack {
            play(43).foregroundStyle(Tone.black.opacity(0.4))
            play(38).foregroundStyle(Tone.white)
        }
        // More room for a finger than one sees.
        .frame(width: 76, height: 76)
    }

    private func play(_ size: Double) -> some View { Image("icon-play").resizable().scaledToFit().frame(width: size, height: size) }
}
