import SwiftUI

/// What is on, over the darkened film, once it has been paused for a while.
struct RestingFilm: View {
    let about: FilmAbout
    let details: Title.Details?
    /// The episode's id.
    let video: String?
    let layout: PlayerLayout

    var body: some View {
        let lead = layout.isBig && !layout.isTall ? 90.0 : layout.side + 6, width = min(560, layout.size.width - 2 * lead)
        ZStack {
            Color.black.opacity(0.62)
            VStack(alignment: .leading, spacing: 0) {
                Text("You’re watching").lettering(16, .medium).foregroundStyle(Tone.filmMuted)
                TitleName(name: about.title, logo: details?.logo, size: layout.isBig ? 62 : 40, width: width)
                    .padding(.top, 12)
                    .padding(.bottom, layout.isBig ? 20 : 12)
                if let detail = about.detail { Text(PlayerWords.spelled(detail)).lettering(layout.isBig ? 19 : 17, .bold).lineLimit(2) }
                if let story {
                    Text(story).lettering(16).lineSpacing(2.5).foregroundStyle(Tone.filmMuted).lineLimit(layout.panel == .wide ? 3 : 5).padding(.top, 9)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(width: width, alignment: .leading)
            .padding(.leading, lead)
            .frame(maxWidth: .infinity, alignment: .leading)
            Text("Paused").lettering(16, .semibold).foregroundStyle(Tone.filmMuted)
                .padding(.trailing, layout.side + 6)
                .padding(.bottom, layout.alone)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
        }
        .foregroundStyle(.white)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityElement(children: .combine)
        // A touch goes to the film, and that ends this.
        .allowsHitTesting(false)
    }

    /// The episode's own, unless the viewer doesn't want to know anything about it yet.
    private var story: String? {
        let episode = details?.videos.first { $0.id == video && $0.number != nil }
        return (episode == nil ? details?.description : episode?.covered().overview).flatMap(HomeWords.story)
    }
}
