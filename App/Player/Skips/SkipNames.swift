import Foundation

/// Finds openings, recaps and credits among a film's own chapters, by their names in many languages.
enum SkipNames {
    static func parts(in chapters: [Chapter]) -> [SkipPart] {
        let length = chapters.last?.end ?? 0
        return chapters.compactMap { chapter in
            guard chapter.length > 2, chapter.length <= 600, let named = kind(of: chapter.title) else { return nil }
            // Plain "Credits" near the start are the opening ones.
            let kind = named == .credits && chapter.start < length * 0.25 ? .opening : named
            guard chapter.length <= 240 || kind == .credits else { return nil }
            return SkipPart(kind: kind, start: chapter.start, end: chapter.end, isSure: true, isAgreed: true)
        }
    }

    /// Openings and endings on television last 90 seconds, and discs of anime mark them without a name.
    static func unnamed(in chapters: [Chapter], length: TimeInterval, besides known: [SkipPart]) -> [SkipPart] {
        guard length > 600, chapters.allSatisfy(\.title.isEmpty) else { return [] }
        var found: [SkipPart] = []
        for chapter in chapters where (87...93).contains(chapter.length) {
            let kind: SkipKind
            if chapter.start < length * 0.4 { kind = .opening } else if chapter.start > length * 0.6 { kind = .credits } else { continue }
            guard !(known + found).contains(where: { $0.kind == kind && $0.isSure }) else { continue }
            found.append(SkipPart(kind: kind, start: chapter.start, end: chapter.end, isSure: true, isAgreed: true))
        }
        return found
    }

    static func kind(of title: String) -> SkipKind? {
        let title = title.precomposedStringWithCanonicalMapping
        guard !title.isEmpty, !has(title, never) else { return nil }
        return patterns.first { has(title, $0.1) }?.0
    }

    private static func has(_ text: String, _ pattern: NSRegularExpression) -> Bool {
        pattern.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)) != nil
    }

    private static func pattern(_ text: String) -> NSRegularExpression {
        // They never change, and the tests use each of them.
        try! NSRegularExpression(pattern: text, options: .caseInsensitive)
    }

    /// Scenes that only sound like it.
    private static let never = pattern(
        #"(?:post|after|pre|before)[ ._-]*(?:the[ ._-]*)?(?:credits?|op(?:ening)?|ed|ending|intro|titles?)\b|credits? scene|cold open"#
            + #"|(?:opening|closing|ending) (?:scene|night|day)|no (?:op|ed|intro)\b"#)

    private static let patterns: [(SkipKind, NSRegularExpression)] = [
        (.opening, pattern(
            #"(?<![\p{L}\d])(?:op(?:ening)?[ ._-]*\d*|intro(?:duction|ductie|duktion)?|theme[ _-]*(?:song|music)|main[ _-]*titles?"#
                + #"|title[ _-]*(?:sequence|card)|apertura|cabecera|ouverture|abertura|vorspann|titelsequenz|g[eé]n[eé]rique(?![ _-]*(?:de[ _-]*)?fin)"#
                + #"|sigla(?![ _-]*(?:finale|di[ _-]*coda|conclusiva))|czo[lł][oó]wka|a[cç][iı]l[iı][sş]|jenerik|опенинг|оупенинг|заставка|интро"#
                + #"|вступление|(?:начальные|вступительные)[ _-]*титры)(?![\p{L}\d])|^\W*(?:theme|titles)\W*$|オープニング|主題歌|片头|片頭|오프닝"#)),
        (.recap, pattern(
            #"(?<![\p{L}\d])(?:recap|previously(?: on)?|previous episode|resumen|anteriormente|resumo|r[eé]sum[eé]|pr[eé]c[eé]demment|riassunto"#
                + #"|r[uü]ckblick|was bisher geschah|ранее|рекап|краткое содержание|в предыдущ(?:ей|их) сери(?:и|ях))(?![\p{L}\d])"#
                + #"|前回のあらすじ|あらすじ|前情提要|지난 이야기"#)),
        (.credits, pattern(
            #"(?<![\p{L}\d])(?:ed[ ._-]*\d*|ending[ ._-]*\d*|outro|(?:end|closing)[ _-]*(?:credits|titles)|credits|abspann|nachspann|encerramento"#
                + #"|cr[eé]ditos|cierre|g[eé]n[eé]rique[ _-]*(?:de[ _-]*)?fin|sigla[ _-]*(?:finale|di[ _-]*coda|conclusiva)|titoli di coda|aftiteling"#
                + #"|napisy ko[nń]cowe|kapan[iı][sş]|эндинг|(?:финальные|заключительные|конечные)?[ _-]*титры)(?![\p{L}\d])|エンディング|片尾|엔딩"#)),
        (.preview, pattern(
            #"(?<![\p{L}\d])(?:preview|next[ _-]*(?:episode|time)|eyecatch|vorschau|avance|pr[eé]via|anteprima|aper[cç]u|prochain [eé]pisode"#
                + #"|pr[oó]ximo (?:episodio|epis[oó]dio)|анонс|превью|в следующей серии)(?![\p{L}\d])|次回予告|予告|下集预告|下集預告|预告|예고"#)),
    ]
}
