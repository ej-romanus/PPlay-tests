import SwiftUI

// The rows and notes that `SearchResults` puts together.

struct YourTitles: View {
    let titles: [KeptTitle]
    let onOpen: (String) -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: tr("From your library")) {
            Strip { ForEach(titles) { title in KeptPoster(title: title, size: measures.poster, onOpen: { onOpen(title.name) }) } }
        }
    }
}

/// The films and series that fit the words best, larger and with their years, because many share a name.
struct TopResults: View {
    let posters: [Poster]
    let onOpen: (String) -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: tr("Top results")) {
            // With another first one it begins at its left end again.
            Strip { ForEach(posters, id: \.key) { card($0) } }.id(posters.first?.key)
        }
    }

    private func card(_ poster: Poster) -> some View {
        let size = measures.topPoster, facts = poster.kindAndYears
        return TitleCard(title: TitleRef(poster), preview: poster, onOpen: { onOpen(poster.name) },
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

/// Films or series, whichever add-on has them. Without any it is still waiting for them.
struct SearchGroup: View {
    let group: SearchShown.Group
    let onOpen: (String) -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: group.name) {
            HandsOver(isHere: !group.items.isEmpty) {
                Strip {
                    ForEach(group.items, id: \.key) { poster in
                        TitleCard(poster, size: measures.poster) { onOpen(poster.name) }.titleMenu(poster)
                    }
                }
                .id(group.items.first?.key)
            } blank: {
                BlankStrip(size: measures.poster)
            }
        }
        .accessibilityElement(children: group.items.isEmpty ? .ignore : .contain)
        .accessibilityLabel(group.items.isEmpty ? tr("Searching") : group.name)
    }
}

/// Actors and those who made something, with their faces. A tap leads to all they did.
struct PeopleRow: View {
    let people: [Person]
    let onOpen: (String) -> Void
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: tr("People")) {
            Strip {
                ForEach(people, id: \.id) { person in
                    Button {
                        onOpen(person.name)
                        places.open(person)
                    } label: { Face(name: person.name, picture: person.picture, size: measures.kind == .phone ? 78 : 96) }
                        .buttonStyle(.lift)
                        .accessibilityLabel(person.name)
                        .accessibilityHint("Shows what else they did")
                }
            }
        }
    }
}

struct SearchLack: View {
    let lack: SearchShown.Lack
    let words: String
    /// Something that the device has stands above it.
    let isBelowOthers: Bool
    let isStillAsking: Bool
    /// One of several add-ons didn't answer.
    let hasFailed: Bool
    let tryAgain: () -> Void
    @Environment(\.hasListsAbove) private var hasListsAbove
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme

    var body: some View {
        let isBelowOthers = isBelowOthers || hasListsAbove
        Group {
            switch lack {
            case .nothingFound:
                VStack(spacing: 14) {
                    Notice(icon: .search, title: isBelowOthers ? tr("Nothing else called “\(words)”") : tr("Nothing called “\(words)”"),
                           text: tr("Check the spelling, or try the name of someone in it.")) {
                        if hasFailed { Button("Try again", action: tryAgain).buttonStyle(.theme(.quiet, height: 48, fills: true)) }
                    }
                    if isStillAsking || hasFailed {
                        Text(isStillAsking ? tr("Some add-ons are still being asked.") : tr("One of your add-ons didn’t answer."))
                            .lettering(14).foregroundStyle(theme.muted).multilineTextAlignment(.center)
                    }
                }
                .frame(maxWidth: .infinity)
            case .failed:
                let isOffline = core.isOffline
                Notice(icon: isOffline ? .cloud : .refresh, title: isOffline ? tr("You’re offline") : tr("The search didn’t work"), text: Self.why(isOffline)) {
                    Button("Try again", action: tryAgain).buttonStyle(.theme(.main, height: 50, fills: true))
                }
            }
        }
        .padding(.horizontal, 24)
        .padding(.top, isBelowOthers ? 20 : 60)
    }

    static func why(_ isOffline: Bool) -> String {
        isOffline ? tr("You can search again as soon as you’re online.") : tr("Your add-ons gave no answer. They may be busy, or your connection may be weak.")
    }
}

/// The same below what the device knows by itself, in a few quiet words.
struct MissingNote: View {
    let tryAgain: () -> Void
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Remark(SearchLack.why(core.isOffline))
            Button("Try again", action: tryAgain).buttonStyle(.theme(.quiet, height: 44)).padding(.horizontal, measures.margin)
        }
    }
}

/// The add-ons were asked for another name than the one that was typed.
struct CorrectedNote: View {
    let name: String
    let typed: String
    let keep: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text(tr("Showing results for “\(name)”")).lettering(15, .semibold).foregroundStyle(theme.muted).accessibilityAddTraits(.isHeader)
            Chip(text: tr("Search for “\(typed)” instead"), isOn: false, action: keep)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, measures.margin)
    }
}

/// In the place of what fits a description, while the lists are looked through.
struct DescribedBlanks: View {
    let wish: Wished
    @Environment(\.measures) private var measures

    var body: some View {
        let names = wish.like.map { [tr("Like \($0.localizedCapitalized)")] } ?? wish.ideas.map(\.name)
        ForEach(names, id: \.self) { name in HomeSection(name: name) { BlankStrip(size: measures.poster) } }
    }
}
