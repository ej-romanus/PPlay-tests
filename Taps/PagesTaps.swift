import XCTest

/// Every page, with a picture and Apple's own check of it. That takes most of a minute for each, so what is asked for less often is
/// in `MorePagesTaps`, which only runs when it is named. "page:search page:settings" goes for those pages alone, in both.
class PagesTaps: Taps {
    static let titles = ["home", "title/series/\(series)", "title/movie/\(film)", "sources/series/\(series)", "library", "past", "search", "search/night",
                                 "discover", "calendar", "person/Q900/Marit_Oduya"]
    static let settings = ["settings", "account", "appearance", "homerows", "playback", "buttons", "languages", "picture", "sound", "subtitles",
                                   "ratings", "downloads", "notices", "link", "copy", "tips", "version", "addons", "shop", "letterboxd"]

    func testPagesWithTitles() { check(Self.titles) }
    func testSettings() { check(Self.settings) }

    /// Pages that somebody asked for, or `nil` for all of them.
    private static let wanted = ProcessInfo.processInfo.environment["PPLAY_PAGES"].map { Set($0.split(separator: " ").map(String.init)) }

    fileprivate func check(_ pages: [String], _ end: String = "", _ more: [String] = [], for kinds: XCUIAccessibilityAuditType = .all) {
        continueAfterFailure = true
        for (number, page) in pages.filter({ Self.wanted?.contains($0) ?? true }).enumerated() {
            open(page, isFresh: number == 0, more)
            rest(number == 0 ? 9 : 5)
            let name = end.isEmpty ? page : "\(page)-\(end)", began = Date()
            keepPicture(name)
            audit(name, for: kinds)
            note("\(name) | time | \(Int(-began.timeIntervalSinceNow)) s")
            XCTAssertEqual(app.state, .runningForeground, "\(name) stopped the app")
        }
    }
}

/// The same with very large words, and with the device on its side.
final class MorePagesTaps: PagesTaps {
    override func testPagesWithTitles() {}
    override func testSettings() {}

    /// The largest words that everybody can choose, without the switch for even larger ones, and the largest of all.
    func testPagesWithLargeWords() { check(Self.titles, "large", ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXL"], for: [.textClipped, .hitRegion]) }
    func testSettingsWithLargeWords() { check(Self.settings, "large", ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXL"], for: [.textClipped, .hitRegion]) }

    func testPagesOnTheirSide() {
        XCUIDevice.shared.orientation = .landscapeLeft
        check(Self.titles + ["settings", "appearance", "downloads"], "side", for: [.textClipped, .hitRegion])
    }
}

/// Writes down what VoiceOver would read on every page, in its order, with a picture beside it. Only runs when it is named.
final class ReadingTaps: PagesTaps {
    override func testPagesWithTitles() { read(Self.titles) }
    override func testSettings() { read(Self.settings) }

    private func read(_ pages: [String]) {
        continueAfterFailure = true
        for (number, page) in pages.enumerated() {
            guard let file = file("read-" + page + ".txt") else { return }
            open(page, isFresh: number == 0, ["-reads", file.path, "-assisted", "YES"])
            rest(number == 0 ? 14 : 9)
            keepPicture("read-" + page)
            XCTAssertEqual(app.state, .runningForeground, "\(page) stopped the app")
            let words = (try? String(contentsOf: file, encoding: .utf8)) ?? ""
            XCTAssert(words.contains("button"), "\(page) reads nothing")
            XCTAssertFalse(words.contains("NO NAME"), "\(page) has something without a name")
            guard page.hasPrefix("title/series"), let below = self.file("read-" + page + "-below.txt") else { continue }
            // The episodes are only made once they come near.
            app.swipeUp()
            app.swipeUp()
            rest(5)
            keepPicture("read-" + page + "-below")
            try? String(contentsOf: file, encoding: .utf8).write(to: below, atomically: true, encoding: .utf8)
        }
    }
}
