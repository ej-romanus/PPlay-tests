import Foundation
import Testing
@testable import PPlay

struct SettingsFinderTests {
    private func names(_ text: String) -> [String] { SettingsFinder.find(text).map(\.name) }

    @Test func everythingIsThereOnce() {
        #expect(Set(SettingsFinder.all.map(\.id)).count == SettingsFinder.all.count)
        for entry in SettingsFinder.all { #expect(SettingsFinder.find(entry.name).first?.name == entry.name) }
    }

    @Test func aSettingIsFoundByWhatSomeoneCallsIt() {
        #expect(names("theme").first == "Theme" && names("sound").first == "Sound")
        #expect(names("intro") == ["Openings"])
        #expect(names("autoplay") == ["Play the next one by itself"])
        #expect(names("anime4k").contains("My shaders") && names("captions").contains("Letters and colours"))
        #expect(names("log out") == ["Sign out"])
        #expect(names("subtitles size").first == "Size of the subtitles")
        #expect(names("  ").isEmpty && names("xylophone").isEmpty)
    }
}
