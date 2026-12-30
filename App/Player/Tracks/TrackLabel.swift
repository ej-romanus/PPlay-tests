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
    /// Which kind of a language that is spoken or written in more than one way, as in `Spoken.variant`. `nil` if nobody says.
    var variant: String?
    /// Only of a sound track, and `nil` if it isn't known.
    var channels: Int?
    /// Its place among those of the same film that are like it, from 0. Episodes of one release have them all in the same order. Only of what was chosen.
    var place: Int?
}

extension TrackLabel {
    init(language: String, title: String, isForced: Bool = false, isUsual: Bool = false, isAdded: Bool = false, addon: String? = nil,
         channels: Int = 0) {
        let code = Spoken.code(language), kind = Self.kind(title)
        let spoken = code.isEmpty ? Spoken.code(inTitle: title) : code
        self.init(language: spoken, title: String(title.prefix(120)),
                  // Some releases mark all of the dialogue that way.
                  kind: isForced && kind == .dialogue && !Self.says("\\bfull\\b|dialog", title) ? .signs : kind,
                  isForced: isForced, isUsual: isUsual, isAdded: isAdded, addon: addon,
                  variant: Spoken.variant(of: spoken, in: language + " " + title), channels: channels > 0 ? channels : nil)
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
