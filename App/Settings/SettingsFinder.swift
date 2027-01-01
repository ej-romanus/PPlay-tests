import Foundation

/// Every setting by its name, for finding one without knowing which page it is on.
enum SettingsFinder {
    struct Entry: Identifiable, Equatable {
        /// As its own page has it, or clearer where that says too little by itself.
        var name: String
        var step: SettingsStep
        /// What else someone may call it, in English. scripts/words.py has it as a sentence with the sense "search", in which every
        /// other language has everyday words of its own and not a translation.
        var others = ""

        var id: String { "\(name)\n\(step)" }
    }

    static func page(_ step: SettingsStep) -> (name: String, icon: Icon) {
        switch step {
        case .account: (tr("Account"), .user)
        case .letterboxd, .letterboxdFilms: (tr("Letterboxd"), .eye)
        case .addons, .shop, .addon: (tr("Add-ons"), .puzzle)
        case .appearance: (tr("Appearance"), .palette)
        case .homeRows: (tr("Home"), .home)
        case .playback: (tr("Playback"), .film)
        case .buttons: (tr("Player buttons"), .grip)
        case .languages: (tr("Languages"), .globe)
        case .picture, .shaders: (tr("Picture"), .picture)
        case .sound: (tr("Sound"), .sound)
        case .subtitles, .animeSubtitles, .letters, .animeLetters: (tr("Subtitles"), .subs)
        case .ratings: (tr("Ratings"), .stats)
        case .downloads: (tr("Downloads"), .drop)
        case .widgets: (tr("Widgets and Spotlight"), .rows)
        case .notices: (tr("Notifications"), .bell)
        case .link: (tr("Open a link or file"), .link)
        case .share: (tr("Share PPlay"), .send)
        case .copy: (tr("Copy your settings"), .doc)
        case .tips: (tr("Tips"), .bolt)
        case .version, .hdrFrames, .acknowledgements, .licence: (tr("This version"), .info)
        }
    }

    static let all: [Entry] = pages + account + look + playing + sideways + languages + picture + sound + subtitles + rest + mac

