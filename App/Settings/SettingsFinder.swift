import Foundation

/// Every setting by its name, for finding one without knowing which page it is on.
enum SettingsFinder {
    struct Entry: Identifiable, Equatable {
        /// As its own page has it, or clearer where that says too little by itself.
        var name: String
        var step: SettingsStep
        /// What else someone may call it.
        var others = ""

        var id: String { "\(name)\n\(step)" }
    }

    static func page(_ step: SettingsStep) -> (name: String, icon: Icon) {
        switch step {
        case .account: ("Account", .user)
        case .letterboxd, .letterboxdFilms: ("Letterboxd", .eye)
        case .addons, .shop, .addon: ("Add-ons", .puzzle)
        case .appearance: ("Appearance", .palette)
        case .homeRows: ("Home", .home)
        case .playback: ("Playback", .film)
        case .buttons: ("Player buttons", .grip)
        case .languages: ("Languages", .globe)
        case .picture, .shaders, .hdrFrames: ("Picture", .picture)
        case .sound: ("Sound", .sound)
        case .subtitles, .animeSubtitles, .letters, .animeLetters: ("Subtitles", .subs)
        case .ratings: ("Ratings", .stats)
        case .downloads: ("Downloads", .drop)
        case .widgets: ("Widgets", .rows)
        case .notices: ("Notifications", .bell)
        case .link: ("Open a link", .link)
        case .copy: ("Copy your settings", .doc)
        case .version, .acknowledgements, .licence: ("This version", .info)
        }
    }

    static let all: [Entry] = pages + account + look + playing + languages + picture + sound + subtitles + rest + mac

