import Foundation
import Testing
@testable import PPlay

struct LanguageTests {
    private func said(_ sentence: Sentence, in words: [String: String], _ language: String) -> String {
        sentence.text(find: { words[$0] }, form: { AppLanguage.form(of: $0, in: language) })
    }

    @Test func aSentenceStaysInEnglishUntilItIsTranslated() {
        let title = "100% %@"
        #expect(said("Because you watched \(title)", in: [:], "de") == "Because you watched 100% %@")
        #expect(said("Made in \(2026), 5% of \(3)", in: [:], "de") == "Made in 2026, 5% of 3")
        #expect(said("Try again, 100%", in: [:], "de") == "Try again, 100%")
        #expect(said("Try again", in: ["Try again": "Nochmal versuchen"], "de") == "Nochmal versuchen")
    }

    @Test func aTranslationHasItsOwnOrder() {
        #expect(said("\("Dune") from \("HBO")", in: ["%@ from %@": "%2$@の%1$@"], "ja") == "HBOのDune")
        #expect(said("\(5)% of \("8 GB")", in: ["%@%% of %@": "%@ %% von %@"], "de") == "5 % von 8 GB")
    }

    @Test(arguments: [(1, "1 сезон"), (2, "2 сезона"), (4, "4 сезона"), (5, "5 сезонов"), (11, "11 сезонов"), (21, "21 сезон"), (112, "112 сезонов")])
    func russianHasThreeForms(number: Int, expected: String) {
        let words = ["%lld seasons": "%lld сезонов", "%lld seasons#one": "%lld сезон", "%lld seasons#few": "%lld сезона"]
        #expect(said("\(count: number) seasons", in: words, "ru") == expected)
    }

    @Test func languagesCountInTheirOwnWay() {
        #expect(AppLanguage.form(of: 0, in: "fr") == "one")
        #expect(AppLanguage.form(of: 0, in: "de") == nil)
        #expect(AppLanguage.form(of: 1, in: "ja") == nil)
        #expect(AppLanguage.form(of: 1, in: "pt-BR") == "one")
    }

    /// The tests run in English.
    @Test func theAppHasItsList() {
        #expect(tr("\(count: 1) seasons") == "1 season")
        #expect(tr("\(count: 2) seasons") == "2 seasons")
        #expect(tr("\(count: 1) episodes are missing") == "One episode is missing")
        #expect(tr(known: "Something new") == "Something new")
        #expect(tr(known: "") == "")
    }

    @Test func whatAddonsCallTheirListsStaysInEnglish() {
        #expect(HomeWords.row("Popular movies", type: "movie") == "Popular movies")
        #expect(HomeWords.row("Popular", type: "movie") == "Popular films")
        #expect(tr(known: "science fiction") == "science fiction")
        #expect(tr("\(20) left", "side") == "20 left")
    }

    /// Without it the system offers no other language for PPlay.
    @Test(arguments: ["es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"])
    func theAppHasEveryLanguage(language: String) throws {
        #expect(Bundle.main.localizations.contains(language))
        let folder = try #require(Bundle.main.path(forResource: language, ofType: "lproj"))
        let words = try #require(Bundle(path: folder))
        #expect(words.localizedString(forKey: "Settings", value: nil, table: nil) != "Settings")
        #expect(words.localizedString(forKey: "%lld seasons", value: nil, table: nil).contains("%lld"))
    }

    @Test(arguments: ["en", "es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"])
    @MainActor func thePlacesNeverLieOnWhatIsBesideThem(language: String) throws {
        let words = try #require(Bundle.main.path(forResource: language, ofType: "lproj").flatMap(Bundle.init(path:)))
        let names = ["Home", "Series", "Films", "Discover", "Library", "Calendar"].map { words.localizedString(forKey: $0, value: nil, table: nil) }
        for name in Theme.Name.allCases {
            Lettering.load(name)
            let widths = TopForm.widths(names, Theme(name))
            for width in [700.0, 744, 800, 834, 930, 1024, 1366] {
                for lead in [0.0, 60] {
                    let bar = width - 2 * 34, form = TopForm.fitting(width: bar, lead: lead, names: widths)
                    #expect((bar - form.row(widths)) / 2 >= lead + TopForm.corner, "\(language), \(name), \(width) points")
                }
            }
            #expect(!TopForm.fitting(width: 1366 - 68, lead: 0, names: widths).hasIcons)
        }
    }
}
