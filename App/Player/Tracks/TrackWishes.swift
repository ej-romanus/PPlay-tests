import Foundation

/// What is wanted for one film or series. It can be asked from any thread, because mpv asks on its own.
final class TrackWishes: @unchecked Sendable {
    /// `nil` for a link, whose choices nobody can find again.
    private let title: String?
    private let isSeries: Bool
    private let store: UserDefaults
    private let lock = NSLock()
    private var isAnime: Bool?
    private var isDrawn: Bool?
    private var imdb: String?
    private var origins: [String] = []
    /// What was chosen in the season before, which is a series of its own.
    private var before: KeptTracks?
    /// Called on the main thread when the viewer chose something else.
    var onKeep: (() -> Void)?
    /// Who wants to know when it turns out whether this is anime or drawn at all. More than one, because the next episode's player is
    /// there before this one's is gone.
    private var listeners: [(who: Weak, tell: () -> Void)] = []

    /// A picture that is still being chosen. A slider goes through many, and only the last is worth writing into the list of all titles.
    private var unkept: PictureLook?
    /// Main thread only.
    private var keeping: Task<Void, Never>?
    /// What that list says of this title, and what it was read from. A panel asks for it with every step of a slider.
    private var read: (data: Data?, titles: [String], kept: KeptTracks)?

    private struct Weak { weak var object: AnyObject? }

    init(title: String? = nil, isSeries: Bool = false, store: UserDefaults = .standard) {
        (self.title, self.isSeries, self.store) = (title, isSeries, store)
        imdb = title.flatMap(AnimeNumber.init).flatMap { $0.site == .imdb ? $0.number : nil }
    }

    var now: TrackWish {
        let (isAnime, isDrawn, imdb, origins) = lock.withLock { (self.isAnime, self.isDrawn, self.imdb, self.origins) }
        let sound = PlaybackSettings.sound(in: store), subtitles = PlaybackSettings.subtitles(in: store)
        return TrackWish(sound: sound, subtitles: subtitles, soundVariant: sound.flatMap { Spoken.ownVariant(of: $0, isSound: true) },
                         subtitleVariant: Spoken.ownVariant(of: subtitles, isSound: false),
                         shows: PlaybackSettings.showsSubtitles(in: store), findsMissing: PlaybackSettings.findsSubtitles(in: store),
                         wantsSounds: PlaybackSettings.wantsSounds(in: store),
                         wantsJapaneseAnime: PlaybackSettings.wantsJapaneseAnime(in: store), isAnime: isAnime, isDrawn: isDrawn, isSeries: isSeries, imdb: imdb,
                         prefersOriginal: PlaybackSettings.prefersOriginal(in: store), origins: origins,
                         kept: kept)
    }

    /// Sites for anime list each season as a series of its own, but IMDb has one number for all of them.
    private var titles: [String] {
        guard let title else { return [] }
        let imdb = lock.withLock { self.imdb }
        return [title] + [imdb].compactMap { $0 }.filter { $0 != title }
    }

    private var kept: KeptTracks {
        let stored = stored, (before, unkept) = lock.withLock { (self.before, self.unkept) }
        var kept = stored == KeptTracks() ? before ?? stored : stored
        if let unkept { kept.picture = unkept.isPlain ? nil : unkept }
        return kept
    }

    private var stored: KeptTracks {
        let titles = titles, data = KeptTracks.data(in: store)
        if let read = lock.withLock({ self.read }), read.data == data, read.titles == titles { return read.kept }
        let kept = KeptTracks.of(titles, in: store) ?? KeptTracks()
        lock.withLock { self.read = (data, titles, kept) }
        return kept
    }

    /// Calls it for every such news, for as long as that object is there. On the thread of whoever found out.
    func tell(_ who: AnyObject, _ news: @escaping () -> Void) {
        lock.withLock { listeners = listeners.filter { $0.who.object != nil && $0.who.object !== who } + [(Weak(object: who), news)] }
    }

    private func spread() {
        lock.withLock { listeners.filter { $0.who.object != nil } }.forEach { $0.tell() }
    }

    /// - Parameter isAnime: `nil` leaves what was known.
    func learn(isAnime: Bool?, isDrawn: Bool?) {
        let isNews = lock.withLock {
            let before = (self.isAnime, self.isDrawn)
            self.isAnime = isAnime ?? self.isAnime
            self.isDrawn = isDrawn ?? self.isDrawn
            return (self.isAnime, self.isDrawn) != before
        }
        if isNews { spread() }
    }

    /// For titles that opened under another site's number.
    func learn(imdb: String) {
        let isNews = lock.withLock {
            defer { self.imdb = self.imdb ?? imdb }
            return self.imdb == nil
        }
        if isNews { spread() }
    }

    /// - Parameter countries: where it was made.
    func learn(countries: [String]) {
        let origins = Origin.languages(of: countries)
        lock.withLock { self.origins = origins }
    }

    /// The same for the season after this one, which some sites list as a series of its own. What was chosen there before stays.
    func handed(to next: String) -> TrackWishes {
        let wishes = TrackWishes(title: next, isSeries: isSeries, store: store), now = self.now
        wishes.learn(isAnime: now.isAnime, isDrawn: now.isDrawn)
        lock.withLock { wishes.origins = origins }
        if now.kept != KeptTracks(), KeptTracks.of(next, in: store) == KeptTracks() { wishes.before = now.kept }
        return wishes
    }

    /// The next season really began, so what goes along to it stays there. Until then the viewer may choose something else in this one.
    func keepWhatWasHanded() {
        let kept = self.kept
        guard lock.withLock({ before }) == kept else { return }
        KeptTracks.keep(kept, for: titles, in: store)
        lock.withLock { before = nil }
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

    /// The same for one that may change again in a moment. It counts at once, and is written down when that is over.
    func keepSoon(picture: PictureLook) {
        guard title != nil else { return }
        lock.withLock { unkept = picture }
        keeping?.cancel()
        keeping = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            if !Task.isCancelled { self?.keepNow() }
        }
    }

    /// Writes down what still waits for that.
    func keepNow() {
        if lock.withLock({ self.unkept != nil }) { change { _ in } }
    }

    func forget(_ what: (inout KeptTracks) -> Void) { change(what) }

    private func change(_ change: (inout KeptTracks) -> Void) {
        guard title != nil else { return }
        var kept = self.kept
        change(&kept)
        KeptTracks.keep(kept, for: titles, in: store)
        // Or what they forget would come back.
        lock.withLock { (before, unkept) = (nil, nil) }
        keeping?.cancel()
        onKeep?()
    }
}
