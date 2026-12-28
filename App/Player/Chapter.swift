import Foundation

/// A part of a film that its file marks.
struct Chapter: Equatable {
    /// Empty for one that only has a number.
    var title: String
    var start, end: TimeInterval

    var length: TimeInterval { end - start }

    /// - Parameters:
    ///   - marks: names and starts, in order.
    ///   - length: of the film, or 0 while that isn't known. The last chapter then has no length either.
    static func all(_ marks: [(title: String, start: TimeInterval)], length: TimeInterval) -> [Chapter] {
        let marks = marks.filter { $0.start.isFinite && $0.start >= 0 && (length <= 0 || !length.isFinite || $0.start < length) }
        return marks.enumerated().map { at, mark in
            let end = at + 1 < marks.count ? marks[at + 1].start : length.isFinite ? max(mark.start, length) : mark.start
            return Chapter(title: name(mark.title), start: mark.start, end: end)
        }
    }

    /// "Chapter 04" and "00:12:31.100" say no more than the mark itself does.
    private static func name(_ title: String) -> String {
        let title = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let isNumber = title.range(of: #"^\W*(?:chapter|chapitre|kapitel|cap[ií]tulo|capitolo|глава|part|章)?[\W\d]*$"#,
                                   options: [.regularExpression, .caseInsensitive]) != nil
        return isNumber ? "" : title
    }
}

extension [Chapter] {
    /// The one that is on screen then.
    func at(_ time: TimeInterval) -> Chapter? { last { $0.start <= time } }
}
