import Foundation

/// What is wanted for one film or series. It can be asked from any thread, because mpv asks on its own.
final class TrackWishes: @unchecked Sendable {
    /// `nil` for a link, whose choices nobody can find again.
    private let title: String?
    private let store: UserDefaults
    private let lock = NSLock()
    private var isAnime: Bool?
    private var isDrawn: Bool?
    private var imdb: String?
    private var origins: [String] = []
    /// Called on the main thread when the viewer chose something else.
    var onKeep: (() -> Void)?
    /// Called when it turns out whether this is anime or drawn at all, by whoever found out.
    var onLearn: (() -> Void)?

    init(title: String? = nil, store: UserDefaults = .standard) {
        (self.title, self.store) = (title, store)
        imdb = title.flatMap(AnimeNumber.init).flatMap { $0.site == .imdb ? $0.number : nil }
    }

    var now: TrackWish {
        let (isAnime, isDrawn, imdb, origins) = lock.withLock { (self.isAnime, self.isDrawn, self.imdb, self.origins) }
        return TrackWish(sound: PlaybackSettings.sound(in: store), subtitles: PlaybackSettings.subtitles(in: store),
                         shows: PlaybackSettings.showsSubtitles(in: store), findsMissing: PlaybackSettings.findsSubtitles(in: store),
                         wantsJapaneseAnime: PlaybackSettings.wantsJapaneseAnime(in: store), isAnime: isAnime, isDrawn: isDrawn, imdb: imdb,
                         prefersOriginal: PlaybackSettings.prefersOriginal(in: store), origins: origins,
                         kept: title.map { KeptTracks.of($0, in: store) } ?? KeptTracks())
    }

    /// - Parameter isAnime: `nil` leaves what was known.
    func learn(isAnime: Bool?, isDrawn: Bool?) {
        let isNews = lock.withLock {
            let before = (self.isAnime, self.isDrawn)
            self.isAnime = isAnime ?? self.isAnime
            self.isDrawn = isDrawn ?? self.isDrawn
            return (self.isAnime, self.isDrawn) != before
        }
        if isNews { onLearn?() }
    }

    /// For titles that opened under another site's number.
    func learn(imdb: String) {
        let isNews = lock.withLock {
            defer { self.imdb = self.imdb ?? imdb }
            return self.imdb == nil
        }
        if isNews { onLearn?() }
    }

    /// - Parameter countries: where it was made.
    func learn(countries: [String]) {
        let origins = Origin.languages(of: countries)
        lock.withLock { self.origins = origins }
    }

    /// The same for the season after this one, which some sites list as a series of its own. What was chosen there before stays.
    func handed(to next: String) -> TrackWishes {
        let wishes = TrackWishes(title: next, store: store), now = self.now
        wishes.learn(isAnime: now.isAnime, isDrawn: now.isDrawn)
        lock.withLock { wishes.origins = origins }
        if now.kept != KeptTracks(), KeptTracks.of(next, in: store) == KeptTracks() { KeptTracks.keep(now.kept, for: next, in: store) }
        return wishes
    }

    // MARK: Chosen by hand

    func keep(sound: TrackLabel) { change { $0.sound = sound } }

    /// - Parameter subtitles: `nil` for none.
    func keep(subtitles: TrackLabel?) {
        change { ($0.subtitles, $0.hidesSubtitles) = (subtitles, subtitles == nil) }
    }

    /// - Parameter second: `nil` for none.
    func keep(second: TrackLabel?) { change { $0.second = second } }

    /// - Parameter delay: 0 for as the file has them.
    func keep(delay: Double, for subtitles: TrackLabel) {
        let new = delay == 0 ? nil : KeptTracks.Delay(seconds: delay, subtitles: subtitles)
        if new != now.kept.delay { change { $0.delay = new } }
    }

    /// What nothing is done to isn't worth keeping.
    func keep(picture: PictureLook) { change { $0.picture = picture.isPlain ? nil : picture } }

    func forget(_ what: (inout KeptTracks) -> Void) { change(what) }

    private func change(_ change: (inout KeptTracks) -> Void) {
        guard let title else { return }
        var kept = KeptTracks.of(title, in: store)
        change(&kept)
        KeptTracks.keep(kept, for: title, in: store)
        onKeep?()
    }
}
