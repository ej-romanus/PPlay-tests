import SwiftUI

/// What PPlay can do that nothing on screen tells.
struct TipsPage: View {
    var goBack: (() -> Void)?

    #if os(macOS)
    private static let film = [
        (tr("Space"), tr("Play or pause")), (tr("Left and right arrows"), tr("Skip")), (tr("Up and down arrows"), tr("Louder and quieter")),
        (tr("Two fingers on the trackpad"), tr("Up and down for the volume, across through the film")),
    ]
    private static let (poster, episode, source) = (tr("Click a poster with two fingers"), tr("Click an episode with two fingers"), tr("Click a source with two fingers"))
    private static let artwork = tr("Click the artwork on a title’s page")
    #else
    private static let film = [
        (tr("Tap twice at a side"), tr("Skip. Keep tapping to skip further")), (tr("Tap with two fingers"), tr("Play or pause")), (tr("Swipe across"), tr("Move through the film")),
        (tr("Swipe up or down"), tr("Brightness on the left, volume on the right")), (tr("Hold"), tr("Double speed until you let go. Slide up to keep it")),
        (tr("Pinch"), tr("Fill the screen, or not")),
    ]
    private static let (poster, episode, source) = (tr("Hold a poster"), tr("Hold an episode"), tr("Hold a source"))
    private static let artwork = tr("Tap the artwork on a title’s page")
    #endif

    private static let titles = [
        (poster, tr("Play it, keep it, mark it as watched or hide it from Home")),
        (episode, tr("Choose its source, or mark everything up to there as watched")),
        (source, tr("Download it, or read what its symbols mean")),
        (tr("The arrow in Continue watching"), tr("Goes on right away. The rest of the card opens the page")),
        (artwork, tr("Shows all of it, without words or buttons")),
        (tr("Tap a name on a title’s page"), tr("Everything else that person made or played in")),
    ]
    /// Only English descriptions are understood.
    private static let search = (AppLanguage.isEnglish ? [
        ("Describe it", "“Korean thrillers from the 2010s” or “funny films under 90 minutes”"),
        ("Ask for more of the same", "“Films like” and then a name you know"),
    ] : []) + [
        (tr("Paste a link"), tr("A web address or a magnet link plays right from the search field")),
    ]

    var body: some View {
        NamedPage(name: tr("Tips"), goBack: goBack) {
            group(tr("In a film"), Self.film)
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
