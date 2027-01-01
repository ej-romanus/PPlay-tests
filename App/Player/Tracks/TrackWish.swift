import Foundation

/// When a film starts with subtitles.
enum SubtitleChoice: String, CaseIterable {
    case always
    /// Only when the sound is in another language.
    case foreign
    case never

    var name: String {
        switch self {
        case .always: tr("Always")
        case .foreign: tr("For other languages")
        case .never: tr("Off")
        }
    }
}

/// What the viewer wants to hear and read, for as long as they haven't chosen in the player. Numbers are places in the
/// lists, from 0.
struct TrackWish: Equatable {
    /// `nil` for the one that the film starts with by itself.
    var sound: String?
    var subtitles = "en"
    /// Which kind of those two languages is theirs, as in `Spoken.variant`. `nil` where the device says nothing.
    var soundVariant: String?, subtitleVariant: String?
    var shows = SubtitleChoice.always
    /// Add-ons may fill in for subtitles that the film doesn't have.
    var findsMissing = true
    /// They need the sounds in words, too, as those who can't hear them do.
    var wantsSounds = false
    var wantsJapaneseAnime = true
    /// `nil` while nobody knows.
    var isAnime: Bool?
    var isDrawn: Bool?
    var isSeries = false
    /// The number of the film or series at IMDb, for sites and lists that go by it.
    var imdb: String?
    /// What it was made in is better than a dub in `sound`.
    var prefersOriginal = true
    /// The languages it was most likely made in, or none while nobody knows.
    var origins: [String] = []
    /// What they chose by hand in the same film or series before.
    var kept = KeptTracks()
}

extension TrackWish {
    // MARK: Sound

    /// `nil` for a film without sound.
    func sound(among tracks: [TrackLabel]) -> Int? {
        if let last = kept.sound, let place = last.best(in: tracks) { return place }
        for language in (startsInJapanese(tracks) ? ["ja"] : []) + originals(tracks) + [sound].compactMap({ $0 }) {
            if let place = Self.firstSound(in: tracks, language, variant: language == sound ? soundVariant : nil) { return place }
        }
        guard let start = Self.first(in: tracks, where: \.hasDialogue) else { return tracks.firstIndex(where: \.isUsual) ?? tracks.indices.first }
        return Self.firstSound(in: tracks, tracks[start].language)
    }

    /// The best sound in the viewer's own language, whatever the film was made in.
    func dub(among tracks: [TrackLabel]) -> Int? { sound.flatMap { Self.firstSound(in: tracks, $0, variant: soundVariant) } }

    private func startsInJapanese(_ tracks: [TrackLabel]) -> Bool {
        guard wantsJapaneseAnime else { return false }
        if let isAnime { return isAnime }
        // Nobody answered yet. Films that are dubbed for the whole world have many more languages than anime.
        let spoken = Set(tracks.map(\.language)).subtracting([""])
        let startsJapanese = (tracks.first(where: \.isUsual) ?? tracks.first)?.language == "ja"
        return spoken.contains("ja") && spoken.count <= 3 && isDrawn ?? startsJapanese
    }

    /// What comes before a dub in the viewer's language, the best first. Nothing if the film was made in theirs.
    private func originals(_ tracks: [TrackLabel]) -> [String] {
        // Off in the settings means that they want a dub. Turning them off in the player says nothing about the sound.
        guard prefersOriginal, let sound, shows != .never else { return [] }
        let start = (tracks.first(where: \.isUsual) ?? tracks.first)?.language ?? ""
        if !wantsJapaneseAnime, isAnime ?? isDrawn ?? (start == "ja") { return [] }
        // Some files say it themselves.
        let marked = Set(tracks.filter(\.isOriginal).map(\.language)).subtracting([""])
        if marked.count == 1 { return marked.filter { $0 != sound } }
        guard let first = origins.first else { return Origin.neverDubs.contains(start) ? [start] : [] }
        // Made in several countries, so the file has to tell which language it was.
        if start != sound, first != sound, origins.contains(start) { return [start] }
        if origins.contains(sound) { return [] }
        // Many films from Europe are shot in English, but hardly any series that only one country made.
        if sound == "en", start == "en", !Origin.own.contains(first), !(isSeries && isDrawn != true && origins.count == 1) { return [] }
        return origins
    }

    // MARK: Subtitles