    private static let pages = [SettingsStep.account, .letterboxd, .addons, .appearance, .homeRows, .playback, .buttons, .languages, .picture, .sound,
                                .subtitles, .ratings, .downloads, .widgets, .notices, .link, .copy, .share, .tips, .version].map { Entry(name: page($0).name, step: $0) }
    private static let account = [
        Entry(name: tr("Sign out"), step: .account, others: "log out leave"),
        Entry(name: tr("Sync with your account"), step: .account, others: "update refresh"),
        Entry(name: tr("Bring in all your films"), step: .letterboxd, others: "import diary"),
        Entry(name: tr("Find an add-on"), step: .shop, others: "addons catalogue install torrentio"),
    ]
    private static let look = [
        Entry(name: tr("Theme"), step: .appearance, others: "cinema blackout daylight drive-in ticket dark light mode colours design"),
        Entry(name: tr("Accent colour"), step: .appearance, others: "color tint pink"),
        Entry(name: tr("Posters"), step: .appearance, others: "size larger smaller"),
        Entry(name: tr("App icon"), step: .appearance, others: "logo"),
        Entry(name: tr("Preview titles"), step: .appearance, others: "pointer hover mouse trackpad card"),
        Entry(name: tr("What leads Home"), step: .homeRows, others: "at the top hero something new watching"),
        Entry(name: tr("Waiting in your library"), step: .homeRows, others: "row home"),
        Entry(name: tr("Coming this week"), step: .homeRows, others: "row home new episodes calendar upcoming"),
        Entry(name: tr("PPlay’s own rows"), step: .homeRows, others: "recommendations discover home"),
        Entry(name: tr("Not interested"), step: .homeRows, others: "hidden titles dislike suggest again block"),
        Entry(name: tr("Order of the rows"), step: .homeRows, others: "move hide sort lists home"),
    ]
    private static let playing = [
        Entry(name: tr("Skip buttons"), step: .playback, others: "seconds forward back 10 30"),
        Entry(name: tr("Intros"), step: .playback, others: "opening skip"),
        Entry(name: tr("Recaps"), step: .playback, others: "skip previously"),
        Entry(name: tr("Credits"), step: .playback, others: "skip outro ending"),
        Entry(name: tr("Rewind when you continue"), step: .playback, others: "rewind resume go back"),
        Entry(name: tr("Play the next one by itself"), step: .playback, others: "autoplay next episode automatic binge"),
        Entry(name: tr("Ask if you’re still there"), step: .playback, others: "still watching sleep"),
        Entry(name: tr("Hide spoilers"), step: .playback, others: "blur episodes"),
        Entry(name: tr("Preferred source"), step: .playback, others: "play starts with quality compatibility source best 4k"),
        Entry(name: tr("On mobile data"), step: .playback, others: "cellular limit gb"),
        Entry(name: tr("Which player"), step: .playback, others: "mpv apple engine"),
        Entry(name: tr("Leave a source that stalls"), step: .playback, others: "buffering slow"),
        Entry(name: tr("Pictures on the timeline"), step: .playback, others: "thumbnails preview scrubbing"),
        Entry(name: tr("Brightness and volume by swiping"), step: .playback, others: "swipe up or down gestures touch"),
        Entry(name: tr("Hold for double speed"), step: .playback, others: "2x fast gestures touch"),
    ]
    #if os(iOS)
    /// Only an iPhone has that.
    private static let sideways = Device.canHavePointer ? [] : [Entry(name: tr("Films open sideways"), step: .playback, others: "landscape rotation lock turn")]
    #else
    private static let sideways: [Entry] = []
    #endif
    private static let languages = [
        Entry(name: tr("Language of PPlay"), step: .languages, others: "english translation app deutsch español français italiano português"),
        Entry(name: tr("Audio language"), step: .languages, others: "play films in dub sound"),
        Entry(name: tr("Original language instead of a dub"), step: .languages, others: "audio dubbed"),
        Entry(name: tr("Japanese for anime"), step: .languages, others: "audio sub dub"),
        Entry(name: tr("Show subtitles"), step: .languages, others: "show them captions always never on off"),
        Entry(name: tr("Language of the subtitles"), step: .languages, others: "captions translation"),
        Entry(name: tr("For the hard of hearing"), step: .languages, others: "subtitles captions sdh cc deaf"),
        Entry(name: tr("Find missing ones by itself"), step: .languages, others: "subtitles opensubtitles automatic"),
        Entry(name: tr("Subtitles after skipping back"), step: .languages, others: "what did they say"),
        Entry(name: tr("Subtitles while the sound is off"), step: .languages, others: "mute muted"),
    ]
    private static let picture = [
        Entry(name: tr("Usual picture"), step: .picture, others: "films start with preset sharper cleaner anime4k shaders upscaling"),
        Entry(name: tr("My shaders"), step: .shaders, others: "anime4k glsl upscaling"),
        Entry(name: tr("Smoother motion"), step: .picture, others: "interpolation frames fps judder"),
        Entry(name: tr("Upscale anime"), step: .picture, others: "upscaling enlarge sharper lines cartoon bold bolder soft softer"),
        Entry(name: tr("Size of the picture"), step: .picture, others: "4k uhd 2160p 1080p sharp hdr10 dolby vision downscale upscale enlarge"),
        Entry(name: tr("Black bars"), step: .picture, others: "letterbox crop zoom"),
        Entry(name: tr("Contrast"), step: .picture, others: "room you watch in dark light gamma bt.1886 2.4 black washed out"),
        Entry(name: tr("Film grain"), step: .picture, others: "noise texture smooth compression"),
        Entry(name: tr("Ordinary films in HDR"), step: .picture, others: "strength sdr to hdr brighter"),
        Entry(name: tr("Fine-tune the presets"), step: .picture, others: "sharpness grain contrast"),
        Entry(name: tr("Shaders on Dolby Vision"), step: .picture, others: "anime4k"),
        Entry(name: tr("Dolby Vision from 4K Blu-rays"), step: .picture, others: "profile 7 extra layer fel remux"),
        Entry(name: tr("HDR in mpv"), step: .picture, others: "hdr films in mpv tone mapping"),
    ]
    private static let sound = [
        Entry(name: tr("Louder"), step: .sound, others: "boost volume"),
        Entry(name: tr("Audio delay"), step: .sound, others: "sound sync lips bluetooth headphones"),
        Entry(name: tr("Spatial audio for stereo"), step: .sound, others: "surround headphones airpods atmos"),
        Entry(name: tr("Natural voices at other speeds"), step: .sound, others: "pitch"),
    ]
    private static let subtitles = [
        Entry(name: tr("Size of the subtitles"), step: .subtitles, others: "larger smaller captions"),
        Entry(name: tr("Height of the subtitles"), step: .subtitles, others: "position place up down captions"),
        Entry(name: tr("Letters and colours"), step: .letters, others: "font outline shadow background captions subtitles style"),
        Entry(name: tr("Subtitles for anime"), step: .animeSubtitles, others: "style font"),
        Entry(name: tr("Fit their timing to the film"), step: .subtitles, others: "sync delay subtitles"),
        Entry(name: tr("Hide sounds and names"), step: .subtitles, others: "sdh cc brackets speakers noises music subtitles"),
        Entry(name: tr("Brightness over HDR"), step: .subtitles, others: "dim white subtitles"),
        Entry(name: tr("Styled subtitles"), step: .subtitles, others: "ass styled signs subtitles"),
    ]
    private static let rest = [
        Entry(name: tr("Only on Wi-Fi"), step: .downloads, others: "downloads mobile data cellular"),
        Entry(name: tr("Keep the next episodes ready"), step: .downloads, others: "smart downloads automatic"),
        Entry(name: tr("Take smaller files"), step: .downloads, others: "size of downloads quality storage 1080p"),
        Entry(name: tr("Always leave free"), step: .downloads, others: "storage space gb full"),
        Entry(name: tr("Remove all downloads"), step: .downloads, others: "delete storage space"),
        Entry(name: tr("Invite a friend"), step: .share, others: "send tell recommend add-ons link"),
        Entry(name: tr("Widgets on the Home Screen"), step: .widgets, others: "lock screen control centre desktop continue watching new episodes"),
        Entry(name: tr("Your titles in Spotlight"), step: .widgets, others: "siri search library find device"),
        Entry(name: tr("New episodes"), step: .notices, others: "notifications alerts reminders"),
        Entry(name: tr("Finished downloads"), step: .notices, others: "notifications alerts"),
        Entry(name: tr("Metacritic, Rotten Tomatoes and IMDb"), step: .ratings, others: "scores mdblist key"),
        Entry(name: tr("Gestures and shortcuts"), step: .tips, others: "help touch keyboard how to manual"),
        Entry(name: tr("Opens until"), step: .version, others: "signing expires certificate"),
        Entry(name: tr("Crashes"), step: .version, others: "reports freeze bug"),
        Entry(name: tr("Acknowledgements"), step: .acknowledgements, others: "licences open source credits"),
    ]

