import XCTest

/// Every page, with a picture and Apple's own check of it.
final class PagesTaps: Taps {
    private static let titles = ["home", "title/series/\(series)", "title/movie/\(film)", "sources/series/\(series)", "library", "past", "search", "search/night",
                                 "discover", "calendar", "person/Q900/Marit_Oduya"]
    private static let settings = ["settings", "account", "appearance", "homerows", "playback", "buttons", "languages", "picture", "sound", "subtitles",
                                   "ratings", "downloads", "notices", "link", "copy", "version", "addons", "shop", "letterboxd"]

    func testPagesWithTitles() { check(Self.titles) }
    func testSettings() { check(Self.settings) }

    /// The largest words that everybody can choose, without the switch for even larger ones, and the largest of all.
    func testPagesWithLargeWords() { check(Self.titles, "large", ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXL"], for: [.textClipped, .hitRegion]) }
    func testSettingsWithLargeWords() { check(Self.settings, "large", ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXL"], for: [.textClipped, .hitRegion]) }

    func testPagesOnTheirSide() {
        XCUIDevice.shared.orientation = .landscapeLeft
        check(Self.titles + ["settings", "appearance", "downloads"], "side", for: [.textClipped, .hitRegion])
    }

    private func check(_ pages: [String], _ end: String = "", _ more: [String] = [], for kinds: XCUIAccessibilityAuditType = .all) {
        continueAfterFailure = true
        for (number, page) in pages.enumerated() {
            open(page, isFresh: number == 0, more)
            rest(number == 0 ? 9 : 5)
            let name = end.isEmpty ? page : "\(page)-\(end)"
            keepPicture(name)
            audit(name, for: kinds)
            XCTAssertEqual(app.state, .runningForeground, "\(name) stopped the app")
        }
    }
}
