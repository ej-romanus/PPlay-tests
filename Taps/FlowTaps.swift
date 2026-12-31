import XCTest

/// What a viewer does from one page to the next, with nothing but taps and typing.
final class FlowTaps: Taps {
    /// Either kind, decided only when it is there: before the page has come neither is.
    private var field: XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "elementType IN %@", [XCUIElement.ElementType.searchField.rawValue, XCUIElement.ElementType.textField.rawValue])).firstMatch
    }

    private func place(_ name: String) { tap(button(name), name) }

    private func type(_ words: String) {
        place("Search")
        let field = see(field, "the search field")
        field.tap()
        field.typeText(words)
    }

    func testFindsPlaysAndClosesAFilm() {
        // The controls don't go by themselves. On a Mac that others use too, a tap can take longer than they stay.
        open(isFresh: true, ["-stays", "YES"])
        type("long low")
        tap(thing(beginning: "The Long Low Tide"), "the film that was found")
        tap(button(beginning: "Play"), "Play on the film's page")
        see(button("Pause"), within: 60, "the film")
        rest(3)
        keepPicture("flow-film")
        tap(button("Pause"), "Pause")
        see(button("Play"), "the film paused")
        keepPicture("flow-paused")
        tap(button("Audio & subtitles"), "Audio & subtitles")
        rest(1)
        keepPicture("flow-tracks")
        audit("player tracks")
        leavePanel()
        tap(button("More"), "More")
        rest(1)
        keepPicture("flow-more")
        audit("player more")
        leavePanel()
        audit("player")
        tap(button("Close"), "the way out of the film")
        see(button(beginning: "Continue"), "the film's page, which knows the place")
        keepPicture("flow-after")
    }

    /// Beside the panel, between it and the bar at the top.
    private func leavePanel() {
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.14)).tap()
        rest(1)
        see(button("Play"), "the paused film without the panel")
    }

    func testDescribesWhatToWatch() {
        open(isFresh: true)
        type("mystery films")
        see(thing("Films that fit"), "what fits the description")
        rest(2)
        keepPicture("flow-described")
        tap(button("Clear"), "Clear")
        field.typeText("kestrl station")
        see(thing("Did you mean"), "the name that was meant")
        keepPicture("flow-meant")
        tap(button("Kestrel Station"), "the right name")
        see(thing("From your library"), "the series, which is in the library")
    }

    func testGoesOnWhereAnotherDeviceStopped() {
        open("news", isFresh: true)
        see(thing(beginning: "Continue Kestrel"), within: 40, "the card about the other device")
        rest(1)
        keepPicture("flow-news")
        audit("news")
        tap(button("Close"), "Close on the first card")
        tap(button("Continue"), "Continue on the card")
        see(button("Pause"), within: 60, "the film")
    }

    /// The system's own search finds what is in the library, and leads to its page.
    func testSpotlightLeadsToATitle() {
        open(isFresh: true)
        see(button(beginning: "Continue"), within: 40, "Home")
        // It waits until the app is quiet.
        rest(40)
        XCUIDevice.shared.press(.home)
        let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        rest(2)
        system.swipeDown(velocity: .slow)
        let search = XCUIApplication(bundleIdentifier: "com.apple.Spotlight"), field = search.textFields.firstMatch
        let isThere = field.waitForExistence(timeout: 20)
        keepPicture("flow-spotlight-open")
        XCTAssert(isThere, "Spotlight didn't open")
        field.tap()
        field.typeText("Kestrel")
        let found = search.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", "Kestrel Station")).firstMatch
        // A new iPad takes its time to put what apps give it among the results.
        var isFound = found.waitForExistence(timeout: 20)
        for _ in 0..<8 where !isFound {
            search.buttons["Clear text"].firstMatch.tap()
            rest(5)
            field.typeText("Kestrel")
            isFound = found.waitForExistence(timeout: 12)
        }
        keepPicture("flow-spotlight")
        note(search.debugDescription)
        XCTAssert(isFound, "Spotlight doesn't know the series")
        found.tap()
        XCTAssert(app.wait(for: .runningForeground, timeout: 20), "PPlay didn't open")
        see(button("Episodes").exists ? button("Episodes") : button(beginning: "Continue"), "the series' page")
        keepPicture("flow-spotlight-after")
    }

    func testPicksASourceByHand() {
        open("sources/movie/tt9000004", isFresh: true)
        see(thing("Choose a source"), "the sources")
        rest(3)
        tap(button("Sort and filter"), "Sort and filter")
        rest(1)
        keepPicture("flow-sort")
        tap(button("Smallest first"), "Smallest first")
        rest(1)
        keepPicture("flow-sorted")
        XCTAssertEqual(button("Sort and filter").value as? String, "Smallest first")
        tap(button("Close"), "Close")
    }

    func testGoesThroughSettingsAndBack() {
        open("settings", isFresh: true)
        see(thing("Watching"), "the groups")
        for page in ["Playback", "Languages", "Sound", "Appearance", "Notifications"] {
            tap(button(beginning: page), page)
            see(button("Back"), "Back")
            rest(1)
            keepPicture("flow-settings-\(page)")
            tap(button("Back"), "Back from \(page)")
        }
        let field = see(field, "Find a setting")
        for _ in 0..<4 where !field.isHittable { app.swipeDown() }
        field.tap()
        field.typeText("intro")
        tap(button(beginning: "Intros"), "the setting")
        see(thing(beginning: "Intros"), "its page")
    }

    /// Escape leaves a page and Return plays, and nothing invisible with a name lies on the page for them.
    func testKeysWithoutAButton() {
        open("settings", isFresh: true)
        see(thing("Watching"), "the groups")
        XCTAssertLessThanOrEqual(app.buttons.matching(NSPredicate(format: "label == %@", "Back")).count, 1, "There is a second way back that nobody sees")
        app.typeKey(.escape, modifierFlags: [])
        see(button(beginning: "Continue"), "Home, after Escape")
        open("title/movie/tt9000004", ["-stays", "YES"])
        see(button(beginning: "Continue"), "Continue")
        XCTAssertEqual(app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Continue")).count, 1, "There is a second Continue that nobody sees")
        rest(3)
        app.typeKey(.return, modifierFlags: [])
        see(button("Pause"), within: 60, "the film, after Return")
        app.typeKey(.escape, modifierFlags: [])
        see(button(beginning: "Continue"), "the title, after Escape")
    }

    func testGoesFromATitleToTheLibrary() {
        open("title/movie/tt9000004", isFresh: true)
        see(button(beginning: "Continue"), "Continue")
        place("Library")
        see(thing("Library"), "the library")
        rest(2)
        keepPicture("flow-library")
        tap(thing(beginning: "Kestrel Station"), "a series in it")
        see(thing(beginning: "Season 1"), "its episodes")
    }

    /// The menu of a card that was begun goes on with the right episode, and takes a film off the row in a way that one understands.
    func testHoldsWhatIsBeingWatched() {
        open(isFresh: true)
        let series = button(beginning: "Kestrel Station,"), film = button(beginning: "Nine Floors Down,")
        reach(series, "the series that was begun")
        series.press(forDuration: 1.2)
        see(button("Continue S1 E2"), "the episode to go on with")
        see(button("Remove from Continue watching"), "what takes it off the row")
        keepPicture("flow-begun")
        // Below the island at the top of an iPhone, which takes a tap for itself.
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.11)).tap()
        rest(2)
        reach(film, "the film that was begun")
        film.press(forDuration: 1.2)
        tap(button("Mark as watched"), "Mark as watched")
        see(thing("Marked as watched"), "the note about it")
        keepPicture("flow-begun-watched")
        rest(3)
        XCTAssertFalse(film.exists, "A film that was watched is still among what is being watched")
        // Nothing is gone for good until the note goes.
        reach(series, "the series")
        series.press(forDuration: 1.2)
        rest(1)
        keepPicture("flow-begun-again")
        tap(button("Remove from Continue watching"), "Remove from Continue watching")
        // At once: the note is only there for a while.
        see(button("Undo"), "Undo").tap()
        see(series, "the series once more")
    }

    /// The names of these two rows lead to the page that has all of it, and Home stays as it was left.
    func testGoesToTheCalendarFromHome() {
        open(isFresh: true)
        let row = thing("Coming this week")
        find(row)
        reach(row, "what is coming")
        tap(row, "what is coming")
        rest(1.5)
        XCTAssertFalse(row.isHittable, "The calendar didn't open")
        keepPicture("flow-coming")
        place("Home")
        see(row, "Home where it was")
        XCTAssertTrue(row.isHittable, "Home is somewhere else")
    }

    /// Without an account and without add-ons, as on the first day.
    func testFirstDay() {
        open(isFresh: true, isGuest: true)
        see(thing("Get something to watch"), "what to do first")
        rest(3)
        keepPicture("flow-first")
        audit("first day")
        tap(button("Find an add-on"), "Find an add-on")
        rest(2)
        keepPicture("flow-first-addon")
        for name in isPhone ? ["Search", "Library", "Calendar", "Home"] : ["Search", "Library", "Home"] where button(name).exists {
            place(name)
            rest(1.5)
            // The keyboard comes up by itself there, and goes when the page is moved.
            if name == "Search" { app.swipeUp(); rest(1) }
            XCTAssertEqual(app.state, .runningForeground)
        }
    }
}
