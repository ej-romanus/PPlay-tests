import SwiftUI

/// Which buttons the player shows.
struct ButtonsPage: View {
    var goBack: (() -> Void)?
    @AppStorage(PlayerButtons.key) private var kept = ""
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: tr("Player buttons"), goBack: goBack) {
            HomeSection(name: tr("Below the timeline")) { Card { ButtonSwitches(buttons: PlayerButton.row.filter(PlayerButton.all.contains), isInCard: true) } }
            HomeSection(name: tr("At the top")) { Card { ButtonSwitches(buttons: PlayerButton.top.filter(PlayerButton.all.contains), isInCard: true) } }
            Remark(tr("An upright iPhone has room for six below the timeline. Whatever isn’t there is under More in the player. Holding a button is quicker than its panel: Speed goes back to normal, Audio & subtitles turns subtitles on or off, Picture shows the original, Chapters goes to the next one, and Sleep timer sets 30 minutes."))
            if !kept.isEmpty {
                Button("The usual ones") { kept = "" }.buttonStyle(.theme(.quiet)).padding(.horizontal, measures.margin)
            }
        }
    }
}
