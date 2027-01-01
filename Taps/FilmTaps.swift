import XCTest

/// A film with everything a viewer does to it: each panel over it, another one after it, away from the app and back. What stopped the app
/// on an iPad passed every other test, because those look at one part at a time.
final class FilmTaps: Taps {
    private static let playsSeries = "play/series/\(series)", playsFilm = "play/movie/\(film)"
    /// The controls don't go by themselves. On a Mac that others use too, a tap can take longer than they stay.
    private static let stays = ["-stays", "YES"]

    /// Everything that can lie over a film, by the names in PlayerPanels.swift.
    private static let panels = ["speed", "tracks", "sound", "findSubtitles", "secondSubtitles", "timing", "moveSubtitles", "letters", "episodes", "more", "sleep",
                                 "picture", "morePicture", "colours", "shaders", "trial", "steps", "kept", "chapters", "moment", "upNext", "buttons"]

    /// The first half and the second, so that two Macs can share them.
    func testPanelsOverAFilm() { look(at: Self.panels.prefix(11)) }
    func testMorePanelsOverAFilm() { look(at: Self.panels.dropFirst(11)) }

    private func look(at panels: ArraySlice<String>) {
        continueAfterFailure = true
        for (number, panel) in panels.enumerated() {
            open(Self.playsSeries, isFresh: number == 0, ["-panel", panel])
            see(button("Close"), within: 60, "the way out of \(panel)")
            // What it opens has a way out as well, and says "Opening 4K from …".
            XCTAssert(soon(within: 40) { !self.anything(with: "Opening ").exists }, "the film below \(panel) never plays")
            rest(2)
            keepPicture("film-\(panel)")
            XCTAssertEqual(app.state, .runningForeground, "\(panel) stopped the app")
        }
    }

    /// Across the screen, against a side and by a corner. The film's own lines then stand where the box was.
    func testSubtitlesGoAnywhere() {
        open(Self.playsSeries, isFresh: true, ["-panel", "moveSubtitles", "-Player", "apple"] + Self.stays)
        let box = app.descendants(matching: .any)["Where subtitles stand"].firstMatch
        see(box, within: 60, "the line that stands for the subtitles")
        rest(3)
        // Another run may have left them somewhere.
        if button("Reset size and place").exists { button("Reset size and place").tap(); rest(1) }
        keepPicture("subtitles-usual")
        func drag(from: CGVector, to: CGVector) {
            let start = box.coordinate(withNormalizedOffset: from), screen = app.coordinate(withNormalizedOffset: .zero)
            let size = app.frame.size, frame = box.frame
            let end = screen.withOffset(CGVector(dx: size.width * to.dx, dy: size.height * to.dy))
            XCTAssertGreaterThan(frame.width, 0)
            start.press(forDuration: 0.05, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.2)
            rest(1)
        }
        let middle = CGVector(dx: 0.5, dy: 0.5)
        let usual = box.frame
        drag(from: middle, to: CGVector(dx: 0.37, dy: 0.31))
        XCTAssertEqual(box.frame.midX / app.frame.width, 0.37, accuracy: 0.03)
        XCTAssertEqual(box.frame.midY / app.frame.height, 0.31, accuracy: 0.03)
        keepPicture("subtitles-anywhere")
        // On an upright iPhone the panel reaches past the middle of the screen, so it goes below that there.
        let low = isPhone ? 0.68 : 0.5
        drag(from: middle, to: CGVector(dx: 0.97, dy: low))
        XCTAssertLessThan(box.frame.width, usual.width * 0.75, "it isn’t pressed against the side")
        XCTAssertGreaterThan(box.frame.height, usual.height * 1.3)
        XCTAssertLessThanOrEqual(box.frame.maxX, app.frame.maxX + 16)
        keepPicture("subtitles-pressed")
        // Pulled at its left side it fits on one line there, and the right side stays.
        let pressed = box.frame
        drag(from: CGVector(dx: 0, dy: 0.5), to: CGVector(dx: 0.03, dy: low))
        XCTAssertEqual(box.frame.maxX, pressed.maxX, accuracy: 6)
        XCTAssertGreaterThan(box.frame.width, usual.width * 1.2, "a side doesn’t make it wider")
        XCTAssertLessThan(box.frame.height, usual.height * 0.75, "it isn’t on one line")
        keepPicture("subtitles-stretched")
        button("Reset size and place").tap()
        rest(1)
        drag(from: middle, to: CGVector(dx: 0.5, dy: 0.6))
        let before = box.frame.height
        drag(from: CGVector(dx: 1, dy: 1), to: CGVector(dx: 0.9, dy: 0.95))
        XCTAssertGreaterThan(box.frame.height, before * 1.15, "a corner doesn’t make it larger")
        keepPicture("subtitles-larger")
        button("Close").tap()
        rest(3)
        keepPicture("subtitles-in-the-film")
        XCTAssertEqual(app.state, .runningForeground)
    }

