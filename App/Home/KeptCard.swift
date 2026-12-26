import SwiftUI

/// A film or episode the viewer is in the middle of. A tap goes on with it.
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
        Button(action: goOn) {
            VStack(alignment: .leading, spacing: 7) {
                picture
                KeptLine(part: kept.hasStarted ? kept.title.progress : nil)
                VStack(alignment: .leading, spacing: 2) {
                    Text(kept.title.name).lettering(15, .semibold).foregroundStyle(theme.text)
                    if let detail = kept.detail { Text(detail).lettering(13).foregroundStyle(theme.muted) }
                }
                .lineLimit(textSize.isAccessibilitySize ? 2 : 1)
                .multilineTextAlignment(.leading)
            }
            .frame(width: measures.still.width, alignment: .leading)
        }
        .buttonStyle(.lift)
        .contextMenu { actions }
        .accessibilityLabel(kept.spoken)
        .accessibilityActions { actions }
    }

    private var picture: some View {
        art.overlay { if canPlay { PlayBadge() } }
    }

    @ViewBuilder private var art: some View {
        if let still = kept.still {
            EpisodePicture(wanted: still, backdrop: kept.picture, size: measures.still, shape: .still, name: kept.title.name)
        } else {
            Artwork(address: kept.picture, size: measures.still, shape: .still, name: kept.isDeciding ? nil : kept.title.name)
        }
    }

    @ViewBuilder private var actions: some View {
        if canPlay { Button("Play", action: play) }
        Button("About") { openTitle(kept.next) }
        Button("Forget my place") { core.send(.forgetProgress(id: kept.id)) }
        Button("Remove from library", role: .destructive) { core.send(.removeFromLibrary(id: kept.id)) }
    }

    /// Without an add-on that has sources, its page is all there is.
    private func goOn() { if canPlay { play() } else { openTitle(kept.next) } }

    private func play() { stage.play(kept.next, about: kept.film, with: core) }
}

/// How far someone is, under the picture. One that wasn't started keeps the room, so that all names stand on one line.
private struct KeptLine: View {
    let part: Double?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 1.5)
        ZStack(alignment: .leading) {
            if let part {
                shape.fill(theme.text.opacity(0.22))
                shape.fill(theme.progress).frame(width: max(5, measures.still.width * min(1, part)))
            }
        }
        .frame(height: 3)
        .accessibilityHidden(true)
    }
}

/// In the middle of a picture of fixed size, so it doesn't grow with the text. Nothing stands around it. The dark one behind it
/// is a thin rim that keeps it in sight on bright pictures, and costs less than a shadow.
private struct PlayBadge: View {
    var body: some View {
        ZStack {
            play(43).foregroundStyle(Tone.black.opacity(0.4))
            play(38).foregroundStyle(Tone.white)
        }
        .accessibilityHidden(true)
    }

    private func play(_ size: Double) -> some View { Image("icon-play").resizable().scaledToFit().frame(width: size, height: size) }
}