    /// `nil` for none. The film's own come before those of files and add-ons.
    /// - Parameter heard: the language of the sound, or nothing if it isn't known.
    func subtitles(among tracks: [TrackLabel], heard: String) -> Int? {
        if kept.hidesSubtitles { return nil }
        if let last = kept.subtitles, let place = last.best(in: tracks) { return place }
        // Someone who chose some in this series wants to read, also where the same ones aren't there.
        let isAsked = kept.subtitles?.hasDialogue == true
        if isAsked || shows == .always || shows == .foreign && heard != subtitles {
            let languages = [isAsked ? kept.subtitles?.language : nil, subtitles].compactMap { $0 }.filter { !$0.isEmpty }
            for language in languages { if let place = dialogue(in: language, among: tracks) ?? signs(in: language, among: tracks) { return place } }
            // Those without a language are most likely theirs.
            return Self.first(in: tracks) { $0.language.isEmpty && $0.hasDialogue && !$0.isAdded }
        }
        // Off is for what the viewer understands. What a film says in yet another language still gets its words.
        return shows == .foreign ? signs(in: subtitles, among: tracks) : Self.first(in: tracks) { $0.isForced && !heard.isEmpty && $0.language == heard }
    }

    /// The language that they want to read over that sound. `nil` for nothing.
    func reads(heard: String) -> String? {
        if kept.hidesSubtitles { return nil }
        if let last = kept.subtitles, last.hasDialogue { return last.language.isEmpty ? subtitles : last.language }
        return shows == .always || shows == .foreign && heard != subtitles ? subtitles : nil
    }

    /// Whether these are what was chosen by hand in this film or series, and those that are shown are only what there was before an
    /// add-on had answered. A little closer isn't worth a change while someone reads.
    func isChoice(_ found: TrackLabel, over shown: TrackLabel) -> Bool {
        guard !kept.hidesSubtitles, let last = kept.subtitles else { return false }
        return last.fit(found) >= last.fit(shown) + 20
    }

    /// The second language below those at `first`. Only one that was chosen by hand in this film or series.
    func second(among tracks: [TrackLabel], first: Int?) -> Int? {
        guard first != nil, let last = kept.second, let place = last.best(in: tracks), place != first else { return nil }
        return place
    }

    /// For someone who missed a line, or has the sound off. `nil` if there are none that they can read.
    func help(among tracks: [TrackLabel], heard: String) -> Int? {
        dialogue(in: subtitles, among: tracks) ?? (heard.isEmpty ? nil : dialogue(in: heard, among: tracks))
    }

    private func dialogue(in language: String, among tracks: [TrackLabel]) -> Int? {
        let kinds: [TrackLabel.Kind] = wantsSounds ? [.deaf, .dialogue] : [.dialogue, .deaf]
        return kinds.lazy.compactMap { first(in: language, among: tracks, $0) }.first
    }

    private func signs(in language: String, among tracks: [TrackLabel]) -> Int? { first(in: language, among: tracks, .signs) }

    private func first(in language: String, among tracks: [TrackLabel], _ kind: TrackLabel.Kind) -> Int? {
        Self.first(in: tracks, variant: language == subtitles ? subtitleVariant : nil) { $0.language == language && $0.kind == kind && allows($0) }
    }

    private func allows(_ track: TrackLabel) -> Bool { findsMissing || track.addon == nil }

    // MARK: Which of several

    /// The one that the file asks for goes before the others.
    private static func first(in tracks: [TrackLabel], variant: String? = nil, where fits: (TrackLabel) -> Bool) -> Int? {
        let places = places(in: tracks, variant, where: fits)
        return places.first { tracks[$0].isUsual } ?? places.first
    }

    /// Many files ask for all of their tracks or for none, which says nothing. Then stereo doesn't go before surround.
    private static func firstSound(in tracks: [TrackLabel], _ language: String, variant: String? = nil) -> Int? {
        let places = places(in: tracks, variant) { $0.language == language && $0.hasDialogue }, usual = places.filter { tracks[$0].isUsual }
        if usual.count == 1 { return usual[0] }
        return places.first { tracks[$0].channels ?? 0 > 2 } ?? usual.first ?? places.first
    }

    /// Those that fit: the film's own if there are any, and of these the viewer's kind of the language. One that says nothing about its kind
    /// is more likely theirs than one that says another.
    private static func places(in tracks: [TrackLabel], _ variant: String?, where fits: (TrackLabel) -> Bool) -> [Int] {
        let all = tracks.indices.filter { fits(tracks[$0]) }, own = all.filter { !tracks[$0].isAdded }, places = own.isEmpty ? all : own
        guard let variant else { return places }
        let theirs = places.filter { tracks[$0].variant == variant }
        if !theirs.isEmpty { return theirs }
        let unsaid = places.filter { tracks[$0].variant == nil }
        return unsaid.isEmpty ? places : unsaid
    }
}
