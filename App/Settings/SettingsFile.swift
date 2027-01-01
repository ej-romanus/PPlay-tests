import Foundation
import UniformTypeIdentifiers

/// The viewer's settings as a file, to have the same ones on another device or to keep them safe.
enum SettingsFile {
    struct Unreadable: LocalizedError {
        var errorDescription: String? { tr("This isn’t a file with settings from PPlay.") }
    }

    static let type = UTType.propertyList

    /// Only these leave the device. Links, searches and what was watched stay out of it, and so does what fits one device only.
    static let names: Set<String> = {
        typealias Play = PlaybackSettings.Key
        typealias Picture = PictureSettings.Key
        return ["Theme", "Accent", "PosterSize", Glances.key, "Player", "TimelineShowsLength", PlayerButtons.key, HomeOrder.key, SourceAim.key, DataLimit.key, LibraryOrder.key,
                "DownloadsOnlyWiFi", "DownloadsAhead", "DownloadsSpare", "DownloadsSmaller", Spotlight.key,
                Play.skipStep, Play.goesBack, Play.openings, Play.recaps, Play.credits, Play.playsNext, Play.asksAfter, Play.hidesSpoilers, Play.sound,
                Play.japaneseAnime, Play.prefersOriginal, Play.subtitles, Play.showsSubtitles, Play.findsSubtitles, Play.wantsSounds, Play.pictures, Play.subtitlesAfterSkip,
                Play.subtitleSeconds, Play.subtitlesWhileMuted, Play.changesSource, Play.swipesForLevels, Play.holdsForSpeed, Play.opensSideways,
                Picture.preset, Picture.motion, Picture.steps, Picture.dolby, Picture.easesOff, Picture.secondLayer, Picture.lift, Picture.glow, Picture.bars, Picture.room, Picture.sharpHDR, Picture.grain, Picture.anime, Picture.animeLines, Picture.hdr,
                SoundSettings.voicesKey, SubtitleSettings.key, SubtitleSettings.fitsKey, SubtitleSettings.hidesSoundsKey, SubtitleSettings.animeKey, SubtitleSettings.animeDiffersKey]
    }()

    private static let mark = "PPlay settings"

    static func write(from defaults: UserDefaults = .standard) -> Data? {
        let settings = names.reduce(into: [String: Any]()) { $0[$1] = defaults.object(forKey: $1) }
        return try? PropertyListSerialization.data(fromPropertyList: [mark: 1, "settings": settings] as [String: Any], format: .xml, options: 0)
    }

    /// What the file says nothing about goes back to how it is without a setting, so that both devices are the same after it.
    static func read(_ file: Data, into defaults: UserDefaults = .standard) throws {
        guard let list = try? PropertyListSerialization.propertyList(from: file, format: nil) as? [String: Any], list[mark] != nil,
              let settings = list["settings"] as? [String: Any] else { throw Unreadable() }
        for name in names { if let value = settings[name] { defaults.set(value, forKey: name) } else { defaults.removeObject(forKey: name) } }
    }

    /// For sharing it.
    static func export(to folder: URL = .temporaryDirectory) -> URL? {
        let file = folder.appending(path: "PPlay settings.plist")
        guard let data = write(), (try? data.write(to: file, options: .atomic)) != nil else { return nil }
        return file
    }

    /// Takes over a file that the viewer picked. What reads its settings only once hears of them here.
    @MainActor static func take(_ file: URL) throws {
        let isScoped = file.startAccessingSecurityScopedResource()
        defer { if isScoped { file.stopAccessingSecurityScopedResource() } }
        try read(Data(contentsOf: file))
        Look.shared.readAgain()
        Downloads.shared.readAgain()
        HomeShelf.shared.arrange(HomeOrder(from: .standard))
    }
}
