import Foundation
import Testing
@testable import PPlay

struct SettingsFileTests {
    private func defaults() -> UserDefaults { UserDefaults(suiteName: "SettingsFileTests-\(UUID().uuidString)")! }

    @Test func settingsGoToAnotherDevice() throws {
        let one = defaults(), other = defaults()
        one.set("ticket", forKey: "Theme")
        one.set(15, forKey: PlaybackSettings.Key.skipStep)
        one.set(false, forKey: "DownloadsOnlyWiFi")
        one.set(true, forKey: PictureSettings.Key.anime)
        one.set(AnimeLines.bolder.rawValue, forKey: PictureSettings.Key.animeLines)
        HomeOrder(ids: ["b", "a"], hidden: ["c"]).save(to: one)
        // What nobody else has to know.
        one.set(["a film"], forKey: "RecentSearches")
        other.set(true, forKey: PlaybackSettings.Key.hidesSpoilers)
        other.set(["another film"], forKey: "RecentSearches")

        let file = try #require(SettingsFile.write(from: one))
        #expect(!String(decoding: file, as: UTF8.self).contains("a film"))
        try SettingsFile.read(file, into: other)
        #expect(other.string(forKey: "Theme") == "ticket" && other.integer(forKey: PlaybackSettings.Key.skipStep) == 15)
        #expect(other.object(forKey: "DownloadsOnlyWiFi") as? Bool == false)
        #expect(other.object(forKey: PictureSettings.Key.anime) as? Bool == true && other.integer(forKey: PictureSettings.Key.animeLines) == 1)
        #expect(HomeOrder(from: other) == HomeOrder(ids: ["b", "a"], hidden: ["c"]))
        #expect(!other.bool(forKey: PlaybackSettings.Key.hidesSpoilers), "the first device didn't have it on")
        #expect(other.stringArray(forKey: "RecentSearches") == ["another film"])
    }

    @Test func anotherFileChangesNothing() throws {
        let other = defaults()
        other.set("ticket", forKey: "Theme")
        let list = try PropertyListSerialization.data(fromPropertyList: ["Theme": "x"], format: .xml, options: 0)
        for file in [Data(), Data("text".utf8), list] {
            #expect(throws: SettingsFile.Unreadable.self) { try SettingsFile.read(file, into: other) }
        }
        #expect(other.string(forKey: "Theme") == "ticket")
    }
}
