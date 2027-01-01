import SwiftUI

/// What PPlay can do that nothing on screen tells.
struct TipsPage: View {
    var goBack: (() -> Void)?

    #if os(macOS)
    private let film: [(String, String)] = [
        (tr("Space"), tr("Play or pause")), (tr("Left and right arrows"), tr("Skip")), (tr("Up and down arrows"), tr("Louder and quieter")),
        (tr("Two fingers on the trackpad"), tr("Up and down for the volume, across through the film")),
    ] + [FilmKey.close, .mute, .subtitles, .sound, .skip, .next, .episodes, .fill, .window, .slower, .faster].map { key in
        (key == .close ? "Esc" : key.keys[0].character.uppercased(), key.name)
    }
    private static let (poster, episode, source) = (tr("Right-click a poster"), tr("Right-click an episode"), tr("Right-click a source"))
    private static let artwork = tr("Click the artwork on a title’s page")
    private static let back: [(String, String)] = []
    #else
    @AppStorage(PlaybackSettings.Key.swipesForLevels) private var swipesForLevels = true
    @AppStorage(PlaybackSettings.Key.holdsForSpeed) private var holdsForSpeed = true

    private var film: [(String, String)] {
        var film = [
            (tr("Tap twice at a side"), tr("Skip. Keep tapping to skip further")), (tr("Tap twice in the middle"), tr("Play or pause")),
            (tr("Tap with two fingers"), tr("Play or pause")), (tr("Swipe across"), tr("Move through the film")),
            (tr("Swipe down in the middle"), tr("Closes the film and keeps your place")),
        ]
        // What was turned off does nothing.
        if swipesForLevels { film.append((tr("Swipe up or down"), tr("Brightness on the left, volume on the right"))) }
        if holdsForSpeed { film.append((tr("Hold"), tr("Double speed until you let go. Slide up to keep it"))) }
        return film + [
            (tr("Pinch"), tr("Fill the screen, or not")), (tr("Drag the timeline, then slide up"), tr("Goes in small steps, with a picture for each")),
            (tr("Hold a button below the timeline"), tr("Speed goes to normal and back, Audio & subtitles turns subtitles on or off")),
            (tr("Tap twice with three fingers"), tr("Open More")),
        ]
    }
    private static let (poster, episode, source) = (tr("Touch and hold a poster"), tr("Touch and hold an episode"), tr("Touch and hold a source"))
    private static let artwork = tr("Tap the artwork on a title’s page")
    private static let back = [(tr("Swipe from the left edge"), tr("Go back a page"))]
    #endif

    private static let titles = [
        (poster, tr("Play it, add it to your library, mark it as watched or hide it from Home")),
        (episode, tr("Choose its source, or mark everything up to there as watched")),
        (source, tr("Download it, or read what its symbols mean")),
        (tr("The arrow in Continue watching"), tr("Continues right away. The rest of the card opens the page")),
        (artwork, tr("Shows all of it, without words or buttons")),
        (tr("Tap a name on a title’s page"), tr("Everything else that person made or played in")),
    ] + back
    private static let search = [
        (tr("Describe it"), tr("“Korean thrillers from the 2010s” or “funny films under 90 minutes”")),
        (tr("Ask for more of the same"), tr("“Films like” and then a name you know")),
        (tr("Paste a link"), tr("A web address or a magnet link plays right from the search field")),
    ]

    var body: some View {
        NamedPage(name: tr("Tips"), goBack: goBack) {
            group(tr("In a film"), film)
            group(tr("Titles"), Self.titles)
            group(tr("Search"), Self.search)
        }
    }

    private func group(_ name: String, _ tips: [(String, String)]) -> some View {
        HomeSection(name: name) {
            Card {
                ForEach(Array(tips.enumerated()), id: \.offset) { place, tip in
                    if place > 0 { Rule() }
                    LineWords(name: tip.0, note: tip.1)
                        .lettering(16, .medium)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, minHeight: 54, alignment: .leading)
                        .padding(.horizontal, 14).padding(.vertical, 9)
                        .accessibilityElement(children: .combine)
                }
            }
        }
    }
}
