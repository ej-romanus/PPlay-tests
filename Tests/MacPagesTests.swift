#if os(macOS)
import SwiftUI
import Testing
@testable import PPlay

private let demo = ProcessInfo.processInfo.environment["PPLAY_DEMO"]

/// Goes through every page in the app's own window and keeps pictures to look at. Only runs when asked, with the address of
/// scripts/demo/server.py:
///     TEST_RUNNER_PPLAY_DEMO=<address> TEST_RUNNER_PPLAY_PICTURES=<folder> xcodebuild test … -only-testing:PPlayTests/MacPagesTests
/// TEST_RUNNER_PPLAY_SHEETS=1 adds the two pages with sheets, which come into view.
@Suite(.serialized, .enabled(if: demo != nil)) @MainActor struct MacPagesTests {
    private static let series = "series/tt9000001", film = "movie/tt9000004"
    private static let every = ["home", "title/" + series, "title/" + film, "sources/" + series, "library", "search", "search/night", "discover", "calendar",
                                "addons", "shop", "add", "downloads", "settings", "appearance", "playback", "languages", "picture", "sound", "subtitles", "letters",
                                "account", "ratings", "homerows", "notices", "copy", "version", "link", "share", "widgets", "acknowledgements", "play/" + series]
    private static let few = ["home", "title/" + series, "sources/" + series, "settings"]

    @Test func everyPage() async throws {
        let window = try await start()
        defer { window.orderOut(nil) }
        try await look(at: Self.every, in: window, NSSize(width: 1280, height: 800), "cinema")
        #expect(MainWindow.shared.showsPages)
        // SwiftUI needs a moment to see that the film is gone.
        try await Task.sleep(for: .milliseconds(200))
        try menus("menus")
        try await look(at: Self.every, in: window, NSSize(width: 800, height: 500), "small")
        // A window can't be higher than the screen lets it.
        let large = NSSize(width: 1900, height: min(1050, NSScreen.main?.visibleFrame.height ?? 1050))
        try await look(at: ["home", "title/" + Self.film, "discover"], in: window, large, "large")
        // As large as on a MacBook Pro's own screen.
        let usual = NSSize(width: 1512, height: min(982, large.height))
        try await look(at: ["title/" + Self.film, "artwork/" + Self.film], in: window, usual, "usual")
    }

    @Test func otherThemes() async throws {
        let window = try await start(), before = Look.shared.name, saved = UserDefaults.standard.string(forKey: "Theme")
        defer {
            window.orderOut(nil)
            Look.shared.name = before
            if saved == nil { UserDefaults.standard.removeObject(forKey: "Theme") }
        }
        for name in Theme.Name.allCases where name != .cinema {
            Look.shared.name = name
            try await look(at: Self.few, in: window, NSSize(width: 1280, height: 800), name.rawValue)
        }
    }

    /// A row at the edge of the window goes on with a click on its arrow. A mouse's wheel over it still moves the page.
    @Test func rowsHaveArrowsAndLetTheWheelThrough() async throws {
        let window = try await start()
        defer { window.orderOut(nil) }
        window.setContentSize(NSSize(width: 1000, height: 800))
        try TestWindow.putAside(window)
        await Showcase.open?("home")
        try await Task.sleep(for: .seconds(2))
        let content = try #require(window.contentView), all = scrollViews(in: content)
        let row = try #require(all.first { $0.canGoOn(\.width) && !$0.canGoOn(\.height) && $0.convert($0.bounds, to: nil).midY > 40 }, "No row is longer than the window")
        try TestWindow.keep(window, "arrows before")
        let middle = row.convert(row.bounds, to: nil).midY
        // The first click may only be for the window.
        for _ in 0..<2 where row.contentView.bounds.minX < 1 {
            for kind in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                let event = try #require(NSEvent.mouseEvent(with: kind, location: NSPoint(x: 970, y: middle), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
                window.sendEvent(event)
            }
            try await Task.sleep(for: .seconds(1))
        }
        try TestWindow.keep(window, "arrows after")
        #expect(row.contentView.bounds.minX > 20, "The click on the arrow did nothing")

        let page = try #require(all.first { $0.canGoOn(\.height) }), before = page.contentView.bounds.minY
        let turn = try #require(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: -120, wheel2: 0, wheel3: 0).flatMap(NSEvent.init(cgEvent:)))
        content.hitTest(content.convert(NSPoint(x: 400, y: middle), from: nil))?.scrollWheel(with: turn)
        try await TestWindow.wait(10, "the page to move") { abs(page.contentView.bounds.minY - before) > 20 }
        try TestWindow.keep(window, "arrows after the wheel")
    }

    private func scrollViews(in view: NSView) -> [NSScrollView] {
        ((view as? NSScrollView).map { [$0] } ?? []) + view.subviews.filter { !$0.isHidden }.flatMap(scrollViews)
    }

    /// A key gets through although no menu was ever opened.
    @Test func theKeysOfTheMenusWork() async throws {
        let window = try await start(), places = try #require(MainWindow.shared.places)
        defer { window.orderOut(nil) }
        let codes: [String: UInt16] = ["4": 21, ",": 43, "f": 3, " ": 49]
        func press(_ key: String) async throws {
            let code = try #require(codes[key])
            NSApp.postEvent(try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: key == " " ? [] : .command,
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, characters: key,
                charactersIgnoringModifiers: key, isARepeat: false, keyCode: code)), atStart: false)
            try await Task.sleep(for: .milliseconds(500))
        }
        await Showcase.open?("home")
        try await press("4")
        #expect(places.current == .library)
        try await press(",")
        #expect(places.current == .settings)
        try await press("f")
        #expect(places.current == .search)

        await Showcase.open?("play/" + Self.series)
        try await TestWindow.wait(40, "the film") { PlayingNow.shared.model?.showing == true }
        defer { PlayingNow.shared.close?() }
        let model = try #require(PlayingNow.shared.model), paused = model.paused
        try await press(" ")
        #expect(model.paused != paused)
        // The pages below the film stay as they are.
        let place = places.current
        try await press("4")
        #expect(places.current == place)
        PlayingNow.shared.close?()
        try await TestWindow.wait(10, "the film to go") { MainWindow.shared.showsPages }
        // SwiftUI needs a moment to see it.
        try await Task.sleep(for: .milliseconds(200))
        try await press("4")
        #expect(places.current == .library)
    }

    /// AppKit moves them back whenever it lays the window out.
    @Test func theButtonsStayInTheBar() async throws {
        let window = try await start()
        defer { window.orderOut(nil) }
        for size in [NSSize(width: 1000, height: 700), NSSize(width: 1300, height: 620)] {
            window.setContentSize(size)
            window.title = "PPlay \(size.width)"
            try TestWindow.putAside(window)
            try await Task.sleep(for: .milliseconds(300))
            for kind in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
                let button = try #require(window.standardWindowButton(kind)), frame = button.convert(button.bounds, to: nil)
                #expect(abs(window.frame.height - frame.midY - Measures.topBar / 2) <= 1)
                // A click there reaches the button and not what lies under it.
                #expect(window.contentView?.superview?.hitTest(NSPoint(x: frame.midX, y: frame.midY)) === button)
            }
            // Beside them a click reaches the bar.
            let hit = window.contentView?.superview?.hitTest(NSPoint(x: size.width / 2, y: window.frame.height - Measures.topBar / 2))
            #expect(hit.map { $0.isDescendant(of: window.contentView!) } == true, "It went to \(String(describing: hit))")
        }
        window.title = "PPlay"
    }

    private func start() async throws -> NSWindow {
        let window = try await TestWindow.main()
        try TestWindow.show(window)
        try await TestWindow.wait(30, "the made-up account") { Core.shared.account.state == .signedIn && Showcase.open != nil }
        return window
    }

    private func look(at pages: [String], in window: NSWindow, _ size: NSSize, _ name: String) async throws {
        window.setContentSize(size)
        try TestWindow.putAside(window)
        #expect(window.contentView?.frame.size == size)
        for page in pages {
            // For a sheet AppKit pulls the window onto the screen, for two seconds each time.
            if page.hasPrefix("sources/") || page == "add", !(showsSheets && isAlone) { print("Left out, a sheet would be seen: \(page)"); continue }
            let open = try #require(Showcase.open)
            await open(page)
            let playing = page.hasPrefix("play/")
            if playing { try await TestWindow.wait(40, "the film") { PlayingNow.shared.model?.showing == true } }
            try await Task.sleep(for: .seconds(playing ? 1 : 2))
            if playing, name == "cinema" { try menus("menus with a film") }
            // The page before must not close the list of this one.
            if page == "discover" { #expect(Core.shared.discover != nil) }
            let file = name + "-" + page.replacing("/", with: "-")
            try TestWindow.keep(window, file)
            if let sheet = window.attachedSheet {
                try TestWindow.keep(sheet, file + "-sheet")
                MainWindow.shared.places?.addsAddon = false
            }
            if playing { PlayingNow.shared.close?() }
            // A sheet takes a moment to go.
            if window.attachedSheet != nil { await open("home"); try await TestWindow.wait(5, "the sheet to close") { window.attachedSheet == nil } }
        }
        await Showcase.open?("home")
    }

    /// Only when asked, because somebody may be watching without touching anything.
    private let showsSheets = ProcessInfo.processInfo.environment["PPLAY_SHEETS"] != nil

    /// Nobody touched the Mac for five minutes.
    private var isAlone: Bool {
        guard let any = CGEventType(rawValue: ~0) else { return false }
        return CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: any) > 300
    }

    /// The menu bar as text, with its keys.
    private func menus(_ name: String) throws {
        func lines(_ menu: NSMenu, _ depth: Int) -> [String] {
            // As when it opens, or SwiftUI may not have seen yet what is possible now.
            menu.delegate?.menuNeedsUpdate?(menu)
            menu.update()
            return menu.items.flatMap { item -> [String] in
                let marks = item.keyEquivalentModifierMask
                let keys = item.keyEquivalent.isEmpty ? "" : "   " + (marks.contains(.control) ? "⌃" : "") + (marks.contains(.option) ? "⌥" : "")
                    + (marks.contains(.shift) ? "⇧" : "") + (marks.contains(.command) ? "⌘" : "") + item.keyEquivalent.uppercased()
                let line = String(repeating: "    ", count: depth) + (item.isSeparatorItem ? "---" : item.title + keys + (item.isEnabled ? "" : "   (off)"))
                return [line] + (item.submenu.map { lines($0, depth + 1) } ?? [])
            }
        }
        let menu = try #require(NSApp.mainMenu)
        if let folder = TestWindow.pictures { try Data(lines(menu, 0).joined(separator: "\n").utf8).write(to: folder.appending(path: name + ".txt")) }
    }
}

