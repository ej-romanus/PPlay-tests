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

    /// - Parameter video: the film or episode that it is about, if it isn't the title's own.
    @MainActor static func saved(for title: TitleRef, video: String? = nil, aim: SourceAim = .saved) -> SourceTaste {
        SourceTaste(aim: aim, keepsLast: KeptSources.has(title.id), advice: AnimeAdvice.shared.known(for: video ?? title.video ?? title.id),
                    limit: DearData.shared.limit, film: WantedFile(title, video: video ?? title.video))
    }
}

/// The titles that stay with the source they were played from last, and a series with its like for the next episode: the
/// viewer picked it, or the ones before it didn't play. What Play found by itself isn't kept, so a better one can take over.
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
}
