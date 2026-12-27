import Accessibility
import SwiftUI

/// The film is over, and what comes next waits for a touch: the next episode over the series' artwork, or first the question
/// whether anyone is still there.
struct EndPage: View {
    let companion: Companion
    let layout: PlayerLayout
    /// Plays the same episode once more.
    let again: () -> Void
    let onStop: () -> Void

    var body: some View {
        let showing = companion.showing, lead = layout.isBig && !layout.isTall ? 90.0 : layout.side + 6, width = min(620, layout.size.width - 2 * lead)
        ZStack {
            Color.black
            if let art = showing?.details?.background ?? showing?.about.art { Artwork(address: art, size: layout.size) }
            LinearGradient(stops: [.init(color: .black.opacity(0.86), location: 0), .init(color: .black.opacity(0.62), location: 0.5), .init(color: .black.opacity(0.3), location: 1)],
                           startPoint: .leading, endPoint: .trailing)
            LinearGradient(colors: [.clear, .black.opacity(0.7)], startPoint: .center, endPoint: .bottom)
            VStack(alignment: .leading, spacing: 0) {
                if let showing, let episode = showing.next?.covered() { words(showing, episode, width) }
                buttons.padding(.top, layout.isBig ? 26 : 18)
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(width: width, alignment: .leading)
            .padding(.leading, lead)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .foregroundStyle(.white)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .overlay(alignment: .topTrailing) {
            FilmButton("Close", .close, layout, action: onStop).foregroundStyle(.white).padding(.trailing, layout.side - 6).padding(.top, layout.top)
        }
        // A finger beside the buttons doesn't bring up the controls.
        .contentShape(Rectangle())
        .onTapGesture {}
        .accessibilityElement(children: .contain)
        .onAppear { AccessibilityNotification.Announcement(companion.isAsking ? "Still watching?" : "Next episode").post() }
    }

    @ViewBuilder private func words(_ showing: Showing, _ episode: Episode, _ width: Double) -> some View {
        Text(companion.isAsking ? "Still watching?" : "Next episode").lettering(16, .medium).foregroundStyle(Tone.filmMuted)
        // The next season can be a title of its own.
        let other = showing.series(of: episode)
        TitleName(name: other ?? showing.about.title, logo: other == nil ? showing.details?.logo : nil, size: layout.isBig ? 62 : 40, width: width)
            .padding(.top, 12)
            .padding(.bottom, layout.isBig ? 20 : 12)
        Text(PlayerWords.spelled(episode.label))
            .lettering(layout.isBig ? 19 : 17, .bold).lineLimit(2)
        if let story = episode.story {
            Text(story).lettering(16).lineSpacing(2.5).foregroundStyle(Tone.filmMuted).lineLimit(layout.panel == .wide ? 2 : 4).padding(.top, 9)
        }
    }

    private var buttons: some View {
        let parts = layout.isCompact ? AnyLayout(VStackLayout(spacing: 10)) : AnyLayout(HStackLayout(spacing: 10))
        return parts {
            Button(action: companion.playNext) { Caption(companion.isAsking ? "Keep watching" : "Play next episode", .play, size: 20) }
                .buttonStyle(.theme(.heroMain, height: 50, fills: layout.isCompact, padding: 22))
            Button(action: again) { Caption("Watch again", .refresh, size: 20) }
                .buttonStyle(.theme(.film, height: 50, fills: layout.isCompact, padding: 22))
        }
    }
}
