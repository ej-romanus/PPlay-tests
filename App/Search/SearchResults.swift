import SwiftUI

struct SearchResults: View {
    let words: String
    /// One of them was opened.
    let onOpen: () -> Void

    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        let shown = core.search.map(SearchShown.init), isCurrent = core.search?.text == words
        Group {
            if let shown, !shown.groups.isEmpty {
                LazyVStack(alignment: .leading, spacing: measures.rowGap) {
                    ForEach(shown.groups) { SearchGroup(group: $0, onOpen: onOpen) }
                }
            } else if isCurrent, let lack = shown?.lack {
                SearchLack(lack: lack, words: words)
            } else {
                VStack(alignment: .leading, spacing: measures.rowGap) {
                    HomeSection(name: "Films") { BlankStrip(size: measures.poster) }
                    HomeSection(name: "Series") { BlankStrip(size: measures.poster) }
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

private struct SearchGroup: View {
    let group: SearchShown.Group
    let onOpen: () -> Void
    @Environment(\.openTitle) private var openTitle
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: group.name) {
            if group.items.isEmpty {
                BlankStrip(size: measures.poster)
            } else {
                Strip {
                    ForEach(group.items) { poster in
                        Button {
                            onOpen()
                            openTitle(TitleRef(poster))
                        } label: { PosterView(name: poster.name, address: poster.poster) }
                            .buttonStyle(.lift)
                            .titleMenu(poster)
                    }
                }
            }
        }
    }
}

private struct SearchLack: View {
    let lack: SearchShown.Lack
    let words: String
    @Environment(Core.self) private var core

    var body: some View {
        Group {
            switch lack {
            case .nothingFound:
                Notice(icon: .search, title: "Nothing called “\(words)”", text: "Check the spelling, or try the name of someone in it.") {}
            case .failed:
                let isOffline = core.isOffline
                Notice(icon: isOffline ? .cloud : .refresh, title: isOffline ? "No connection" : "The search didn’t work",
                       text: isOffline ? "You can search again as soon as you’re online."
                           : "Your add-ons gave no answer. They may be busy, or your connection may be weak.") {
                    Button("Try again") { core.send(.search(text: words)) }.buttonStyle(.theme(.main, height: 50, fills: true))
                }
            }
        }
        .padding(.horizontal, 24)
        .padding(.top, 60)
    }
}
