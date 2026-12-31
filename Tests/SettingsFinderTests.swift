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
        // The names they had before.
        #expect(names("play starts with") == ["Preferred source"] && names("films start with") == ["Usual picture"])
    }

    @Test func theToolIsOnlyFoundWhereItIsShown() {
        #expect(!SettingsFinder.find("hdr").contains { $0.step == .hdrFrames } && names("npz").isEmpty)
        #expect(SettingsFinder.find("training", showsTool: true).map(\.step) == [.hdrFrames])
    }

    /// What someone types who has the app in this language, and where it leads. The first one is in the note for nothing found.
    @Test(arguments: [("es", ["oscuro": .appearance, "miniaturas": .playback, "doblaje": .languages]),
                      ("pt-BR", ["escuro": .appearance, "legenda": .languages, "dublagem": .languages]),
                      ("fr", ["sombre": .appearance, "doublage": .languages, "vignettes": .playback]),
                      ("de", ["dunkel": .appearance, "Untertitel aus": .languages, "lauter": .sound]),
                      ("it", ["scuro": .appearance, "sigla": .playback, "doppiaggio": .languages]),
                      ("ru", ["тёмная": .appearance, "заставка": .playback, "громче": .sound]),
                      ("tr", ["karanlık": .appearance, "jenerik": .playback, "dublaj": .languages]),
                      ("ja", ["暗い": .appearance, "吹き替え": .languages, "倍速": .playback]),
                      ("ko", ["어두운": .appearance, "더빙": .languages, "배속": .playback]),
                      ("zh-Hans", ["深色": .appearance, "配音": .languages, "倍速": .playback])] as [(String, [String: SettingsStep])])
    func everyLanguageHasItsOwnWords(language: String, typed: [String: SettingsStep]) throws {
        let folder = try #require(Bundle.main.path(forResource: language, ofType: "lproj")), words = try #require(Bundle(path: folder))
        let index = SettingsFinder.Index(SettingsFinder.all.map { entry in
            var entry = entry
            entry.name = words.localizedString(forKey: entry.name, value: nil, table: nil)
            return entry
        }) { words.localizedString(forKey: "\($0)#search", value: "", table: nil) }
        for (text, step) in typed { #expect(index.find(text).first?.step == step, "\(text) in \(language)") }
        let note = words.localizedString(forKey: "Try another word for it, such as “intro” or “captions”.", value: nil, table: nil)
        #expect(typed.keys.contains(where: note.contains))
    }
}
