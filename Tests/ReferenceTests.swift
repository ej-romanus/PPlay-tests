#if os(macOS)
import SwiftUI
import Testing
@testable import PPlay

private let demo = ProcessInfo.processInfo.environment["PPLAY_DEMO"]
private let part = ProcessInfo.processInfo.environment["PPLAY_PART"] ?? ""

/// Pictures of every page, panel and theme, for the Windows app to be compared with.
@Suite(.serialized, .enabled(if: demo != nil)) @MainActor struct ReferenceTests {
    private static let series = "series/tt9000001", film = "movie/tt9000004"
    private static let pages = ["home", "series", "films", "title/" + series, "title/" + film, "sources/" + series, "library", "past", "search", "search/night", "search/xylophone",
        "search/lighthouse", "search/highest_rated_metacritic_movie", "list/9100", "person/Q900/Marit_Oduya", "discover", "calendar", "addons", "shop", "add", "downloads", "loading",
        "settings", "appearance", "playback", "buttons", "languages", "picture", "sound", "subtitles", "anime", "letters", "account", "letterboxd", "ratings", "homerows", "notices",
        "copy", "tips", "version", "link", "share", "acknowledgements", "artwork/" + film, "deck/still", "offline"]
    private static let panels = ["tracks", "sound", "findSubtitles", "secondSubtitles", "timing", "moveSubtitles", "letters", "episodes", "more", "sleep", "picture", "morePicture", "colours", "glow",
        "shaders", "steps", "kept", "chapters", "moment", "upNext", "buttons", "speed", "addFilms"]

    @Test(.enabled(if: part == "pages")) func everyPage() async throws {
        let window = try await start()
        for page in Self.pages { try? await look(at: page, in: window, NSSize(width: 1280, height: 800), "cinema", scrolls: true) }
    }

    @Test(.enabled(if: part == "themes")) func otherThemes() async throws {
        let window = try await start()
        for name in Theme.Name.allCases where name != .cinema {
            Look.shared.name = name
            for page in ["home", "title/" + Self.series, "title/" + Self.film, "library", "search/night", "discover", "calendar", "settings", "appearance", "subtitles", "play/" + Self.series] {
                try? await look(at: page, in: window, NSSize(width: 1280, height: 800), name.rawValue, scrolls: page == "home")
            }
        }
        Look.shared.name = .cinema
    }

    @Test(.enabled(if: part == "sizes")) func otherSizes() async throws {
        let window = try await start()
        for page in ["home", "title/" + Self.series, "title/" + Self.film, "sources/" + Self.series, "library", "search/night", "search", "discover", "past", "settings", "calendar", "addons", "add",
                     "person/Q900/Marit_Oduya", "list/9100", "play/" + Self.series] {
            try? await look(at: page, in: window, NSSize(width: 800, height: 560), "small", scrolls: page.hasPrefix("title"))
            try? await look(at: page, in: window, NSSize(width: 800, height: 865), "tall", scrolls: page.hasPrefix("title"))
            try? await look(at: page, in: window, NSSize(width: 1800, height: 980), "large", scrolls: false)
        }
        for panel in ["tracks", "picture", "morePicture", "episodes", "more"] {
            UserDefaults.standard.set(panel, forKey: "panel")
            try? await look(at: "play/" + Self.series, in: window, NSSize(width: 800, height: 865), "tall-panel-" + panel, scrolls: false)
            try? await look(at: "play/" + Self.series, in: window, NSSize(width: 800, height: 560), "small-panel-" + panel, scrolls: false)
        }
        UserDefaults.standard.removeObject(forKey: "panel")
    }

    @Test(.enabled(if: part == "player")) func everyPanel() async throws {
        let window = try await start()
        try? await look(at: "play/" + Self.series, in: window, NSSize(width: 1280, height: 800), "cinema", scrolls: false)
        try? await look(at: "play/" + Self.film, in: window, NSSize(width: 1280, height: 800), "cinema", scrolls: false)
        for panel in Self.panels {
            UserDefaults.standard.set(panel, forKey: "panel")
            try? await look(at: "play/" + Self.series, in: window, NSSize(width: 1280, height: 800), "panel-" + panel, scrolls: false)
        }
        UserDefaults.standard.removeObject(forKey: "panel")
        UserDefaults.standard.set(true, forKey: "pause")
        try? await look(at: "play/" + Self.series, in: window, NSSize(width: 1280, height: 800), "paused", scrolls: false, waits: 13)
        UserDefaults.standard.removeObject(forKey: "pause")
    }

    private func start() async throws -> NSWindow {
        let window = try await TestWindow.main()
        window.orderFrontRegardless()
        try await TestWindow.wait(60, "the made-up account") { Core.shared.account.state == .signedIn && Showcase.open != nil }
        try await Task.sleep(for: .seconds(4))
        return window
    }

    private func look(at page: String, in window: NSWindow, _ size: NSSize, _ name: String, scrolls: Bool, waits: Double = 2.5) async throws {
        window.setContentSize(size)
        window.setFrameOrigin(NSPoint(x: 20, y: 40))
        let open = try #require(Showcase.open)
        await open(page)
        let playing = page.hasPrefix("play/")
        if playing { try await TestWindow.wait(40, "the film") { PlayingNow.shared.model?.showing == true } }
        try await Task.sleep(for: .seconds(playing && waits < 5 ? 1.2 : waits))
        let file = name + "-" + page.replacing("/", with: "-")
        try TestWindow.keep(window, file)
        if let sheet = window.attachedSheet {
            try TestWindow.keep(sheet, file + "-sheet")
            MainWindow.shared.places?.addsAddon = false
        }
        if scrolls, window.attachedSheet == nil, let list = tallest(in: window) {
            for step in 1...7 {
                let most = (list.documentView?.frame.height ?? 0) - list.contentView.bounds.height
                let next = min(most, list.contentView.bounds.minY + list.contentView.bounds.height * 0.8)
                guard next > list.contentView.bounds.minY + 2 else { break }
                list.contentView.scroll(to: NSPoint(x: 0, y: next))
                list.reflectScrolledClipView(list.contentView)
                try await Task.sleep(for: .seconds(1.3))
                try TestWindow.keep(window, file + "-s\(step)")
            }
        }
        if playing { PlayingNow.shared.close?(); try await Task.sleep(for: .milliseconds(600)) }
        if window.attachedSheet != nil { await open("home"); try await TestWindow.wait(5, "the sheet to close") { window.attachedSheet == nil } }
    }

    private func tallest(in window: NSWindow) -> NSScrollView? {
        func lists(_ view: NSView) -> [NSScrollView] { ((view as? NSScrollView).map { [$0] } ?? []) + view.subviews.filter { !$0.isHidden }.flatMap(lists) }
        return window.contentView.map(lists)?.filter { ($0.documentView?.frame.height ?? 0) > $0.contentView.bounds.height + 2 && $0.bounds.width > 300 }
            .max { ($0.documentView?.frame.height ?? 0) < ($1.documentView?.frame.height ?? 0) }
    }
}
#endif