    /// One panel after the other, without a new start in between. Each with something that only it says.
    func testAFilmFromItsFirstMomentToItsLast() {
        open(Self.playsSeries, isFresh: true, Self.stays)
        waitForFilm()
        for (name, says) in [("Speed", "1.5"), ("Episodes", "Season 1"), ("Picture", "More for the picture"), ("Audio & subtitles", "Find on the internet"), ("More", "Statistics")] {
            press(name)
            see(anything(with: says), within: 10, "\(says) in \(name)")
            keepPicture("tapped-\(name)")
            // Beside the panel. On an iPhone it reaches higher, but then takes the place of the bar at the top, except for the speeds.
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: isPhone ? name == "Speed" ? 0.26 : 0.1 : 0.14)).tap()
            XCTAssert(soon { !self.anything(with: says).exists }, "\(name) doesn’t close")
            stays("after \(name)")
        }

        press("Pause")
        see(button("Play"), within: 5, "Play, once the film is paused")
        let before = place
        button(beginning: "Forward").tap()
        XCTAssert(soon { self.place != before }, "a skip while it is paused doesn’t move the timeline from \(before)")
        button("Play").tap()
        see(button("Pause"), within: 5, "Pause, once it plays on")

        press("Close")
        XCTAssert(soon { !self.timeline.exists }, "the film is still there")
        stays("after the film")
    }

    /// A finger on the film itself takes the controls away and brings them back, wherever it is, and nothing else comes.
    func testATapOnTheFilmOnlyShowsTheControls() {
        open(Self.playsSeries, isFresh: true, Self.stays)
        waitForFilm()
        for x in [0.12, 0.5, 0.88] {
            for shows in [false, true] {
                app.coordinate(withNormalizedOffset: CGVector(dx: x, dy: 0.26)).tap()
                XCTAssert(soon { self.timeline.exists == shows }, "a tap at \(x) leaves the controls \(shows ? "away" : "there")")
                rest(1)
                XCTAssertFalse(anything(with: "Statistics").exists, "a tap at \(x) opens More")
            }
        }
        keepPicture("tapped-film")
        stays("after taps on the film")
    }

    /// OpenSubtitles is asked for what plays, and for a film and a series that the viewer names.
    func testSubtitlesFromTheInternet() {
        open(Self.playsSeries, isFresh: true, Self.stays)
        waitForFilm()
        press("Audio & subtitles")
        see(button(beginning: "Find on the internet"), within: 10, "the way to the internet")
        keepPicture("subtitles-menu")
        button(beginning: "Find on the internet").tap()
        see(lines("GULL"), within: 20, "what OpenSubtitles has")
        keepPicture("subtitles-found")
        lines("GULL").tap()
        XCTAssert(soon { self.lines("GULL").isSelected }, "what was picked isn’t shown")
        keepPicture("subtitles-picked")

        for (words, name, says) in [("North", "North of Nothing", "North of Nothing 2024"), ("Clockwork", "Clockwork Orchard", "Clockwork Orchard S01E02")] {
            let field = app.textFields.firstMatch
            see(field, within: 5, "the field").tap()
            field.typeText(words)
            see(lines(name), within: 20, name)
            keepPicture("subtitles-\(words)")
            lines(name).tap()
            see(lines(says), within: 20, "the subtitles of \(name)")
            keepPicture("subtitles-of-\(words)")
        }
        press("Back to what plays")
        see(lines("Kestrel Station"), within: 20, "the subtitles of what plays")
        stays("after looking for subtitles")
    }

    private func lines(_ words: String) -> XCUIElement { app.buttons.matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch }

    /// In the first moments everything is still being made, and the last film being taken apart.
    func testFilmsOneAfterAnother() {
        open(Self.playsSeries, isFresh: true, Self.stays)
        waitForFilm()
        for name in ["Weather from the East", "Line of Sight", "Airlock"] {
            press("Episodes")
            let episode = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", name)).firstMatch
            see(episode, within: 10, name).tap()
            stays("on the way to \(name)")
            see(app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", name)).firstMatch, within: 40, "\(name) as the film’s name")
            waitForFilm()
        }
        keepPicture("films-after-another")
    }

    func testAwayAndBack() {
        open(Self.playsFilm, isFresh: true, Self.stays)
        waitForFilm()
        for _ in 0..<3 {
            XCUIDevice.shared.press(.home)
            // On an iPad the film goes on in the small window, and the system then says that the app is still in front.
            XCTAssert(soon(within: 20) { self.dock.isHittable }, "it doesn’t leave")
            rest(2)
            app.activate()
            XCTAssert(app.wait(for: .runningForeground, timeout: 10), "it doesn’t come back")
            see(timeline, within: 20, "the film, once it is back")
        }
        for side in [UIDeviceOrientation.landscapeLeft, .portrait, .landscapeRight, .portrait] {
            XCUIDevice.shared.orientation = side
            rest(1)
            stays("on its side")
        }
        press("More")
        XCUIDevice.shared.orientation = .landscapeLeft
        see(anything(with: "Statistics"), within: 10, "More, once it is turned")
        keepPicture("more-turned")
        stays("turned under a panel")
    }

    // MARK: Around it

    /// Something that only the Home Screen has.
    private var dock: XCUIElement { XCUIApplication(bundleIdentifier: "com.apple.springboard").icons["Safari"] }
    private var timeline: XCUIElement { thing("Timeline") }
    private var place: String { timeline.value as? String ?? "" }

    private func anything(with words: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch
    }

    private func waitForFilm() {
        see(timeline, within: 60, "the film")
        XCTAssert(soon { !self.place.isEmpty }, "the film never plays")
    }

    private func press(_ name: String) {
        // What has no room in the row is in More.
        if name != "More", !button(name).waitForExistence(timeout: 5) { see(button("More"), within: 5, "More").tap() }
        // Nothing here scrolls, and the app's own bar, which lies below the film, says nothing about what a finger reaches.
        see(button(name), within: 5, name)
        XCTAssert(soon { self.button(name).isHittable }, "Out of reach: \(name)")
        button(name).tap()
    }

    private func soon(within seconds: Double = 5, _ isSo: () -> Bool) -> Bool {
        for _ in 0..<Int(seconds * 4) { if isSo() { return true }; rest(0.25) }
        return isSo()
    }

    private func stays(_ moment: String, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(app.state, .runningForeground, "the app stopped \(moment)", file: file, line: line)
    }
}
