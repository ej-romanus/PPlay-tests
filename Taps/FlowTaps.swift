import XCTest

/// What a viewer does from one page to the next, with nothing but taps and typing.
final class FlowTaps: Taps {
    private var field: XCUIElement { app.searchFields.firstMatch.exists ? app.searchFields.firstMatch : app.textFields.firstMatch }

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
        tap(button(beginning: "Openings"), "the setting")
        see(thing(beginning: "Openings"), "its page")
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

    /// Without an account and without add-ons, as on the first day.
    func testFirstDay() {
        open(isFresh: true, isGuest: true)
        see(thing("Get something to watch"), "what to do first")
        rest(3)
        keepPicture("flow-first")
        audit("first day")
        tap(button("Add an add-on"), "Add an add-on")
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
