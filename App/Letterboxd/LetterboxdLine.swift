import SwiftUI

/// What the viewer thought of this film on Letterboxd, and the way to its page there, where they rate and review.
struct LetterboxdLine: View {
    let id: String
    let name: String
    let release: String?
    @State private var visit: LetterboxdVisit.Purpose?
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .body) private var height = 14.0

    var body: some View {
        let words = LetterboxdWords.line(Letterboxd.shared.films.film(name, release: release))
        Button { visit = .film(LetterboxdVisit.Film(id: id, name: name, year: FilmYears.year(release))) } label: {
            HStack(spacing: 11) {
                Image("mark-letterboxd").resizable().scaledToFit().frame(height: height)
                VStack(alignment: .leading, spacing: 1) {
                    Text(words.main).lettering(17, .bold).foregroundStyle(theme.text)
                    Text(words.below).lettering(13).foregroundStyle(theme.muted)
                }
                .fixedSize(horizontal: false, vertical: true)
                IconView(.right, size: 16).foregroundStyle(theme.muted)
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel(tr("Letterboxd, \(words.spoken)"))
        .accessibilityHint("Opens the film’s page on Letterboxd")
        .sheet(item: $visit) { LetterboxdSheet(purpose: $0) }
        .task { await Letterboxd.shared.refresh() }
    }
}

enum LetterboxdWords {
    struct AboutFilm: Equatable {
        var main: String
        var below: String
        /// Stars are read out one by one.
        var spoken: String
    }

    static func line(_ film: LetterboxdFilm?) -> AboutFilm {
        guard let film else { return AboutFilm(main: tr("Rate or review"), below: tr("On Letterboxd"), spoken: tr("rate or review")) }
        let day = film.watchedOn.flatMap(day), watched = day.map { tr("watched \($0)") }
        guard let rating = film.rating else {
            return AboutFilm(main: tr("Rate or review"), below: day.map { tr("Watched \($0)") } ?? tr("You watched it"), spoken: tr("\(watched ?? tr("watched")), rate or review"))
        }
        return AboutFilm(main: LetterboxdFilm.stars(rating), below: [tr("Your rating"), watched].compactMap { $0 }.joined(separator: ", "),
                         spoken: [tr("your rating is \(rating.formatted()) out of 5"), watched].compactMap { $0 }.joined(separator: ", "))
    }

    /// "2026-12-23" becomes "23 December 2026", as the device writes it.
    static func day(_ text: String) -> String? {
        guard let date = try? Date(text, strategy: .iso8601.year().month().day()) else { return nil }
        var style = Date.FormatStyle.dateTime.day().month(.wide).year()
        style.timeZone = .gmt
        return date.formatted(style)
    }

    static func films(broughtIn: Date?) -> String {
        let news = broughtIn.map {
            tr("All your films came in on \($0.formatted(.dateTime.day().month(.wide).year())). New entries come from your public diary. What you only rate or mark as watched there comes when you bring in all your films again.")
        } ?? tr("PPlay reads the newest entries of your public diary now and then. To have everything you ever watched and rated, bring in all your films once.")
        return news + " " + tr("Films from Letterboxd count as seen in suggestions, and aren’t marked as watched in Stremio. PPlay looks up the ones you rated highly by name in Stremio’s public list of films.")
    }
}

/// Everything the viewer has watched, as Letterboxd knows it.
struct LetterboxdFilmsPage: View {
    let goBack: () -> Void
    @State private var text = ""
    @State private var films: [LetterboxdFilm] = []
    @FocusState private var isFocused: Bool
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    var body: some View {
        let words = text.split(separator: " ")
        let shown = words.isEmpty ? films : films.filter { film in words.allSatisfy { film.name.localizedStandardContains($0) } }
        NamedPage(name: tr("Your films"), goBack: goBack, limit: 640) {
            SearchField(text: $text, isFocused: $isFocused, prompt: tr("Search your films"), label: tr("Search your films")) { isFocused = false }
                .padding(.horizontal, measures.margin)
            if shown.isEmpty, !films.isEmpty { Remark(tr("None of your films has that in its name.")) }
            LazyVStack(spacing: 0) {
                ForEach(shown) { film in
                    Button {
                        places.searchText = film.name
                        places.show(.search)
                    } label: { FilmLine(film: film) }
                        .buttonStyle(.press)
                        .accessibilityHint("Searches for it")
                }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .task(id: Letterboxd.shared.films) {
            let diary = Letterboxd.shared.films.diary
            films = await Task.detached { diary.newestFirst }.value
        }
    }
}

private struct FilmLine: View {
    let film: LetterboxdFilm
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(film.name).lettering(16, .medium).foregroundStyle(theme.text)
                let day = film.watchedOn.flatMap(LetterboxdWords.day)
                Text([film.year.map(String.init), day.map { tr("watched \($0)") }].compactMap { $0 }.joined(separator: ", ")).lettering(14).foregroundStyle(theme.muted)
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if let rating = film.rating {
                Text(LetterboxdFilm.stars(rating)).lettering(15).foregroundStyle(theme.ink)
                    .accessibilityLabel(tr("\(rating.formatted()) out of 5"))
            }
        }
        .padding(.horizontal, measures.margin).padding(.vertical, 9)
        .frame(minHeight: 54)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}
