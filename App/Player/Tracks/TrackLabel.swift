import Foundation

/// What a sound track or subtitle is, in words that fit the tracks of other files too.
struct TrackLabel: Codable, Hashable {
    enum Kind: String, Codable {
        /// All that is said.
        case dialogue
        /// The same for someone who can't hear the rest.
        case deaf
        /// Only signs, songs, and what is said in another language.
        case signs
        case commentary, described
    }

    /// As in `Spoken`. Empty if it isn't known.
    var language = ""
    var title = ""
    var kind = Kind.dialogue
    /// The file marks it as what to show over sound in its own language.
    var isForced = false
    /// The file asks players to start with it.
    var isUsual = false
    /// From an add-on or a file, and not in the film.
    var isAdded = false
    /// The add-on that found it.
    var addon: String?
}

extension TrackLabel {
    init(language: String, title: String, isForced: Bool = false, isUsual: Bool = false, isAdded: Bool = false, addon: String? = nil) {
        let code = Spoken.code(language), kind = Self.kind(title)
        self.init(language: code.isEmpty ? Spoken.code(inTitle: title) : code, title: String(title.prefix(120)),
                  // Some releases mark all of the dialogue that way.
                  kind: isForced && kind == .dialogue && !Self.says("\\bfull\\b|dialog", title) ? .signs : kind,
                  isForced: isForced, isUsual: isUsual, isAdded: isAdded, addon: addon)
    }

    private static func kind(_ title: String) -> Kind {
        if says("commentary|\\bdirector", title) { return .commentary }
        if says("descripti(ve|on)|\\bAD\\b|visually impaired", title) { return .described }
        // "Dialogue, signs and songs" is everything.
        if says("\\bforced\\b", title) || says("\\bsigns?\\b|\\bsongs?\\b", title) && !says("\\bfull\\b|dialog", title) { return .signs }
        return says("\\bSDH\\b|\\bCC\\b|hearing", title) ? .deaf : .dialogue
    }

    private static func says(_ pattern: String, _ title: String) -> Bool {
        !title.isEmpty && title.range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil
    }

    var hasDialogue: Bool { kind == .dialogue || kind == .deaf }

    /// How well a track of another file is the same choice. 0 for not at all.
    func fit(_ track: TrackLabel) -> Int {
        let sameTitle = !title.isEmpty && title.caseInsensitiveCompare(track.title) == .orderedSame
        // Without a language only the name can tell.
        guard language.isEmpty ? sameTitle : language == track.language, kind == track.kind || hasDialogue && track.hasDialogue else { return 0 }
        return 10 + (kind == track.kind ? 6 : 0) + (sameTitle ? 4 : 0) + (isAdded == track.isAdded ? 2 : 0)
    }
}
