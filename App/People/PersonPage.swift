import SwiftUI

/// Someone's picture, who they are, and everything they played in or made.
struct PersonPage: View {
    let person: Person
    var isOnScreen = true
    @Environment(Look.self) private var look
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var rows: WorkRows?
    @State private var hasAnswer = true
    /// Of their picture, for the top of the page.
    @State private var tint: Tone?

    private struct Lit: Equatable {
        var isOnScreen: Bool
        var tint: Tone?
    }

    private struct Wish: Equatable {
        var id: String
        var isOffline: Bool
    }

    var body: some View {
        let tint = tint ?? Pictures.shared.knownTint(of: person.picture)
        NamedPage(name: person.name, goBack: { places.goBack() }, limit: measures.grid, glows: true) {
            if person.picture != nil || person.about != nil { head }
            if let rows, !rows.rows.isEmpty {
                ForEach(rows.rows) { row in
                    HomeSection(name: row.name) {
                        Strip { ForEach(row.posters) { WorkCard(poster: $0) } }
                    }
                    .padding(.top, 8)
                }
                // The add-ons can have more, such as what they wrote.
                Button(tr("Search for \(person.name)"), action: search)
                    .buttonStyle(.theme(.quiet, height: 48))
                    .padding(.horizontal, measures.margin)
                    .padding(.top, 8)
            } else if rows != nil || !hasAnswer {
                Notice(icon: hasAnswer ? .film : .cloud, title: hasAnswer ? tr("Nothing is listed here yet") : core.isOffline ? tr("You’re offline") : tr("This page didn’t load"),
                       text: tr("Your add-ons may still find films and series with \(person.name).")) {
                    Button(tr("Search for \(person.name)"), action: search).buttonStyle(.theme(.main, height: 50, fills: true))
                }
                .padding(.horizontal, 24)
                .padding(.top, 30)
            } else {
                HomeSection(name: tr("Films")) { BlankStrip(size: measures.poster) }.padding(.top, 8)
            }
        }
        .themed(tint: tint)
        .onChange(of: Lit(isOnScreen: isOnScreen, tint: tint), initial: true) { _, lit in if lit.isOnScreen { (look.tint, look.isPastGlow) = (lit.tint, false) } }
        .task {
            guard let picture = person.picture else { return }
            let found = await Pictures.shared.tint(of: picture)
            if !Task.isCancelled { withAnimation(Motion.page(reduced: reducesMotion)) { self.tint = found } }
        }
        .task(id: Wish(id: person.id, isOffline: core.isOffline)) {
            guard rows == nil else { return }
            let works = await Works.shared.of(person.id)
            guard !Task.isCancelled else { return }
            withAnimation(Motion.page(reduced: reducesMotion)) {
                hasAnswer = works != nil
                rows = works.map { WorkRows($0, today: Date().formatted(.iso8601.year().month().day())) }
            }
        }
    }

    private var head: some View {
        let size = measures.kind == .phone ? 96.0 : 132
        return HStack(spacing: measures.kind == .phone ? 16 : 22) {
            if person.picture != nil { FacePortrait(name: person.name, picture: person.picture, size: size).accessibilityHidden(true) }
            if let about = person.about {
                Text(about.prefix(1).uppercased() + about.dropFirst()).lettering(17).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, measures.margin)
    }

    private func search() {
        places.searchText = person.name
        places.show(.search)
    }
}

/// A poster with its year below.
struct WorkCard: View {
    let poster: Poster
    /// In place of the year.
    var note: String?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let size = measures.poster, facts = note ?? poster.release
        TitleCard(title: TitleRef(poster), preview: poster, art: { TitlePicture(title: TitleRef(poster), size: size) }) {
            VStack(alignment: .leading, spacing: 6) {
                PosterView(title: TitleRef(poster), size: size)
                if let facts { Text(facts).lettering(14, .semibold).foregroundStyle(theme.muted).lineLimit(1) }
            }
        }
        .accessibilityLabel([poster.name, facts].compactMap { $0 }.joined(separator: ", "))
        .titleMenu(poster)
    }
}
