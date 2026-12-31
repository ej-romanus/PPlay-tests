import Foundation
import Testing
@testable import PPlay

@MainActor struct NewVersionTests {
    private final class Page {
        var tags = [1397]
        var fails = false
        var asked = 0

        func answer(_ address: URL) throws -> Data {
            asked += 1
            if fails { throw URLError(.notConnectedToInternet) }
            return Data("[\(tags.map { "{\"ref\": \"refs/tags/ipad-\($0)\", \"url\": \"x\"}" }.joined(separator: ","))]".utf8)
        }
    }

    private let defaults: UserDefaults
    private let page = Page()
    private let start = Date(timeIntervalSince1970: 1_800_000_000)

    init() throws { defaults = try #require(UserDefaults(suiteName: "NewVersionTests \(UUID())")) }

    private func news(own: Int) -> NewVersion { NewVersion(defaults: defaults, own: own) { [page] address in try await MainActor.run { try page.answer(address) } } }

    @Test func aHigherNumberIsNews() async {
        let news = news(own: 1397)
        #expect(!news.isNewer)
        page.tags = [1397, 1500, 1450]
        await news.look(now: start)
        #expect(news.number == 1500 && news.isNewer && news.isNews)
        #expect(news.page.absoluteString == "https://github.com/ej-romanus/PPlay-mac/releases/tag/ipad-1500")
        news.dismiss()
        #expect(news.isNewer && !news.isNews)
        // Until the one after that, also when the app was closed.
        page.tags = [1500, 1600]
        let later = self.news(own: 1397)
        #expect(!later.isNews)
        await later.look(again: true, now: start)
        #expect(later.isNews)
    }

    /// Whoever has PPlay from its maker is ahead of the page, and Xcode's own builds have no number.
    @Test(arguments: [1501, 1500, 0]) func othersHearNothing(own: Int) async {
        let news = news(own: own)
        page.tags = [1500]
        await news.look(now: start)
        #expect(!news.isNewer && !news.isNews)
    }

    @Test func itLooksOnceADay() async {
        let news = news(own: 1397)
        await news.look(now: start)
        await news.look(now: start + 3600)
        #expect(page.asked == 1)
        await news.look(again: true, now: start + 3600)
        await news.look(now: start + 100_000)
        #expect(page.asked == 3)
        // The clock was set back.
        await news.look(now: start)
        #expect(page.asked == 4)
        page.fails = true
        await news.look(now: start + 200_000)
        await news.look(now: start + 200_001)
        #expect(page.asked == 6)
    }

    @Test func aFailureIsNotTakenForTheNewestOne() async {
        let news = news(own: 1397)
        #expect(await news.look(again: true, now: start) == NewVersion.Outcome.none)
        page.tags = [1500]
        #expect(await news.look(again: true, now: start) == .newer)
        page.fails = true
        #expect(await news.look(again: true, now: start) == .failed)
    }

    @Test func aVersionThatWasTakenBackIsNoLongerOffered() async {
        let news = news(own: 1397)
        page.tags = [1500]
        await news.look(now: start)
        page.tags = []
        await news.look(again: true, now: start)
        #expect(news.number == NewVersion.first && !news.isNewer)
    }

    @Test(arguments: [("[]", 0), ("nonsense", nil), ("{\"message\": \"rate limit\"}", nil), ("[{\"ref\": \"refs/tags/build-9\"}, {\"ref\": \"refs/tags/ipad-x\"}]", 0)] as [(String, Int?)])
    func strangeAnswers(text: String, number: Int?) { #expect(NewVersion.newest(in: Data(text.utf8)) == number) }
}
