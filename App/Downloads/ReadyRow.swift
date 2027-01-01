import SwiftUI

/// What plays from the device, as a row of Home while there is no connection. A title's page can't load then, so all of a card
/// plays.
struct ReadyRow: View {
    /// Films or series alone.
    let only: HomeKind?

    private static let most = 20

    var body: some View {
        let groups = DownloadGroup.all(of: Downloads.shared.items.filter { $0.isPlayable && (only == nil || $0.title.type == only?.rawValue) })
        if !groups.isEmpty {
            HomeSection(name: tr("Ready without a connection")) {
                Strip { ForEach(groups.prefix(Self.most)) { ReadyCard(group: $0) } }
            }
        }
    }
}

private struct ReadyCard: View {
    let group: DownloadGroup
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        if let first = group.items.first {
            let next = group.next(after: core.continueWatching.first { $0.id == first.title.id }?.video) ?? first
            Button { stage.play(next.title, about: next.about, with: core) } label: {
                VStack(alignment: .leading, spacing: 8) {
                    TitlePicture(title: next.pictured, kind: .wide, size: measures.still, shape: .still, anchor: UnitPoint(x: 0.5, y: 0.3), writesName: false)
                        .overlay { PlayBadge() }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(first.title.name).lettering(15, .semibold).foregroundStyle(theme.text)
                        Text(next.episode?.line ?? group.note).lettering(13).foregroundStyle(theme.muted)
                    }
                    .lineLimit(1)
                    .multilineTextAlignment(.leading)
                    // The next card's words begin right after the picture.
                    .padding(.trailing, 10)
                }
                .frame(width: measures.still.width, alignment: .leading)
            }
            .buttonStyle(.lift)
            .accessibilityLabel(tr("Play \(next.spokenName)"))
        }
    }
}
