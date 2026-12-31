import SwiftUI

/// What went wrong with a film, in place of its picture, and the buttons that help.
struct FilmNotice<Buttons: View>: View {
    let about: FilmAbout
    let title: String
    let text: String
    let onClose: () -> Void
    @ViewBuilder let buttons: Buttons

    var body: some View {
        FilmBackdrop(about: about, onClose: onClose) {
            Text(title).lettering(26, .bold).accessibilityAddTraits(.isHeader)
            Text(text).lettering(16).lineSpacing(2.4).foregroundStyle(Tone.filmMuted).frame(maxWidth: 420)
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) { buttons }
                VStack(spacing: 10) { buttons }
            }
            .padding(.top, 10)
        }
    }
}

/// The film can't be played, or no longer.
struct FilmFailure: View {
    let model: PlayerModel
    let about: FilmAbout
    let reason: String
    /// It had played before.
    let hasShown: Bool
    let onOtherSource: (() -> Void)?
    let onClose: () -> Void

    var body: some View {
        // Another one wouldn't come in either.
        let waits = model.waitsForInternet || reason == PlaybackFailure.offline, onOtherSource = waits ? nil : onOtherSource, hasMore = onOtherSource != nil
        FilmNotice(about: about, title: reason == PlaybackFailure.offline ? tr("You’re offline") : waits ? tr("Nothing is coming in") : PlayerWords.failure(hasShown: hasShown, hasMore: hasMore),
                   text: PlayerWords.failure(reason, at: model.time, hasMore: hasMore), onClose: onClose) {
            if let onOtherSource {
                Button("Try another source", action: onOtherSource).buttonStyle(.theme(.heroMain, height: 50, padding: 22))
            }
            Button("Try again") { model.retry() }.buttonStyle(.theme(hasMore ? .film : .heroMain, height: 50))
            if model.serverIsUnknown { Button("Play anyway") { model.playFromUnknownServer() }.buttonStyle(.theme(.film, height: 50)) }
            Button("Close", action: onClose).buttonStyle(.theme(.film, height: 50))
        }
    }
}