    /// Only for whoever trains the HDR look, so it is in English.
    private static let toolWords = "sdr hdr dataset npz frames train ai collect"
    private static let tool = Entry(name: "HDR training frames", step: .hdrFrames, others: toolWords)

    #if os(macOS)
    private static let mac = [Entry(name: tr("Check for updates"), step: .version, others: "newer version upgrade automatic")]
    #else
    private static let mac: [Entry] = []
    #endif

    private static let index = Index(all + [tool]) { AppLanguage.isEnglish ? nil : AppLanguage.find("\($0)#search") }

    static func find(_ text: String, showsTool: Bool = false) -> [Entry] { index.find(text).filter { showsTool || $0 != tool } }

    /// All of them, ready to be compared with what the viewer types.
    struct Index {
        private let known: [(entry: Entry, name: SearchName, all: SearchName)]

        /// - Parameter own: the everyday words of the viewer's language for the English ones.
        init(_ entries: [Entry], own: (String) -> String?) {
            known = entries.map { ($0, SearchName($0.name), SearchName([$0.name, own($0.others) ?? "", $0.others, page($0.step).name].joined(separator: " "))) }
        }

        /// Those whose own name fits come before those that are called something like it.
        func find(_ text: String) -> [Entry] {
            let typed = SearchName(text)
            guard !typed.plain.isEmpty else { return [] }
            // Chinese and Japanese have no gaps between words, and Korean joins small words to them.
            let isInside = typed.plain.unicodeScalars.contains { (0x3040...0x9FFF).contains($0.value) || (0xAC00...0xD7AF).contains($0.value) }
            let ranked = known.enumerated().compactMap { place, one -> (rank: Int, place: Int, entry: Entry)? in
                if let fit = one.name.fit(typed) { return (-1 - fit.rawValue, place, one.entry) }
                if isInside, one.name.plain.contains(typed.plain) { return (-1, place, one.entry) }
                // Every word is in one of the two, or in the name of the page.
                return one.all.fit(typed) != nil || isInside && one.all.plain.contains(typed.plain) ? (0, place, one.entry) : nil
            }
            return ranked.sorted { ($0.rank, $0.place) < ($1.rank, $1.place) }.map(\.entry)
        }
    }
}
