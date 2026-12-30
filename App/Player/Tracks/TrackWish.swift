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
    var shows = SubtitleChoice.always
    /// Add-ons may fill in for subtitles that the film doesn't have.
    var findsMissing = true
    var wantsJapaneseAnime = true
    /// `nil` while nobody knows.
    var isAnime: Bool?
    var isDrawn: Bool?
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
            if let place = Self.first(in: tracks, where: { $0.language == language && $0.hasDialogue }) { return place }
        }
        return Self.first(in: tracks, where: \.hasDialogue) ?? tracks.firstIndex(where: \.isUsual) ?? tracks.indices.first
    }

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
        // Without subtitles most viewers wouldn't understand it.
        guard prefersOriginal, let sound, shows != .never, !kept.hidesSubtitles else { return [] }
        let start = (tracks.first(where: \.isUsual) ?? tracks.first)?.language ?? ""
        if !wantsJapaneseAnime, isAnime ?? isDrawn ?? (start == "ja") { return [] }
        guard let first = origins.first else { return Origin.neverDubs.contains(start) ? [start] : [] }
        // Made in several countries, so the file has to tell which language it was.
        if start != sound, first != sound, origins.contains(start) { return [start] }
        if origins.contains(sound) { return [] }
        // Many films from Europe are shot in English.
        if sound == "en", start == "en", !Origin.own.contains(first) { return [] }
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
        Self.first(in: tracks) { $0.language == language && $0.kind == .dialogue && allows($0) }
            ?? Self.first(in: tracks) { $0.language == language && $0.kind == .deaf && allows($0) }
    }

    private func signs(in language: String, among tracks: [TrackLabel]) -> Int? {
        Self.first(in: tracks) { $0.language == language && $0.kind == .signs && allows($0) }
    }

    private func allows(_ track: TrackLabel) -> Bool { findsMissing || track.addon == nil }

    // MARK: Which of several

    /// The one that the file asks for goes before the others.
    private static func first(in tracks: [TrackLabel], where fits: (TrackLabel) -> Bool) -> Int? {
        tracks.firstIndex { $0.isUsual && fits($0) } ?? tracks.firstIndex(where: fits)
    }
}
