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
    /// The size of the file that didn't arrive fast enough. A clearly smaller one takes over, in the same resolution if there is one.
    var tooLarge: Int64?
    /// It goes onto the device. So it plays without a connection, and the larger of two copies that are alike is the better one.
    var isKept = false
    /// The largest file there is room for on the device, where a light one doesn't have the resolution.
    var room: Int64 = 0
    /// A larger one isn't light any more. Among those of one resolution it comes after the others when the aim is compatibility.
    var light: Int64 = 25 << 30

    /// - Parameter video: the film or episode that it is about, if it isn't the title's own.
    @MainActor static func saved(for title: TitleRef, video: String? = nil, aim: SourceAim = .saved) -> SourceTaste {
        SourceTaste(aim: aim, keepsLast: KeptSources.has(title.id) || KeptSources.hasLately(video ?? title.video ?? title.id),
                    advice: AnimeAdvice.shared.known(for: video ?? title.video ?? title.id),
                    limit: DearData.shared.limit, film: WantedFile(title, video: video ?? title.video))
    }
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
    }

    // MARK: For a day

    private static let dayKey = "SourcesOfToday"
    private static let day: TimeInterval = 24 * 60 * 60

    /// The better source of this film or episode didn't open. Whoever goes on with it soon gets what did, without waiting for the
    /// other one again. By tomorrow that one may be back, and the next episode's is another file anyway.
    static func setLately(_ video: String, now: Date = Date()) {
        var times = lately(now)
        times[video] = now.timeIntervalSince1970
        UserDefaults.standard.set(times, forKey: dayKey)
    }

    static func hasLately(_ video: String, now: Date = Date()) -> Bool { lately(now)[video] != nil }

    private static func lately(_ now: Date) -> [String: Double] {
        let times = UserDefaults.standard.dictionary(forKey: dayKey) as? [String: Double] ?? [:]
        return times.filter { abs(now.timeIntervalSince1970 - $0.value) < day }
    }
}
