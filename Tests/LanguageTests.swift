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
}
