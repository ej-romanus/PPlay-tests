import XCTest

/// Every page, with a picture and Apple's own check of it. That takes most of a minute for each, so what is asked for less often is
/// in `MorePagesTaps`, which only runs when it is named. "page:search page:settings" goes for those pages alone, in both.
class PagesTaps: Taps {
    fileprivate static let titles = ["home", "title/series/\(series)", "title/movie/\(film)", "sources/series/\(series)", "library", "past", "search", "search/night",
                                 "discover", "calendar", "person/Q900/Marit_Oduya"]
    fileprivate static let settings = ["settings", "account", "appearance", "homerows", "playback", "buttons", "languages", "picture", "sound", "subtitles",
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