    private static let pages = [SettingsStep.account, .letterboxd, .addons, .appearance, .homeRows, .playback, .buttons, .languages, .picture, .sound,
                                .subtitles, .ratings, .downloads, .widgets, .notices, .link, .copy, .version].map { Entry(name: page($0).name, step: $0) }
    private static let account = [
        Entry(name: "Sign out", step: .account, others: "log out leave"),
        Entry(name: "Update from the account", step: .account, others: "sync refresh"),
        Entry(name: "Bring in all your films", step: .letterboxd, others: "import diary"),
        Entry(name: "Find an add-on", step: .shop, others: "addons catalogue install torrentio"),
    ]
    private static let look = [
        Entry(name: "Theme", step: .appearance, others: "cinema blackout daylight drive-in ticket dark light mode colours design"),
        Entry(name: "Accent colour", step: .appearance, others: "color tint pink"),
        Entry(name: "Posters", step: .appearance, others: "size larger smaller"),
        Entry(name: "App icon", step: .appearance, others: "logo"),
        Entry(name: "Preview titles", step: .appearance, others: "pointer hover mouse trackpad card"),
        Entry(name: "What leads Home", step: .homeRows, others: "at the top hero something new watching"),
        Entry(name: "Waiting in your library", step: .homeRows, others: "row home"),
        Entry(name: "Coming this week", step: .homeRows, others: "row home new episodes calendar upcoming"),
        Entry(name: "PPlay’s own rows", step: .homeRows, others: "recommendations discover home"),
        Entry(name: "Not interested", step: .homeRows, others: "hidden titles dislike suggest again block"),
        Entry(name: "Order of the rows", step: .homeRows, others: "move hide sort lists home"),
    ]
    private static let playing = [
        Entry(name: "Skip buttons", step: .playback, others: "seconds forward back 10 30"),
        Entry(name: "Openings", step: .playback, others: "intro skip"),
        Entry(name: "Recaps", step: .playback, others: "skip previously"),
        Entry(name: "Credits", step: .playback, others: "skip outro ending"),
        Entry(name: "Go back on resuming", step: .playback, others: "rewind"),
        Entry(name: "Play the next one by itself", step: .playback, others: "autoplay next episode automatic binge"),
        Entry(name: "Ask if you’re still there", step: .playback, others: "still watching sleep"),
        Entry(name: "Hide spoilers", step: .playback, others: "blur episodes"),
        Entry(name: "Play starts with", step: .playback, others: "quality compatibility source best 4k"),
        Entry(name: "On mobile data", step: .playback, others: "cellular limit gb"),
        Entry(name: "Which player", step: .playback, others: "mpv apple engine"),
        Entry(name: "Leave a source that stalls", step: .playback, others: "buffering slow"),
        Entry(name: "Pictures on the timeline", step: .playback, others: "thumbnails preview scrubbing"),
        Entry(name: "Brightness and volume by swiping", step: .playback, others: "swipe up or down gestures touch"),
        Entry(name: "Hold for double speed", step: .playback, others: "2x fast gestures touch"),
    ]
    private static let languages = [
        Entry(name: "Play films in", step: .languages, others: "audio language dub sound"),
        Entry(name: "Original language instead of a dub", step: .languages, others: "audio dubbed"),
        Entry(name: "Japanese for anime", step: .languages, others: "audio sub dub"),
        Entry(name: "Show subtitles", step: .languages, others: "captions always never on off"),
        Entry(name: "Language of the subtitles", step: .languages, others: "captions"),
        Entry(name: "Find missing ones by itself", step: .languages, others: "subtitles opensubtitles automatic"),
        Entry(name: "Subtitles after skipping back", step: .languages, others: "what did they say"),
        Entry(name: "Subtitles while the sound is off", step: .languages, others: "mute muted"),
    ]
    private static let picture = [
        Entry(name: "Films start with", step: .picture, others: "preset sharper cleaner anime4k shaders upscaling"),
        Entry(name: "My shaders", step: .shaders, others: "anime4k glsl upscaling"),
        Entry(name: "Smoother motion", step: .picture, others: "interpolation frames fps judder"),
        Entry(name: "Black bars", step: .picture, others: "letterbox crop zoom"),
        Entry(name: "Ordinary films in HDR", step: .picture, others: "sdr to hdr brighter"),
        Entry(name: "HDR training frames", step: .hdrFrames, others: "sdr hdr dataset npz frames train ai collect"),
        Entry(name: "Fine-tune the presets", step: .picture, others: "sharpness grain contrast"),
        Entry(name: "Shaders on Dolby Vision", step: .picture, others: "anime4k"),
        Entry(name: "Dolby Vision from 4K Blu-rays", step: .picture, others: "profile 7 extra layer fel remux"),
        Entry(name: "HDR in mpv", step: .picture, others: "tone mapping"),
    ]
    private static let sound = [
        Entry(name: "Louder", step: .sound, others: "boost volume"),
        Entry(name: "Sound delay", step: .sound, others: "sync lips bluetooth headphones"),
        Entry(name: "Spatial audio for stereo", step: .sound, others: "surround headphones airpods atmos"),
        Entry(name: "Natural voices at other speeds", step: .sound, others: "pitch"),
    ]
    private static let subtitles = [
        Entry(name: "Size of the subtitles", step: .subtitles, others: "larger smaller captions"),
        Entry(name: "Height of the subtitles", step: .subtitles, others: "position place up down captions"),
        Entry(name: "Letters and colours", step: .letters, others: "font outline shadow background captions subtitles style"),
        Entry(name: "Subtitles for anime", step: .animeSubtitles, others: "style font"),
        Entry(name: "Fit their timing to the film", step: .subtitles, others: "sync delay subtitles"),
        Entry(name: "Brightness over HDR", step: .subtitles, others: "dim white subtitles"),
        Entry(name: "Those with a look of their own", step: .subtitles, others: "ass styled signs subtitles"),
    ]
    private static let rest = [
        Entry(name: "Only on Wi-Fi", step: .downloads, others: "downloads mobile data cellular"),
        Entry(name: "Keep the next episodes ready", step: .downloads, others: "smart downloads automatic"),
        Entry(name: "Always leave free", step: .downloads, others: "storage space gb full"),
        Entry(name: "Remove all downloads", step: .downloads, others: "delete storage space"),
        Entry(name: "Widgets on the Home Screen", step: .widgets, others: "lock screen control centre desktop continue watching new episodes"),
        Entry(name: "New episodes", step: .notices, others: "notifications alerts reminders"),
        Entry(name: "Finished downloads", step: .notices, others: "notifications alerts"),
        Entry(name: "Metacritic, Rotten Tomatoes and IMDb", step: .ratings, others: "scores mdblist key"),
        Entry(name: "Opens until", step: .version, others: "signing expires certificate"),
        Entry(name: "Crashes", step: .version, others: "reports freeze bug"),
        Entry(name: "Acknowledgements", step: .acknowledgements, others: "licences open source credits"),
    ]

    #if os(macOS)
    private static let mac = [Entry(name: "Check for updates", step: .version, others: "newer version upgrade automatic")]
    #else
    private static let mac: [Entry] = []
    #endif

    /// Those whose own name fits come before those that are called something like it.
    static func find(_ text: String) -> [Entry] {
        let typed = SearchName(text)
        guard !typed.plain.isEmpty else { return [] }
        let ranked = all.enumerated().compactMap { place, entry -> (rank: Int, place: Int, entry: Entry)? in
            if let fit = SearchName(entry.name).fit(typed) { return (-1 - fit.rawValue, place, entry) }
            // Every word is in one of the two, or in the name of the page.
            return SearchName("\(entry.name) \(entry.others) \(page(entry.step).name)").fit(typed) == nil ? nil : (0, place, entry)
        }
        return ranked.sorted { ($0.rank, $0.place) < ($1.rank, $1.place) }.map(\.entry)
    }
}
