import SwiftUI

/// The font of subtitles, their colours and their edge.
struct LettersPage: View {
    let goBack: () -> Void
    @State private var look = SubtitleSettings.look()
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: "Letters and colours", goBack: goBack) {
            SubtitlePreview(look: look).padding(.horizontal, measures.margin)
            FontTiles(font: $look.font).padding(.horizontal, measures.margin)
            Card { LetterColours(look: $look).padding(14) }
            Card { LetterSteps(look: $look).padding(14) }
            Remark("You can add fonts of your own as files. Hold one to delete it. Another style on the page before takes back what you change here, except for the font.")
        }
        .onChange(of: look) { SubtitleSettings.keep(look) }
    }
}
