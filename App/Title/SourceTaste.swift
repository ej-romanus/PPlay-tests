import Foundation

/// What Play goes for among the sources of a title. Saved, and the same for every title.
enum SourceAim: String, CaseIterable {
    /// The best picture and sound there is, however large the file.
    case quality
    /// Starts soon and plays on without stops: light, and decoded by the hardware.
    case compatibility

    static let key = "SourceAim"
    static var saved: SourceAim { UserDefaults.standard.string(forKey: key).flatMap(SourceAim.init(rawValue:)) ?? .quality }

    var name: String {
        switch self {
        case .quality: tr("Best quality")
        case .compatibility: tr("Best compatibility")
        }
    }
}

/// How the sources of one title are put in order.
struct SourceTaste: Equatable {
    var aim: SourceAim
    /// The one used last goes before all others.
    var keepsLast = false
    /// For an anime, the copies that SeaDex recommends. They lead when the aim is quality.
    var advice: ReleaseAdvice?
    /// On mobile data. What goes past it comes after everything else.
    var limit = DataLimit.none
    /// What it should be, so that a file of another series isn't taken for it.
    var film: WantedFile?
    /// The languages that the viewer can follow it in: its own, and the one that films start in for them. Empty when the first isn't known.
    var tongues: Set<String> = []
    /// What was tried already and didn't play.
    var givenUp = GivenUp()
    /// The size of the file that didn't arrive fast enough. A clearly smaller one takes over, in the same resolution if there is one.
    var tooLarge: Int64?
    /// It goes onto the device. So it plays without a connection, and the larger of two copies that are alike is the better one.
    var isKept = false
    /// The largest file there is room for on the device, where a light one doesn't have the resolution.
    var room: Int64 = 0
    /// A larger one isn't light any more. Among those of one resolution it comes after the others when the aim is compatibility.
    var light: Int64 = 25 << 30
    /// The viewer wants no larger files on the device. Those come after all others, whatever their resolution.
    var cap: Int64?

    /// - Parameters:
    ///   - video: the film or episode that it is about, if it isn't the title's own.
    ///   - details: the title's, once they are here.
    @MainActor static func saved(for title: TitleRef, video: String? = nil, aim: SourceAim = .saved, details: Title.Details? = nil) -> SourceTaste {
        let played = video ?? title.video ?? title.id, advice = AnimeAdvice.shared.known(for: played), countries = details?.countries ?? []
        let genres = Set((details?.genres ?? []).map { $0.lowercased() })
        let isAnime = advice != nil || title.type == "anime" || AnimeNumber(played)?.site.isForAnime == true || genres.contains("anime")
            || genres.contains("animation") && Origin.languages(of: countries).first == "ja"
        return SourceTaste(aim: aim, keepsLast: KeptSources.has(title.id) || KeptSources.hasLately(played), advice: advice,
                           limit: DearData.shared.limit, film: WantedFile(title, video: video ?? title.video, release: details?.release),
                           tongues: tongues(countries: countries, isAnime: isAnime),
                           tooLarge: SlowSizes.of(title.id))
    }

    static func tongues(countries: [String], isAnime: Bool, sound: String? = PlaybackSettings.sound(),
                        wantsJapaneseAnime: Bool = PlaybackSettings.wantsJapaneseAnime()) -> Set<String> {
        let own = Origin.languages(of: countries)
        // Its catalogue mostly leaves the country out.
        if isAnime, wantsJapaneseAnime, own.isEmpty || own.contains("ja") { return ["ja"] }
        return own.isEmpty ? [] : Set(own + [sound].compactMap { $0 })
    }
}

/// The files of one film that were tried and didn't play. Several add-ons can have the same file, and an add-on that is asked again
/// can have another name for it.
struct GivenUp: Equatable {
    private var times: [String: Int] = [:]
    /// So many files never showed a picture.
    private(set) var dead = 0
    /// Those, with the add-on that gave each.
    private var places: Set<String> = []

