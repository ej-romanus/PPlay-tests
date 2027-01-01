import SwiftUI

/// The font of subtitles, their colours and their edge.
struct LettersPage: View {
    let isAnime: Bool
    let goBack: () -> Void
    @State private var look: SubtitleLook
    @Environment(\.measures) private var measures

    init(isAnime: Bool = false, goBack: @escaping () -> Void) {
        (self.isAnime, self.goBack) = (isAnime, goBack)
        _look = State(initialValue: SubtitleSettings.look(isAnime: isAnime))
    }

    var body: some View {
        NamedPage(name: tr("Letters and colours"), goBack: goBack) {
            SubtitlePreview(look: look).padding(.horizontal, measures.margin)
            FontTiles(font: $look.font).padding(.horizontal, measures.margin)
            Card { LetterColours(look: $look).padding(14) }
            Card { LetterSteps(look: $look).padding(14) }
            Remark(Device.isClicked ? tr("You can add your own fonts as files. Right-click one to delete it. Choosing another style on the page before this one undoes your changes here, except the font.")
                : tr("You can add your own fonts as files. Touch and hold one to delete it. Choosing another style on the page before this one undoes your changes here, except the font."))
        }
        .onChange(of: look) { SubtitleSettings.keep(look, isAnime: isAnime) }
    }
}
