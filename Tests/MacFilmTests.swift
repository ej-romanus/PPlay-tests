#if os(macOS)
import SwiftUI
import Testing
@testable import PPlay

private let film = ProcessInfo.processInfo.environment["PPLAY_FILM"]

/// Plays a real film in the app's own window, without sound, and keeps pictures of the windows to look at. They stand almost
/// entirely beside the screen, so whoever uses the Mac isn't disturbed. Only runs when asked:
///     TEST_RUNNER_PPLAY_FILM=<link> TEST_RUNNER_PPLAY_PICTURES=<folder> xcodebuild test … -only-testing:PPlayTests/MacFilmTests
@Suite(.serialized, .enabled(if: film != nil)) @MainActor struct MacFilmTests {
    @Test func playsInBothWindows() async throws {
        let now = PlayingNow.shared
        let window = try await TestWindow.main()
        window.setContentSize(NSSize(width: 1200, height: 760))
        defer { window.orderOut(nil) }
        try TestWindow.show(window)

        try await TestWindow.wait(30, "the film to open") { now.model != nil }
        let model = try #require(now.model)
        try await TestWindow.wait(60, "the first picture") { model.showing }
        try await Task.sleep(for: .seconds(1))
        // mpv counts from 0 again whenever the picture was put away, so the end alone doesn't tell where frames were lost.
        let drops = Drops()
        let count = Task {
            while !Task.isCancelled {
                model.refreshInfo()
                try await Task.sleep(for: .milliseconds(500))
                let line = "\(drops.step): \(model.info?.rows.first { $0.name == "Dropped frames" }?.value ?? "?")"
                if drops.lines.last != line { drops.lines.append(line) }
            }
        }
        defer { count.cancel() }
        try TestWindow.keep(window, "1 player with controls")
        #expect(window.toolbar?.isVisible != true)
        #expect(buttons(of: window) == 1)
        let usual = window.toolbar
        window.toolbar = NSToolbar(identifier: "Another")       // as SwiftUI may do
        try await TestWindow.wait(1, "another toolbar to go away") { window.toolbar?.isVisible == false }
        window.toolbar = usual
        try await TestWindow.wait(10, "time to pass") { model.time > model.item.start + 5 }
        try TestWindow.keep(window, "2 player without controls")
        #expect(buttons(of: window) == 0)

        drops.step = "in the small window"
        model.toggleSmallWindow()
        try await TestWindow.wait(5, "the small window") { NSApp.windows.contains { $0 is SmallWindowPanel && $0.isVisible } }
        let small = try #require(NSApp.windows.first { $0 is SmallWindowPanel && $0.isVisible })
        try TestWindow.putAside(small)
        small.alphaValue = 1
        #expect(!NSApp.isActive)
        let place = model.time
        try await Task.sleep(for: .seconds(4))
        #expect(model.time > place + 2)
        try TestWindow.keep(small, "3 small window")
        try TestWindow.keep(window, "4 main window meanwhile")
        #expect(buttons(of: window) == 1)

        drops.step = "back in the main window"
        model.toggleSmallWindow()
        try await Task.sleep(for: .seconds(2))
        #expect(!small.isVisible)
        try TestWindow.keep(window, "5 back in the player")

        drops.step = "out of sight"
        window.orderOut(nil)
        try await Task.sleep(for: .seconds(8))
        drops.step = "in sight again"
        try TestWindow.show(window)
        try await Task.sleep(for: .seconds(2))
        try TestWindow.keep(window, "6 after it was out of sight")
        drops.step = "smaller"
        window.setContentSize(NSSize(width: 800, height: 600))
        try TestWindow.putAside(window)
        try await Task.sleep(for: .seconds(2))
        try TestWindow.keep(window, "7 smaller")

        drops.step = "after a skip"
        model.skip(-10)
        try await Task.sleep(for: .seconds(4))
        model.refreshInfo()
        try await Task.sleep(for: .seconds(1))
        let info = ((model.info?.rows ?? []).map { "\($0.name): \($0.value)" } + ["", "Dropped frames"] + drops.lines).joined(separator: "\n")
        print(info)
        if let folder = TestWindow.pictures { try Data(info.utf8).write(to: folder.appending(path: "info.txt")) }
        #expect(info.contains("Decoding: Hardware") || info.contains("Apple"))

        // Quitting saves the place at once.
        let last = model.time
        #expect(MacLife().applicationShouldTerminate(NSApp) == .terminateNow)
        #expect(abs((RecentLinks().links.first?.position ?? 0) - last) < 1)

        now.close?()
        try await TestWindow.wait(5, "the player to close") { now.model == nil }
        try await Task.sleep(for: .seconds(1))
        try TestWindow.keep(window, "8 closed")
        #expect(buttons(of: window) == 1)
        // The next time starts at the beginning again.
        if let link = RecentLinks().links.first { RecentLinks().remove(link.url) }
    }

    @MainActor private final class Drops {
        var step = "at the start"
        var lines: [String] = []
    }

    /// How much can be seen of close, minimise and zoom.
    private func buttons(of window: NSWindow) -> CGFloat? { window.standardWindowButton(.closeButton)?.alphaValue }
}
#endif
