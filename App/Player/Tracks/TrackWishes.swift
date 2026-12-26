import Foundation

/// What is wanted for one film or series. It can be asked from any thread, because mpv asks on its own.
final class TrackWishes: @unchecked Sendable {
    /// `nil` for a link, whose choices nobody can find again.
    private let title: String?
    private let store: UserDefaults
    private let lock = NSLock()
    private var isAnime: Bool?
    private var isDrawn: Bool?
    /// Called on the main thread when the viewer chose something else.
    var onKeep: (() -> Void)?

    init(title: String? = nil, store: UserDefaults = .standard) { (self.title, self.store) = (title, store) }

    var now: TrackWish {
        let (isAnime, isDrawn) = lock.withLock { (self.isAnime, self.isDrawn) }
        return TrackWish(sound: PlaybackSettings.sound(in: store), subtitles: PlaybackSettings.subtitles(in: store),
                         shows: PlaybackSettings.showsSubtitles(in: store), findsMissing: PlaybackSettings.findsSubtitles(in: store),
                         wantsJapaneseAnime: PlaybackSettings.wantsJapaneseAnime(in: store), isAnime: isAnime, isDrawn: isDrawn,
                         kept: title.map { KeptTracks.of($0, in: store) } ?? KeptTracks())
    }

    /// - Parameter isAnime: `nil` leaves what was known.
    func learn(isAnime: Bool?, isDrawn: Bool?) {
        lock.withLock {
            self.isAnime = isAnime ?? self.isAnime
            self.isDrawn = isDrawn ?? self.isDrawn
        }
    }

    // MARK: Chosen by hand

    func keep(sound: TrackLabel) { change { $0.sound = sound } }

    /// - Parameter subtitles: `nil` for none.
    func keep(subtitles: TrackLabel?) {
        change { ($0.subtitles, $0.hidesSubtitles) = (subtitles, subtitles == nil) }
    }

    /// - Parameter second: `nil` for none.
    func keep(second: TrackLabel?) { change { $0.second = second } }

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
