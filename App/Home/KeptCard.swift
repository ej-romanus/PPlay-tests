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
            VStack(alignment: .leading, spacing: 9) {
                picture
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
        art
            .overlay(alignment: .bottom) {
                // It has the picture's own corners, so nothing has to be cut while it scrolls.
                UnevenRoundedRectangle(bottomLeadingRadius: theme.stillCorner, bottomTrailingRadius: theme.stillCorner)
                    .fill([Theme.Stop(tone: .black.opacity(0), at: 0), Theme.Stop(tone: .black.opacity(0.66), at: 1)].gradient())
                    .frame(height: 64)
            }
            .overlay(alignment: .bottom) { if kept.hasStarted { ProgressLine(part: kept.title.progress) } }
            .overlay(alignment: .bottomLeading) {
                if canPlay {
                    PlayBadge().padding(.leading, 10).padding(.bottom, 23)
                }
            }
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

/// It stands on a picture of fixed size, so it doesn't grow with the text.
private struct PlayBadge: View {
    @Environment(\.theme) private var theme

    var body: some View {
        Image("icon-play").resizable().scaledToFit()
            .frame(width: 16, height: 16)
            .foregroundStyle(Tone.white)
            .frame(width: 32, height: 32)
            .background(Tone.black.opacity(0.66), in: RoundedRectangle(cornerRadius: min(theme.corner, 16)))
            .accessibilityHidden(true)
    }
}
