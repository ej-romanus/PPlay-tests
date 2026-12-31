/// What the viewer has seen or begun: by its id where Stremio's library knows it, and by name and year for films from Letterboxd.
struct SeenTitles: Equatable, Sendable {
    var ids: Set<String> = []
    var films: LetterboxdYears = [:]

    /// - Parameter release: as add-ons write it, with the year at its start.
    func contains(id: String, type: String, name: String, release: String?) -> Bool {
        if ids.contains(id) { return true }
        guard type == "movie", !films.isEmpty, let years = films[FilmName.plain(name)] else { return false }
        let year = FilmYears.year(release)
        return years.contains { FilmYears.fit($0 == 0 ? nil : $0, year) }
    }

    func contains(_ poster: Poster) -> Bool { contains(id: poster.id, type: poster.type, name: poster.name, release: poster.release) }
    func contains(_ title: AlikeTitle) -> Bool { contains(id: title.id, type: title.type, name: title.name, release: title.release) }
}

extension Core {
    /// What nothing should suggest: with it goes what the viewer isn't interested in.
    var seenTitles: SeenTitles { SeenTitles(ids: seen.union(Unwanted.shared.ids), films: Letterboxd.shared.films.years) }
}
