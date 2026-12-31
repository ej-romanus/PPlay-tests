import Foundation

/// Reads the file that Letterboxd makes for a member with "Export your data": tables of everything watched, rated and reviewed.
enum LetterboxdExport {
    /// `nil` for a file that isn't one.
    static func read(_ file: Data, on date: Date) -> LetterboxdDiary? {
        Zip.files(in: file) { table(at: $0) != nil }.flatMap { files in
            read(tables: Dictionary(files.compactMap { path, data in table(at: path).map { ($0, data) } }, uniquingKeysWith: { first, _ in first }), on: date)
        }
    }

    private static let wanted: Set = ["watched.csv", "ratings.csv", "diary.csv", "reviews.csv", "likes/films.csv"]

    /// What the viewer deleted there is in the file too, in folders of its own.
    static func table(at path: String) -> String? {
        let parts = path.split(separator: "/").map(String.init)
        guard !parts.contains("deleted"), !parts.contains("orphaned") else { return nil }
        let end = parts.suffix(2).joined(separator: "/")
        if wanted.contains(end) { return end }
        guard let last = parts.last, wanted.contains(last), parts.dropLast().last != "lists", parts.dropLast().last != "likes" else { return nil }
        return last
    }

    static func read(tables: [String: Data], on date: Date) -> LetterboxdDiary? {
        guard tables["watched.csv"] != nil || tables["ratings.csv"] != nil || tables["diary.csv"] != nil else { return nil }
        var films: [String: LetterboxdFilm] = [:]
        func rows(_ name: String) -> [[String: String]] { tables[name].map(Table.read) ?? [] }
        func change(_ row: [String: String], isNew: Bool = true, _ change: (inout LetterboxdFilm) -> Void) {
            guard let name = row["Name"], !name.isEmpty else { return }
            let year = row["Year"].flatMap { Int($0) }, id = LetterboxdFilm.id(name, year)
            guard var film = films[id] ?? (isNew ? LetterboxdFilm(name: name, year: year) : nil) else { return }
            change(&film)
            films[id] = film
        }

        for row in rows("watched.csv") { change(row) { _ in } }
        for row in rows("diary.csv") {
            change(row) { film in
                if let day = row["Watched Date"].flatMap(LetterboxdFeed.day), day > film.watchedOn ?? "" { film.watchedOn = day }
                let written = row["Date"].flatMap(LetterboxdFeed.day) ?? ""
                if let rating = LetterboxdFeed.rating(row["Rating"]), written >= film.ratedOn ?? "" { (film.rating, film.ratedOn) = (rating, written) }
            }
        }
        // This table is right where the diary says something else: the rating can be changed later.
        for row in rows("ratings.csv") {
            guard let rating = LetterboxdFeed.rating(row["Rating"]) else { continue }
            change(row) { film in
                let day = row["Date"].flatMap(LetterboxdFeed.day) ?? ""
                (film.rating, film.ratedOn, film.isRatingSure) = (rating, [film.ratedOn ?? "", day].sorted().last, true)
            }
        }
        for row in rows("reviews.csv") { change(row, isNew: false) { $0.isReviewed = true } }
        for row in rows("likes/films.csv") { change(row, isNew: false) { $0.isLiked = true } }
        return LetterboxdDiary(films: films.values.sorted { $0.id < $1.id }, broughtIn: date)
    }
}

/// A table with commas between its fields. One with a comma, a quote or a new line in it stands in quotes.
enum Table {
    /// Each row by the names in the first one.
    static func read(_ data: Data) -> [[String: String]] {
        var rows = lines(data)[...]
        guard let names = rows.popFirst() else { return [] }
        return rows.filter { $0.count > 1 || $0.first?.isEmpty == false }.map { Dictionary(zip(names, $0), uniquingKeysWith: { first, _ in first }) }
    }

    private static func lines(_ data: Data) -> [[String]] {
        let quote = UInt8(ascii: "\""), comma = UInt8(ascii: ","), end = UInt8(ascii: "\n"), back = UInt8(ascii: "\r")
        var rows: [[String]] = [], row: [String] = [], field: [UInt8] = [], isQuoted = false
        var bytes = Array(data)[...]
        if bytes.starts(with: [0xEF, 0xBB, 0xBF]) { bytes = bytes.dropFirst(3) }
        func close() {
            row.append(String(decoding: field, as: UTF8.self))
            field = []
        }
        while let byte = bytes.popFirst() {
            if isQuoted {
                if byte != quote { field.append(byte) }
                else if bytes.first == quote { field.append(bytes.removeFirst()) }
                else { isQuoted = false }
            } else if byte == quote {
                isQuoted = true
            } else if byte == comma {
                close()
            } else if byte == end {
                close()
                rows.append(row)
                row = []
            } else if byte != back {
                field.append(byte)
            }
        }
        if !field.isEmpty || !row.isEmpty {
            close()
            rows.append(row)
        }
        return rows
    }
}
