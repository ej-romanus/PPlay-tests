import Accessibility
import SwiftUI

/// The film is over, and what comes next waits for a touch: the next episode, or a film of the queue, over the series' artwork, or first the question
/// whether anyone is still there.
struct EndPage: View {
    let companion: Companion
    let layout: PlayerLayout
    /// Plays the same episode once more.
    let again: () -> Void
    let onStop: () -> Void
    @State private var isHere = false

    var body: some View {
        let showing = companion.showing, lead = layout.isBig && !layout.isTall ? 90.0 : layout.side + 6, width = min(620, layout.size.width - 2 * lead)
        ZStack {
            // It comes up through the last picture, as the page after a film does.
            EndBackdrop(showing: showing, layout: layout).opacity(isHere ? 1 : 0).animation(.easeOut(duration: 0.4), value: isHere)
            VStack(alignment: .leading, spacing: 0) {
                if let showing, let episode = showing.next?.covered() { words(showing, episode, width) }
                buttons.padding(.top, layout.isBig ? 26 : 18).comesUp(4, isHere)
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(width: width, alignment: .leading)
            .padding(.leading, lead)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .foregroundStyle(.white)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .overlay(alignment: .topTrailing) {
            FilmButton(tr("Close"), .close, layout, action: onStop).foregroundStyle(.white).padding(.trailing, layout.side - 6).padding(.top, layout.top)
        }
        // A finger beside the buttons doesn't bring up the controls.
        .contentShape(Rectangle())
        .onTapGesture {}
        .accessibilityElement(children: .contain)
        .onAppear {
            isHere = true
            AccessibilityNotification.Announcement(label).post()
        }
    }

    private var label: String {
        guard !companion.isAsking else { return tr("Still watching?") }
        guard let showing = companion.showing else { return tr("Next episode") }
        return showing.lacksNext ? tr("No source yet") : showing.nextName
    }

    @ViewBuilder private func words(_ showing: Showing, _ episode: Episode, _ width: Double) -> some View {
        Text(label).lettering(16, .medium).foregroundStyle(Tone.filmMuted).comesUp(0, isHere)
        // The next season can be a title of its own.
        let film = showing.film(of: episode), other = film?.name ?? showing.series(of: episode)
        TitleName(name: other ?? showing.about.title, logo: other == nil ? showing.details?.logo : nil, size: layout.isBig ? 62 : 40, width: width)
            .padding(.top, 12)
            .padding(.bottom, layout.isBig ? 20 : 12)
            .comesUp(1, isHere)
        if film == nil {
            let finale = other == nil ? showing.details.flatMap { TitleWords.finale(episode, in: $0) } : nil
            Text([PlayerWords.spelled(episode.label), finale].compactMap { $0 }.joined(separator: ", "))
                .lettering(layout.isBig ? 19 : 17, .bold).lineLimit(2)
                .comesUp(2, isHere)
        }
        if let story = episode.story {
            Text(story).lettering(16).lineSpacing(2.5).foregroundStyle(Tone.filmMuted).lineLimit(layout.panel == .wide ? 2 : 4).padding(.top, 9)
                .comesUp(3, isHere)
        }
    }

    private var buttons: some View {
        let parts = layout.isCompact ? AnyLayout(VStackLayout(spacing: 10)) : AnyLayout(HStackLayout(spacing: 10))
        return parts {
            Button(action: companion.playNext) { Caption(companion.isAsking ? tr("Keep watching") : companion.showing?.goesToFilm == true ? tr("Play next film") : tr("Play next episode"), .play, size: 20) }
                .buttonStyle(.theme(.heroMain, height: 50, fills: layout.isCompact, padding: 22))
            Button(action: again) { Caption(tr("Watch again"), .refresh, size: 20) }
                .buttonStyle(.theme(.film, height: 50, fills: layout.isCompact, padding: 22))
        }
    }
}