    /// It never showed a picture.
    mutating func died(_ choice: SourceChoice) {
        if times[choice.fileKey] == nil { dead += 1 }
        times[choice.fileKey, default: 0] += 1
        places.insert(Self.place(choice))
    }

    func hasDied(_ choice: SourceChoice) -> Bool { !places.isEmpty && places.contains(Self.place(choice)) }

    /// The viewer didn't want it, so nobody else's copy of it either.
    mutating func wasLeft(_ choice: SourceChoice) { times[choice.fileKey] = 2 }

    /// 0 for one that is worth a try. 1 where another add-on's link to the same file may work, and 2 where nothing speaks for it.
    func level(of choice: SourceChoice) -> Int {
        guard !times.isEmpty, let times = times[choice.fileKey] else { return 0 }
        return times > 1 || hasDied(choice) ? 2 : 1
    }

    private static func place(_ choice: SourceChoice) -> String { choice.addon + "\n" + choice.fileKey }
}

/// The titles that stay with the source they were played from last, and a series with its like for the next episode: the
/// viewer picked it, or left the one before it. What Play found by itself isn't kept, so a better one can take over.
enum KeptSources {
    private static let key = "KeptSources"
    private static var titles: [String] { UserDefaults.standard.stringArray(forKey: key) ?? [] }

    static func has(_ title: String) -> Bool { titles.contains(title) }

    static func set(_ title: String, _ isKept: Bool) {
        let before = titles
        guard isKept || before.contains(title) else { return }
        let others = before.filter { $0 != title }
        UserDefaults.standard.set(isKept ? others.suffix(299) + [title] : others, forKey: key)
        if isKept != before.contains(title) { change() }
    }

    /// Goes up with every change, for the lists that have to be sorted again.
    static let changeKey = "KeptSourcesChange"
    fileprivate static func change() { UserDefaults.standard.set(UserDefaults.standard.integer(forKey: changeKey) &+ 1, forKey: changeKey) }

    // MARK: For a day

    private static let dayKey = "SourcesOfToday"
    private static let day: TimeInterval = 24 * 60 * 60

    /// The better source of this film or episode didn't open. Whoever goes on with it soon gets what did, without waiting for the
    /// other one again. By tomorrow that one may be back, and the next episode's is another file anyway.
    static func setLately(_ video: String, now: Date = Date()) {
        var times = lately(now)
        times[video] = now.timeIntervalSince1970
        UserDefaults.standard.set(times, forKey: dayKey)
        change()
    }

    static func hasLately(_ video: String, now: Date = Date()) -> Bool { lately(now)[video] != nil }

    private static func lately(_ now: Date) -> [String: Double] {
        let times = UserDefaults.standard.dictionary(forKey: dayKey) as? [String: Double] ?? [:]
        return times.filter { abs(now.timeIntervalSince1970 - $0.value) < day }
    }

    /// The best one leads again, whatever was used before.
    static func free(_ title: String, video: String) {
        SlowSizes.set(title, nil)
        var times = lately(Date())
        if times.removeValue(forKey: video) != nil {
            UserDefaults.standard.set(times, forKey: dayKey)
            change()
        }
        set(title, false)
    }
}

/// How large the file was that came too slowly, by the title. The connection is another one tomorrow, so it is forgotten after a day.
enum SlowSizes {
    private static let key = "SlowSizes"
    private static let day: TimeInterval = 24 * 60 * 60

    static func of(_ title: String, now: Date = Date()) -> Int64? { sizes(now)[title]?.first.map { Int64($0) } }

    static func set(_ title: String, _ size: Int64?, now: Date = Date()) {
        var sizes = sizes(now)
        guard size != nil || sizes[title] != nil else { return }
        sizes[title] = size.map { [Double($0), now.timeIntervalSince1970] }
        UserDefaults.standard.set(sizes, forKey: key)
        KeptSources.change()
    }

    private static func sizes(_ now: Date) -> [String: [Double]] {
        let all = UserDefaults.standard.dictionary(forKey: key) as? [String: [Double]] ?? [:]
        return all.filter { $0.value.count == 2 && abs(now.timeIntervalSince1970 - $0.value[1]) < day }
    }
}
