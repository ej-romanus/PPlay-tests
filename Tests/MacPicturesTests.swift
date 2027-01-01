#if os(macOS)
import SwiftUI
import Testing
@testable import PPlay

private let demo = ProcessInfo.processInfo.environment["PPLAY_DEMO"]
private let part = ProcessInfo.processInfo.environment["PPLAY_PART"] ?? ""

/// Pictures of the Mac app to look at, in windows of several sizes. Only runs when asked, by scripts/demo/mac-shots.sh, and only on a Mac that nobody uses,
/// because its windows can be seen there.
@Suite(.serialized, .enabled(if: demo != nil && part.hasPrefix("mac-"))) @MainActor struct MacPicturesTests {
    private static let series = "title/series/tt9000001", film = "title/movie/tt9000004", play = "play/series/tt9000001"
    private static let pages = ["home", series, film, "library", "search", "search/night", "discover", "calendar", "settings", "picture"]
    private static let few = ["home", series, film, "library", "discover"]
    private static let panels = ["tracks", "sound", "findSubtitles", "secondSubtitles", "timing", "letters", "episodes", "more", "sleep", "picture", "morePicture", "colours", "shaders",
                                 "steps", "kept", "chapters", "moment", "upNext", "addFilms", "buttons", "speed"]

    /// As it opens the first time, on the smallest screen of a MacBook, across a large display, across a very large one, as small as it gets, and upright.
    private static let sizes: [(name: String, size: NSSize, pages: [String])] = [
        ("usual", NSSize(width: 1280, height: 800), pages), ("low", NSSize(width: 1280, height: 674), few), ("macbook", NSSize(width: 1512, height: 945), few),
        ("large", NSSize(width: 1920, height: 1050), pages), ("huge", NSSize(width: 2560, height: 1330), few), ("small", NSSize(width: 800, height: 500), few),
        ("upright", NSSize(width: 800, height: 865), few),
    ]

    @Test(.enabled(if: part == "mac-pages")) func whereTheyOpen() async throws {
        let window = try await start(), places = try #require(MainWindow.shared.places), open = try #require(Showcase.open)
        var said: [String] = []
        for own in [false, true] {
            UserDefaults.standard.set(own, forKey: "trial")
            for size in [NSSize(width: 1280, height: 800), NSSize(width: 800, height: 865)] {
                window.setFrame(window.frameRect(forContentRect: NSRect(origin: NSPoint(x: 20, y: 40), size: size)), display: true)
                places.pages = [:]
                await open("home")
                try await Task.sleep(for: .seconds(2))
                func tell(_ what: String) {
                    said.append("\(own ? "own" : "plain") \(Int(size.width)) \(what): \(tallest(in: window).map { Int($0.contentView.bounds.minY + $0.contentInsets.top) } ?? -1)")
                }
                func wheel(_ way: Int32) async throws {
                    let turn = try #require(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: way, wheel2: 0, wheel3: 0).flatMap(NSEvent.init(cgEvent:)))
                    for _ in 0..<6 { tallest(in: window)?.scrollWheel(with: turn); try await Task.sleep(for: .milliseconds(60)) }
                    try await Task.sleep(for: .seconds(1))
                }
                try await wheel(-60)
                tell("home moved")
                await open(Self.series)
                try await Task.sleep(for: .seconds(3))
                tell("series")
                try await wheel(-100)
                tell("series moved")
                await open(Self.film)
                try await Task.sleep(for: .seconds(3))
                tell("film above it")
                try await wheel(-40)
                tell("film moved")
                places.goBack()
                try await Task.sleep(for: .seconds(2))
                tell("series again")
                places.goBack()
                try await Task.sleep(for: .seconds(2))
                tell("home again")
            }
        }
        Issue.record("\(said.joined(separator: "; "))")
    }

    @Test(.enabled(if: part == "mac-panels")) func everyPanel() async throws {
        let window = try await start()
        defer { UserDefaults.standard.removeObject(forKey: "panel") }
        for (name, size, every) in [("usual", NSSize(width: 1280, height: 800), true), ("low", NSSize(width: 1280, height: 674), false), ("large", NSSize(width: 1920, height: 1050), false),
                                    ("small", NSSize(width: 800, height: 500), false), ("upright", NSSize(width: 800, height: 865), true)] {
            for panel in every ? Self.panels : ["picture", "morePicture", "more", "tracks", "episodes", "chapters", "findSubtitles"] {
                UserDefaults.standard.set(panel, forKey: "panel")
                try await look(at: Self.play, in: window, size, "\(name)-panel-\(panel)")
            }
        }
    }

    private func start() async throws -> NSWindow {
        let window = try await TestWindow.main()
        window.orderFrontRegardless()
        try await TestWindow.wait(60, "the made-up account") { Core.shared.account.state == .signedIn && Showcase.open != nil }
        try await Task.sleep(for: .seconds(4))
        // Its screen is smaller than some of the windows, and AppKit would make them fit.
        let kind: AnyClass = try #require(object_getClass(window)), rule = #selector(NSWindow.constrainFrameRect(_:to:))
        let any: @convention(block) (NSWindow, NSRect, NSScreen?) -> NSRect = { _, frame, _ in frame }
        class_replaceMethod(kind, rule, imp_implementationWithBlock(any), method_getTypeEncoding(try #require(class_getInstanceMethod(NSWindow.self, rule))))
        return window
    }

    /// - Parameter steps: how many more pictures, each further down the page.
    private func look(at page: String, in window: NSWindow, _ size: NSSize, _ name: String, steps: Int = 0) async throws {
        window.setFrame(window.frameRect(forContentRect: NSRect(origin: NSPoint(x: 20, y: 40), size: size)), display: true)
        window.setContentSize(size)
        let open = try #require(Showcase.open)
        await open(page)
        let plays = page.hasPrefix("play/"), file = name + "-" + page.replacing("/", with: "-")
        if plays { try await TestWindow.wait(40, "the film") { PlayingNow.shared.model?.showing == true } }
        // A page is still where it was in the window before.
        if !plays, let list = tallest(in: window) {
            try await Task.sleep(for: .seconds(1))
            list.contentView.scroll(to: NSPoint(x: 0, y: -list.contentInsets.top))
            list.reflectScrolledClipView(list.contentView)
        }
        try await Task.sleep(for: .seconds(plays ? 1.2 : 2.5))
        try TestWindow.keep(window, file)
        for step in 0..<steps {
            guard let list = tallest(in: window) else { break }
            let most = (list.documentView?.frame.height ?? 0) - list.contentView.bounds.height, next = min(most, list.contentView.bounds.minY + list.contentView.bounds.height * 0.8)
            guard next > list.contentView.bounds.minY + 2 else { break }
            list.contentView.scroll(to: NSPoint(x: 0, y: next))
            list.reflectScrolledClipView(list.contentView)
            try await Task.sleep(for: .seconds(1.3))
            try TestWindow.keep(window, file + "-further\(step + 1)")
        }
        if plays { PlayingNow.shared.close?(); try await Task.sleep(for: .milliseconds(600)) }
    }

    private func tallest(in window: NSWindow) -> NSScrollView? {
        func lists(_ view: NSView) -> [NSScrollView] { ((view as? NSScrollView).map { [$0] } ?? []) + view.subviews.filter { !$0.isHidden }.flatMap(lists) }
        return window.contentView.map(lists)?.filter { ($0.documentView?.frame.height ?? 0) > $0.contentView.bounds.height + 2 && $0.bounds.width > 300 }
            .max { ($0.documentView?.frame.height ?? 0) < ($1.documentView?.frame.height ?? 0) }
    }
}
#endif
