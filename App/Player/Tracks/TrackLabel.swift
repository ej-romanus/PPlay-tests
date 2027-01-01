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

        var hasDialogue: Bool { self == .dialogue || self == .deaf }
    }

    /// As in `Spoken`. Empty if it isn't known.
    var language = ""
    var title = ""
    var kind = Kind.dialogue
    /// The file marks it as what to show over sound in its own language.
    var isForced = false
    /// The file asks players to start with it.
    var isUsual = false
    /// The file marks it as the language that the film was made in.
    var isOriginal = false
    /// From an add-on or a file, and not in the film.
    var isAdded = false
    /// The add-on that found it.
    var addon: String?
    /// Which kind of a language that is spoken or written in more than one way, as in `Spoken.variant`. `nil` if nobody says.
    var variant: String?
    /// Only of a sound track, and `nil` if it isn't known.
    var channels: Int?
    /// Its place among those of the same film that are like it, from 0. Episodes of one release have them all in the same order. Only of what was chosen.
    var place: Int?
    /// Where the file is that was chosen, for one from the internet. The same film can have it again.
    var address: String?
}

extension TrackLabel {
    /// - Parameter marked: what the file itself marks it as, for a title that says nothing.
    init(language: String, title: String, isForced: Bool = false, isUsual: Bool = false, isAdded: Bool = false, addon: String? = nil,
         channels: Int = 0, marked: Kind = .dialogue, isOriginal: Bool = false) {
        let code = Spoken.code(language), spoken = code.isEmpty ? Spoken.code(inTitle: title) : code
        var kind = Self.kind(title, language: spoken)
        if kind == .dialogue {
            // Some releases mark all of the dialogue as forced.
            let isPart = isForced && !Self.says(#"\bfull\b|dialog"#, title)
            kind = isPart && marked.hasDialogue ? .signs : marked
        }
        self.init(language: spoken, title: String(title.prefix(120)), kind: kind, isForced: isForced, isUsual: isUsual, isOriginal: isOriginal,
                  isAdded: isAdded, addon: addon, variant: Spoken.variant(of: spoken, in: language + " " + title), channels: channels > 0 ? channels : nil)
    }

    private static func kind(_ title: String, language: String) -> Kind {
        // An accent can be a letter of its own.
        let title = title.precomposedStringWithCanonicalMapping
        if isCommentary(title) || isExtra(title) { return .commentary }
        if says(#"descripti(ve|on)|\bAD\b|visually impaired|\bDVS\b|audio ?descri|audiodeskription|h(ö|oe)rfilm"#, title) { return .described }
        if isForced(title, language: language) { return .signs }
        // "Dialogue, signs and songs" is everything.
        if says(#"\bsigns?\b|\bsongs?\b|\bS\s?&\s?S\b"#, title), !says(#"\bfull\b|dialog"#, title) { return .signs }
        if says(#"\bSDH\b|\bCC\b|hearing|\bHoH\b|closed caption|malentendant|sourds|h(ö|oe)rgesch|geh(ö|oe)rlos|sordos|non udenti|surdos"#, title) { return .deaf }
        // Small letters are a greeting, and in Hindi it is the language.
        return language != "hi" && title.range(of: #"\bHI\b"#, options: .regularExpression) != nil ? .deaf : .dialogue
    }

    /// Without the film's words, but nobody talks about it either.
    static func isExtra(_ title: String) -> Bool { says(#"trivia track|isolated score|music (and|&) effects|\bM&E\b"#, title) }

    /// The director's cut is the film itself.
    private static func isCommentary(_ title: String) -> Bool {
        says(#"comment(ary|aires?|ario)|coment[aá]rio|kommentar|commento|\bdirector(?!['’]?s?\s+(cut|edition|version))"#, title)
    }

    private static func isForced(_ title: String, language: String) -> Bool {
        if says(#"\bforced\b"#, title), !says(#"\b(non|not|un)[- ]?forced\b"#, title) { return true }
        if says(#"\bforcée?s?\b|\bforzad[oa]s?\b|\bforzat[io]\b|\bforçad[oa]s?\b|\berzwungen\b|foreign (parts|lines)|foreign language only"#, title) { return true }
        // An English film can have forces in it.
        return language == "fr" && says(#"\bforces?\b"#, title)
    }

    private static func says(_ pattern: String, _ title: String) -> Bool {
        !title.isEmpty && title.range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil
    }

    var hasDialogue: Bool { kind.hasDialogue }

    /// What it is for, unless its title says that already.
    var note: String {
        guard kind != .dialogue, Self.kind(title, language: language) == .dialogue else { return "" }
        return switch kind {
        case .dialogue: ""
        case .signs: tr("Only signs and other languages")
        case .deaf: tr("For the hard of hearing")
        case .commentary: tr("Commentary")
        case .described: tr("Describes the picture")
        }
    }

    /// How well a track of another file is the same choice. 0 for not at all.
    func fit(_ track: TrackLabel) -> Int {
        let sameTitle = !title.isEmpty && title.caseInsensitiveCompare(track.title) == .orderedSame
        // Without a language only the name can tell.
        guard language.isEmpty ? sameTitle : language == track.language, kind == track.kind || hasDialogue && track.hasDialogue else { return 0 }
        var fit = 100
        // Portuguese from Brazil isn't what someone from Portugal chose.
        if let variant, let other = track.variant { fit += variant == other ? 50 : -50 }
        // Those of an add-on are often worded in another way, or come at another time.
        if isAdded == track.isAdded { fit += 40 }
        if kind == track.kind { fit += 20 }
        if let channels, let other = track.channels { fit += channels == other ? 8 : (channels > 2) == (other > 2) ? 5 : 0 }
        if addon == track.addon { fit += 6 }
        return fit + (sameTitle ? 12 : wordsInCommon(with: track))
    }

    /// Up to 10, for names that differ a little from one episode to the next.
    private func wordsInCommon(with track: TrackLabel) -> Int {
        let mine = Self.words(title), theirs = Self.words(track.title), all = mine.union(theirs).count
        return all == 0 ? 0 : 10 * mine.intersection(theirs).count / all
    }

    private static func words(_ title: String) -> Set<Substring> { Set(title.lowercased().split { !$0.isLetter && !$0.isNumber }) }

    /// Which of a film's tracks is the same choice, or `nil` if none is.
    func best(in tracks: [TrackLabel]) -> Int? {
        let fits = tracks.map(fit)
        guard let most = fits.max(), most > 0 else {
            // Some files say nothing at all about their tracks, and then only the order is left.
            guard let place, language.isEmpty, title.isEmpty else { return nil }
            return tracks.indices.first { tracks[$0].language.isEmpty && tracks[$0].title.isEmpty && isLike(tracks[$0]) && tracks[$0].place(at: $0, in: tracks) == place }
        }
        let same = tracks.indices.filter { fits[$0] == most }
        guard same.count > 1, let place, !isAdded else { return same.first }
        return same.first { tracks[$0].place(at: $0, in: tracks) == place } ?? same.first
    }

    /// The same, with its place among a film's tracks.
    func chosen(at index: Int, in tracks: [TrackLabel]) -> TrackLabel {
        var label = self
        label.place = place(at: index, in: tracks)
        return label
    }

    private func place(at index: Int, in tracks: [TrackLabel]) -> Int { tracks.prefix(index).count(where: isLike) }
    private func isLike(_ track: TrackLabel) -> Bool { language == track.language && kind == track.kind && isAdded == track.isAdded }
}
