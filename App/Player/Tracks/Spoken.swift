import Foundation

/// Languages. Files and add-ons write them in many ways, so everything goes by one short code.
enum Spoken {
    /// "en" for "eng", "en-GB" and "English", "fr" for "Français". Empty if nobody can say.
    static func code(_ language: String) -> String {
        let raw = language.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let first = raw.split { !$0.isLetter }.first.map(String.init) ?? ""
        if let other = others[raw] ?? others[first] { return other }
        if isWhole(first) { return names[first] ?? names[raw] ?? "" }
        let known = Locale.LanguageCode(first)
        guard known.isISOLanguage else { return "" }
        return known.identifier(.alpha2) ?? first
    }

    /// The language that a track's title begins with, as in "English (SDH)", for files that say it nowhere else.
    static func code(inTitle title: String) -> String {
        for word in title.lowercased().split(whereSeparator: { !$0.isLetter }).map(String.init) {
            if let code = shorts[word] ?? (isWhole(word) ? names[word] : nil) { return code }
        }
        return ""
    }

    /// Whether it can be a name. Shorter ones are codes, except in letters that need fewer, as in "中文".
    private static func isWhole(_ word: String) -> Bool { word.count > 3 || (word.count > 1 && word.unicodeScalars.allSatisfy { $0.value >= 0x370 }) }

    /// Which kind of a language it is, for those whose kinds many viewers don't take for each other: "br" for Portuguese from Brazil.
    /// - Parameters:
    ///   - language: as `code` says it.
    ///   - text: what a file or add-on calls the language, and the track's title.
    static func variant(of language: String, in text: String) -> String? {
        guard let kinds = variants[language] else { return nil }
        return kinds.first { text.range(of: $0.words, options: [.regularExpression, .caseInsensitive]) != nil }?.name
    }

    /// The kind that is the viewer's own, as far as this device says where they are from.
    /// - Parameter isSound: Chinese is told apart by how it is spoken there, and by how it is written otherwise.
    static func ownVariant(of language: String, isSound: Bool, among wanted: [String] = Locale.preferredLanguages) -> String? {
        guard variants[language] != nil, let own = wanted.first(where: { code($0) == language }) else { return nil }
        let written = Locale.Language(identifier: own), place = written.region?.identifier
        switch language {
        case "zh":
            if isSound { return place == "HK" || place == "MO" ? "yue" : "cmn" }
            // Without one in it, the system knows which script a place writes.
            return written.script?.identifier == "Hant" ? "hant" : "hans"
        case "es": return place.map { $0 == "ES" ? "es" : "419" }
        case "fr": return place.map { $0 == "CA" ? "ca" : "fr" }
        case "pt": return place.map { $0 == "BR" ? "br" : "pt" }
        default: return nil
        }
    }

    /// In the viewer's own language, and `nil` if nobody can say.
    static func name(_ code: String) -> String? {
        guard !code.isEmpty, let name = Locale.current.localizedString(forLanguageCode: code) else { return nil }
        return name.prefix(1).uppercased() + name.dropFirst()
    }

    /// The same, but Cantonese has a name of its own. It counts as Chinese, and a film can have both.
    static func name(_ code: String, variant: String?) -> String? { name(code == "zh" && variant == "yue" ? "yue" : code) }

    /// What this device is set to.
    static var own: String { Locale.preferredLanguages.lazy.map { code($0) }.first { !$0.isEmpty } ?? "en" }

    /// To choose from: what this device is set to first, then the rest by name.
    static var choices: [String] {
        let first = NSOrderedSet(array: Locale.preferredLanguages.map { code($0) }.filter { !$0.isEmpty }).array as? [String] ?? []
        let rest = filmed.subtracting(first).sorted { (name($0) ?? $0).localizedStandardCompare(name($1) ?? $1) == .orderedAscending }
        return first + rest
    }

    /// Those that films and subtitles are commonly in.
    private static let filmed: Set<String> = [
        "ar", "bg", "bn", "bs", "ca", "cs", "da", "de", "el", "en", "es", "et", "fa", "fi", "fr", "he", "hi", "hr", "hu", "id", "is", "it", "ja",
        "ko", "lt", "lv", "mk", "ml", "ms", "nl", "no", "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv", "ta", "te", "th", "tr", "uk", "ur",
        "vi", "zh",
    ]

    /// Older codes that MKVs still use, a few that only OpenSubtitles has, and those that say nothing.
    private static let others = [
        "alb": "sq", "arm": "hy", "baq": "eu", "bur": "my", "chi": "zh", "cze": "cs", "dut": "nl", "fre": "fr", "geo": "ka", "ger": "de", "gre": "el",
        "ice": "is", "iw": "he", "mac": "mk", "mao": "mi", "may": "ms", "per": "fa", "rum": "ro", "slo": "sk", "tib": "bo", "wel": "cy", "in": "id",
        "cmn": "zh", "yue": "zh", "nb": "no", "nn": "no", "nob": "no", "nno": "no",
        "pob": "pt", "pb": "pt", "spl": "es", "spn": "es", "ea": "es", "zht": "zh", "zhe": "zh", "ze": "zh", "scc": "sr", "scr": "hr", "mne": "sr",
        "jap": "ja", "jp": "ja",
        "und": "", "unk": "", "mis": "", "mul": "", "zxx": "", "qaa": "", "": "",
    ]

    /// The first that fits counts.
    private static let variants: [String: [(name: String, words: String)]] = [
        "pt": [("br", #"\bbr\b|bra[sz]il|\bpob\b|\bpb\b"#), ("pt", #"pt[-_]pt|portugal|europ|iberian"#)],
        "es": [("419", #"\b419\b|latin|latam|m[eé]xic|\bspl\b|\bes[-_](mx|ar|co|cl|pe|ve|us)\b"#), ("es", #"es[-_]es|spain|espa[nñ]a\b|castil|castel|europ|\bspn\b"#)],
        "fr": [("ca", #"\bvfq\b|qu[eé]b|canad|\bfr[-_]ca\b"#), ("fr", #"\bvff\b|fr[-_]fr|france|europ|parisi"#)],
        "zh": [("yue", #"canton|\byue\b|粤|粵"#), ("hant", #"\bhant\b|tradi|\bzh[-_](tw|hk)\b|taiwan|hong kong|\bzht\b|\bcht\b|繁"#),
               ("hans", #"\bhans\b|simpl|\bzh[-_](cn|sg)\b|\bchs\b|简|簡"#), ("cmn", #"mandarin|\bcmn\b|国语|國語"#)],
    ]

    /// Short ones that are no other word, too.
    private static let shorts = ["eng": "en", "jpn": "ja", "jap": "ja", "rus": "ru", "日本語": "ja", "русский": "ru"]

    /// By their English names, and what those who speak them call them.
    private static let names: [String: String] = {
        let english = Locale(identifier: "en")
        var names = ["castilian": "es", "flemish": "nl", "mandarin": "zh", "farsi": "fa", "brazilian": "pt"]
        for code in Locale.LanguageCode.isoLanguageCodes.compactMap({ $0.identifier(.alpha2) }) {
            guard let name = english.localizedString(forLanguageCode: code)?.lowercased() else { continue }
            names[name] = others[code] ?? code
        }
        for code in filmed {
            guard let own = Locale(identifier: code).localizedString(forLanguageCode: code)?.lowercased() else { continue }
            // "Tiếng Việt" is "the language Việt".
            for name in [own, own.split(separator: " ").last.map(String.init) ?? own] where names[name] == nil { names[name] = code }
        }
        return names
    }()
}
