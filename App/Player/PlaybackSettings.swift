import Foundation

/// What happens at an opening, a recap or the credits.
enum SkipChoice: String, CaseIterable {
    /// There for as long as the part lasts.
    case button
    /// Goes by itself, and comes back with the controls.
    case brief
    case atOnce, never

    var name: String {
        switch self {
        case .button: tr("Show a button")
        case .brief: tr("Button for 3 seconds")
        case .atOnce: tr("Skip at once")
        case .never: tr("Leave alone")
        }
    }
}

/// What the Playback page of Settings keeps.
enum PlaybackSettings {
    /// The names it has on the device. The pages bind to them, and the player reads them.
    enum Key {
        static let skipStep = "SkipStep", goesBack = "GoesBackOnResuming"
        static let openings = "SkipsOpenings", recaps = "SkipsRecaps", credits = "SkipsCredits"
        static let playsNext = "PlaysNextEpisode", asksAfter = "AsksAfterEpisodes", hidesSpoilers = "HidesSpoilers"
        static let sound = "SoundLanguage", japaneseAnime = "JapaneseSoundForAnime", prefersOriginal = "OriginalSoundBeforeDubs"
        static let subtitles = "SubtitleLanguage", showsSubtitles = "ShowsSubtitles", findsSubtitles = "FindsMissingSubtitles"
        static let wantsSounds = "SubtitlesWithSounds"
        static let pictures = "ShowsPicturesOnTimeline"
        static let subtitlesAfterSkip = "SubtitlesAfterSkippingBack", subtitleSeconds = "SubtitleSecondsAfterSkippingBack"
        static let subtitlesWhileMuted = "SubtitlesWhileMuted"
        static let changesSource = "ChangesSlowSource"
        static let swipesForLevels = "SwipesForLevels", holdsForSpeed = "HoldsForSpeed"
        static let opensSideways = "OpensSideways"
    }

    static let skipSteps = [5, 10, 15, 30], usualSkipStep = 10
    static let stepsBack = [0, 5, 10], usualStepBack = 5
    /// After how many episodes without a touch it asks if anyone is still there. 0 for never.
    static let askings = [3, 5, 0], usualAsking = 3

    /// How far the skip buttons, two taps and the arrow keys go, in seconds.
    static var skipStep: Int { kept(Key.skipStep, among: skipSteps) ?? usualSkipStep }

    /// A film that is taken up again starts this much earlier.
    static var goesBack: Int { kept(Key.goesBack, among: stepsBack) ?? usualStepBack }

    static var playsNext: Bool { UserDefaults.standard.object(forKey: Key.playsNext) as? Bool ?? true }
    static var asksAfter: Int { kept(Key.asksAfter, among: askings) ?? usualAsking }
    /// Small pictures while the timeline is dragged, for which the film is opened a second time.
    static var showsPictures: Bool { UserDefaults.standard.object(forKey: Key.pictures) as? Bool ?? true }
    /// Keeps the names and pictures of episodes that weren't watched out of sight.
    static var hidesSpoilers: Bool { UserDefaults.standard.bool(forKey: Key.hidesSpoilers) }

    /// A source that stalls gives way to the next one without asking.
    static var changesSource: Bool { UserDefaults.standard.bool(forKey: Key.changesSource) }

    /// One finger up or down changes the brightness and the volume.
    static var swipesForLevels: Bool { UserDefaults.standard.object(forKey: Key.swipesForLevels) as? Bool ?? true }
    /// A finger that stays on the film doubles its speed.
    static var holdsForSpeed: Bool { UserDefaults.standard.object(forKey: Key.holdsForSpeed) as? Bool ?? true }
    /// On an iPhone. Upright, subtitles have a place of their own, so that is what most films begin with.
    static var opensSideways: Bool { UserDefaults.standard.bool(forKey: Key.opensSideways) }

    static func choice(for kind: SkipKind) -> SkipChoice {
        let key = switch kind {
        case .opening: Key.openings
        case .recap: Key.recaps
        case .credits, .preview: Key.credits
        }
        return UserDefaults.standard.string(forKey: key).flatMap(SkipChoice.init(rawValue:)) ?? .button
    }

    // MARK: Languages

    /// Stands for the sound that a film starts with by itself.
    static let filmsOwn = "own"

    /// The language that films start in, or `nil` for the film's own.
    static func sound(in store: UserDefaults = .standard) -> String? {
        let kept = store.string(forKey: Key.sound) ?? Spoken.own
        return kept == filmsOwn ? nil : kept
    }

    static func subtitles(in store: UserDefaults = .standard) -> String { store.string(forKey: Key.subtitles) ?? Spoken.own }

    static func showsSubtitles(in store: UserDefaults = .standard) -> SubtitleChoice {
        store.string(forKey: Key.showsSubtitles).flatMap(SubtitleChoice.init(rawValue:)) ?? .always
    }

    static func wantsJapaneseAnime(in store: UserDefaults = .standard) -> Bool { store.object(forKey: Key.japaneseAnime) as? Bool ?? true }
    static func prefersOriginal(in store: UserDefaults = .standard) -> Bool { store.object(forKey: Key.prefersOriginal) as? Bool ?? true }
    static func findsSubtitles(in store: UserDefaults = .standard) -> Bool { store.object(forKey: Key.findsSubtitles) as? Bool ?? true }
    /// Subtitles that also say what can be heard, for someone who can't. Until they choose here, what they chose for the whole device counts.
    static func wantsSounds(in store: UserDefaults = .standard) -> Bool { store.object(forKey: Key.wantsSounds) as? Bool ?? deviceWantsSounds }
    static var deviceWantsSounds: Bool {
        get { deviceLock.withLock { deviceAsks } }
        set { deviceLock.withLock { deviceAsks = newValue } }
    }
    private static let deviceLock = NSLock()
    nonisolated(unsafe) private static var deviceAsks = false
    /// Only for those who ask for it: to everyone else, subtitles that come by themselves look like a mistake.
    static func subtitlesAfterSkip(in store: UserDefaults = .standard) -> Bool { store.bool(forKey: Key.subtitlesAfterSkip) }
    static let subtitleTimes = [5, 10, 15, 20, 30, 60], usualSubtitleTime = 10
    /// How long those stay.
    static func subtitleSeconds(in store: UserDefaults = .standard) -> Int {
        kept(Key.subtitleSeconds, among: subtitleTimes, in: store) ?? usualSubtitleTime
    }
    static var subtitlesWhileMuted: Bool { UserDefaults.standard.object(forKey: Key.subtitlesWhileMuted) as? Bool ?? true }

    private static func kept(_ key: String, among values: [Int], in store: UserDefaults = .standard) -> Int? {
        (store.object(forKey: key) as? Int).flatMap { values.contains($0) ? $0 : nil }
    }
}