extension NSScrollView {
    fileprivate func canGoOn(_ way: KeyPath<CGSize, CGFloat>) -> Bool {
        (documentView?.frame.size[keyPath: way] ?? 0) > contentView.bounds.size[keyPath: way] + 1
    }
}

@Suite @MainActor struct RowPlaceTests {
    @Test func aRowMovesByMostOfWhatIsSeen() {
        var row = RowPlace(offset: 0, width: 1000, whole: 2500)
        #expect(!row.hasBefore && row.hasAfter && row.next(1) == 800 && row.next(-1) == 0)
        row.offset = 800
        #expect(row.hasBefore && row.hasAfter && row.next(1) == 1500 && row.next(-1) == 0)
        row.offset = 1500
        #expect(row.hasBefore && !row.hasAfter)
    }

    @Test func quickClicksGoAllTheWay() {
        // The row has hardly begun to move when the next one comes.
        let row = RowPlace(offset: 30, width: 1000, whole: 5000), first = RowPlace(offset: 0, width: 1000, whole: 5000).next(1), second = row.next(1, from: first)
        #expect(second == 1600 && row.next(1, from: second) == 2400)
        #expect(row.next(1, from: 3900) == 4000, "not past its end")
    }

    @Test func aRowThatFitsHasNoArrows() {
        let row = RowPlace(offset: 0, width: 1000, whole: 700)
        #expect(!row.hasBefore && !row.hasAfter && row.next(1) == 0)
    }
}
#endif
