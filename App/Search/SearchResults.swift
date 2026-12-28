import SwiftUI

struct SearchResults: View {
    let words: String
    /// Those of the viewer's own titles that fit. They are here at once, and without a connection too.
    let yours: [KeptTitle]
    /// Something else, for when nothing is found.
    let instead: [Poster]
    /// One of them was opened.
    let onOpen: () -> Void

    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        let shown = core.search.map(SearchShown.init), isCurrent = core.search?.text == words
        if !yours.isEmpty { YourTitles(titles: yours, onOpen: onOpen) }
        Group {
            if let shown, !shown.groups.isEmpty {
                let best = shown.best(for: words)
                LazyVStack(alignment: .leading, spacing: measures.rowGap) {
                    if !best.isEmpty { TopResults(posters: best, onOpen: onOpen) }
                    ForEach(shown.groups) { SearchGroup(group: $0, onOpen: onOpen) }
                }
            } else if isCurrent, let lack = shown?.lack {
                SearchLack(lack: lack, words: words, isBelowOthers: !yours.isEmpty)
                if lack == .nothingFound, !instead.isEmpty {
                    HomeSection(name: tr("You might like these")) {
                        Strip { ForEach(instead) { TitleCard($0, size: measures.poster).titleMenu($0) } }
                    }
                    .padding(.top, 20)
                }
            } else {
                VStack(alignment: .leading, spacing: measures.rowGap) {
                    HomeSection(name: tr("Films")) { BlankStrip(size: measures.poster) }
                    HomeSection(name: tr("Series")) { BlankStrip(size: measures.poster) }
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Searching")
            }
        }
        .onChange(of: isCurrent && shown?.isDone == true) { _, isDone in
            if isDone, let shown { AccessibilityNotification.Announcement(shown.spoken).post() }
        }
    }
}

private struct YourTitles: View {
    let titles: [KeptTitle]
    let onOpen: () -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: tr("From your library")) {
            Strip { ForEach(titles) { KeptPoster(title: $0, size: measures.poster, onOpen: onOpen) } }
        }
    }
}

/// The films and series that fit the words best, larger and with their years, because many share a name.
private struct TopResults: View {
    let posters: [Poster]
    let onOpen: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: tr("Top results")) {
            Strip { ForEach(posters, id: \.key) { card($0) } }
        }
    }

    private func card(_ poster: Poster) -> some View {
        let size = measures.topPoster, facts = poster.kindAndYears
        return TitleCard(title: TitleRef(poster), preview: poster, onOpen: onOpen,
                         art: { TitlePicture(title: TitleRef(poster), size: size) }) {
            VStack(alignment: .leading, spacing: 6) {
                PosterView(title: TitleRef(poster), size: size)
                Text(facts).lettering(14, .semibold).foregroundStyle(theme.muted).lineLimit(1).frame(width: size.width, alignment: .leading)
            }
        }
        .accessibilityLabel("\(poster.name), \(facts)")
        .titleMenu(poster)
    }
}

private struct SearchGroup: View {
    let group: SearchShown.Group
    let onOpen: () -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: group.name) {
            if group.items.isEmpty {
                BlankStrip(size: measures.poster)
            } else {
                Strip {
                    ForEach(group.items) { poster in
                        TitleCard(poster, size: measures.poster, onOpen: onOpen).titleMenu(poster)
                    }
                }
            }
        }
    }
}

private struct SearchLack: View {
    let lack: SearchShown.Lack
    let words: String
    /// The viewer's own titles stand above it.
    let isBelowOthers: Bool
    @Environment(Core.self) private var core

    var body: some View {
        Group {
            switch lack {
            case .nothingFound:
                Notice(icon: .search, title: isBelowOthers ? tr("Nothing else called “\(words)”") : tr("Nothing called “\(words)”"),
                       text: tr("Check the spelling, or try the name of someone in it.")) {}
            case .failed:
                let isOffline = core.isOffline
                Notice(icon: isOffline ? .cloud : .refresh, title: isOffline ? tr("No connection") : tr("The search didn’t work"),
                       text: isOffline ? tr("You can search again as soon as you’re online.")
                           : tr("Your add-ons gave no answer. They may be busy, or your connection may be weak.")) {
                    Button("Try again") { core.send(.search(text: words)) }.buttonStyle(.theme(.main, height: 50, fills: true))
                }
            }
        }
        .padding(.horizontal, 24)
        .padding(.top, isBelowOthers ? 20 : 60)
    }
}
