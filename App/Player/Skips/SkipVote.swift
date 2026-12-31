import Foundation

/// Makes one answer of what several lists say. Their times come from other copies of the film, and some are wrong.
enum SkipVote {
    /// - Parameter isFinal: every list has answered, or had its time. Before that it takes two to be sure.
    static func settled(_ found: [SkipPart], isFinal: Bool) -> [SkipPart] {
        SkipKind.allCases.flatMap { kind in settled(found.filter { $0.kind == kind }, kind, isFinal) }
    }

    private static func settled(_ found: [SkipPart], _ kind: SkipKind, _ isFinal: Bool) -> [SkipPart] {
        let isCredits = kind == .credits
        // Credits may start at any of several names, so overlapping is enough there.
        func isSame(_ a: SkipPart, _ b: SkipPart) -> Bool {
            isCredits ? a.overlaps(b) : abs(a.start - b.start) <= 12 && abs(a.end - b.end) <= 12
        }
        var left = found, groups: [(parts: [SkipPart], votes: Double)] = []
        while !left.isEmpty {
            var best: (at: [Int], votes: Double) = ([], -1)
            for each in left {
                let same = left.indices.filter { left[$0] == each || isSame(each, left[$0]) }
                // A list counts once, however many times it has.
                let votes = Dictionary(same.map { (left[$0].source, left[$0].weight) }, uniquingKeysWith: max).values.reduce(0, +)
                if votes > best.votes + 0.01 { best = (same, votes) }
            }
            groups.append((best.at.map { left[$0] }, best.votes))
            left = left.indices.filter { !best.at.contains($0) }.map { left[$0] }
        }
        guard let first = groups.first else { return [] }

        let rival = groups.count > 1 ? groups[1].votes : 0, isMixed = first.parts.contains(where: \.isMixed)
        let isSure = !isMixed && (isFinal ? first.votes >= 0.89 && (isCredits || first.votes - rival >= 0.49) : first.votes >= 1.9)
        if isFinal, !isSure, !isMixed, !isCredits, rival >= 0.89, first.votes + rival - (groups.count > 2 ? groups[2].votes : 0) >= 1.49 {
            // Two good lists overlap without matching. What both call the opening is safe to skip.
            let a = first.parts[0], b = groups[1].parts[0], start = max(a.start, b.start), end = min(a.end, b.end)
            if end - start >= 10, end - start >= 0.4 * min(a.length, b.length), !b.isMixed {
                return [SkipPart(kind: kind, start: start, end: end, source: a.source, isSure: true)]
            }
        }

        let trusted = Set(first.parts.map(\.source))
        return groups.enumerated().compactMap { at, group in
            if at > 0 {
                // Next to a good one, a weak guess isn't worth a button. One list may have credits in two parts, with a scene between.
                if isCredits ? trusted.isDisjoint(with: group.parts.map(\.source)) : isSure || group.votes < first.votes - 0.49 { return nil }
            }
            // The middle end, or the earlier of two: landing a little early beats missing something.
            let ends = group.parts.sorted { $0.end < $1.end }
            var pick = ends[isCredits ? 0 : (ends.count - 1) / 2]
            if isCredits {
                let starts = group.parts.map(\.start).sorted(), start = starts[starts.count / 2]
                if start < pick.end - 2 { pick.start = start }
            }
            (pick.isSure, pick.isAgreed) = (isSure, group.votes >= 1.9)
            return pick
        }
    }

    /// Moves times from another copy to where this one has its marks.
    static func fitted(_ found: [SkipPart], to chapters: [Chapter]) -> [SkipPart] {
        guard chapters.count >= 3 else { return found }
        return found.map { part in
            var part = part
            let like = chapters.filter { (15...240).contains($0.length) && abs($0.length - part.length) <= 3 && abs($0.start - part.start) <= 45 }
            if let match = like.min(by: { abs($0.start - part.start) < abs($1.start - part.start) }) {
                (part.start, part.end) = (match.start, match.end)
                return part
            }
            let (start, end) = (part.start, part.end)
            for chapter in chapters {
                if abs(chapter.start - start) <= 3 { part.start = chapter.start }
                if abs(chapter.start - end) <= 3 { part.end = chapter.start }
            }
            return part
        }
    }

    /// Everything known about one film. Its own chapters come before what the lists say.
    static func all(_ found: [SkipPart], _ chapters: [Chapter], length: TimeInterval, isAnime: Bool) -> [SkipPart] {
        let found = fitted(found, to: chapters)
        var all = SkipNames.parts(in: chapters)
        if isAnime { all += SkipNames.unnamed(in: chapters, length: length, besides: all + found) }
        // With several for the same credits, the earliest end keeps the scenes between them.
        for part in found.sorted(by: { $0.isSure != $1.isSure ? $0.isSure : $0.end < $1.end }) {
            let isKnown = all.contains { $0.kind == part.kind && ($0.isSure && $0.kind != .credits || $0.overlaps(part)) }
            if !isKnown { all.append(part) }
        }
        return all.sorted { $0.start < $1.start }
    }
}
