import Foundation

/// Finds the ids of films that Letterboxd only names, in the same public list that searching uses. What it finds stays on this device.
actor LetterboxdFinder {
    private static let day: TimeInterval = 24 * 60 * 60
    /// More than a page has rows for.
    private static let most = 20

    private let answers: KeptAnswers<[AlikeTitle]>

    init(folder: URL, fetch: @escaping PublicList.Fetch) {
        answers = KeptAnswers(file: folder.appending(path: "Found.json"), limit: 100, fetch: fetch, read: { answer in
            // The film is among the first or not at all.
            AlikeTitle.read(answer).map { Array($0.filter { $0.type == "movie" }.prefix(10)) }
        }, lasts: { $0.isEmpty ? Self.day : 60 * Self.day })
    }

    /// In the same order, without those that the list doesn't have.
    func titles(for films: [LetterboxdFilm]) async -> [AlikeTitle] {
        let films = Array(films.prefix(Self.most)), answers = self.answers
        let found = await withTaskGroup(of: (Int, AlikeTitle?).self) { group in
            for (place, film) in films.enumerated() {
                guard let address = Self.address(film.name) else { continue }
                group.addTask { (place, Self.pick(film, from: await answers.value(film.id, at: address) ?? [])) }
            }
            return await group.reduce(into: [Int: AlikeTitle]()) { $0[$1.0] = $1.1 }
        }
        return films.indices.compactMap { found[$0] }
    }

    static func pick(_ film: LetterboxdFilm, from titles: [AlikeTitle]) -> AlikeTitle? {
        let name = FilmName.plain(film.name)
        return LetterboxdFilm.best(titles.filter { FilmName.plain($0.name) == name }, film.year, of: { FilmYears.year($0.release) })
    }

    static func address(_ name: String) -> URL? {
        // A slash or an "&" in a name would end it.
        let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")
        return name.addingPercentEncoding(withAllowedCharacters: plain).flatMap { URL(string: "https://v3-cinemeta.strem.io/catalog/movie/top/search=\($0).json") }
    }
}
