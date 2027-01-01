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
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var rows: WorkRows?
    @State private var hasAnswer = true
    /// Goes up with each "Try again".
    @State private var attempt = 0
    /// Of their picture, for the top of the page.
    @State private var tint: Tone?

    private struct Lit: Equatable {
        var isOnScreen: Bool
        var tint: Tone?
    }

    private struct Wish: Equatable {
        var id: String
        var isOffline: Bool
        var attempt: Int
    }

    var body: some View {
        let tint = tint ?? Pictures.shared.knownTint(of: person.picture)
        NamedPage(name: person.name, goBack: { places.goBack() }, limit: measures.grid, glows: true, lead: lead) {
            if lead == nil, person.picture != nil || person.about != nil { head }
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
                    let isAgain = !hasAnswer && !core.isOffline
                    if isAgain { Button("Try again", action: tryAgain).buttonStyle(.theme(.main, height: 50, fills: true)) }
                    Button(tr("Search for \(person.name)"), action: search).buttonStyle(.theme(isAgain ? .quiet : .main, height: 50, fills: true))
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
        .task(id: Wish(id: person.id, isOffline: core.isOffline, attempt: attempt)) {
            guard rows == nil else { return }
            let works = await Works.shared.of(person.id)
            guard !Task.isCancelled else { return }
            withAnimation(Motion.page(reduced: reducesMotion)) {
                hasAnswer = works != nil
                rows = works.map { WorkRows($0, today: Date().formatted(.iso8601.year().month().day())) }
            }
        }
    }

    private var about: String? { person.about.map { $0.prefix(1).uppercased() + $0.dropFirst() } }

    private func portrait(_ size: Double) -> some View { FacePortrait(name: person.name, picture: person.picture, size: size).accessibilityHidden(true) }

    /// Where there is room, the picture and the words stand beside each other. Otherwise they come below the name.
    private var lead: NameLead? {
        guard measures.kind != .phone, !textSize.isAccessibilitySize else { return nil }
        return NameLead(picture: person.picture == nil ? nil : AnyView(portrait(132)), width: 132, note: about)
    }

    private var head: some View {
        HStack(spacing: 16) {
            if person.picture != nil { portrait(96) }
            if let about { Text(about).lettering(17).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true) }
        }
        .padding(.horizontal, measures.margin)
    }

    /// Shows the blanks again meanwhile.
    private func tryAgain() {
        hasAnswer = true
        attempt += 1
    }

    private func search() {
        places.search(for: person.name)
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
