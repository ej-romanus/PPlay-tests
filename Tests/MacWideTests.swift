#if os(macOS)
import SwiftUI
import Testing
@testable import PPlay

private let server = ProcessInfo.processInfo.environment["PPLAY_WIDE"]

/// The wide layout, which a large window has like an iPad on its side. The window stands almost entirely beside the screen, as in
/// MacFilmTests, and only it is photographed. Only runs when asked:
///     TEST_RUNNER_PPLAY_WIDE=<address of scripts/demo/server.py> TEST_RUNNER_PPLAY_PICTURES=<folder> xcodebuild test …
@Suite(.serialized, .enabled(if: server != nil)) @MainActor struct MacWideTests {
    private struct Page: View {
        let step: SettingsStep
        let places: Places
        @Environment(\.theme) private var theme

        var body: some View {
            ZStack(alignment: .topLeading) {
                theme.background.color.ignoresSafeArea()
                SettingsStepPage(step: step).padding(.top, Measures.topBar)
                PlacesTopBar()
            }
        }
    }

    @Test(arguments: ["cinema", "daylight"]) func settings(theme: String) async throws {
        let before = Look.shared.name, saved = UserDefaults.standard.string(forKey: "Theme")
        defer {
            Look.shared.name = before
            if saved == nil { UserDefaults.standard.removeObject(forKey: "Theme") }
        }
        Look.shared.name = try #require(Theme.Name(rawValue: theme))
        for (name, step) in [("picture", SettingsStep.picture), ("shaders", .shaders), ("sound", .sound), ("subtitles", .subtitles)] {
            let places = Places()
            places.open(step)
            let window = try open(Page(step: step, places: places), places: places, stage: Stage(), light: theme == "daylight")
            try await Task.sleep(for: .seconds(1.5))
            try TestWindow.keep(window, "wide-\(theme)-settings-\(name)")
            window.close()
        }
    }

    @Test(arguments: ["picture", "colours", "steps", "shaders", "compare", "sound", "subtitles", "timing", "moveSubtitles", "kept", "more", "chapters", "moment", "buttons"])
    func panel(name: String) async throws {
        let address = try #require(server)
        UserDefaults.standard.register(defaults: ["panel": name, "Player": ["shaders", "compare"].contains(name) ? "apple" : "mpv"])
        let lines = PlayerItem.Subtitle(url: try #require(URL(string: address + "/subtitles/0-eng.srt")), title: "English", language: "eng")
        var item = PlayerItem(url: try #require(URL(string: address + "/film.mp4")), title: "Kestrel Station", subtitles: [lines])
        item.start = 1000
        let stage = Stage()
        stage.play(item, onVideo: { _ in }, onProgress: { _, _ in })
        let window = try open(FilmCover(showing: try #require(stage.showing)), places: Places(), stage: stage, light: false)
        defer { stage.close(); window.close() }
        #expect(PlayingNow.shared.model == nil)
        let end = ContinuousClock.now + .seconds(20)
        while PlayingNow.shared.model?.showing != true, ContinuousClock.now < end { try await Task.sleep(for: .milliseconds(50)) }
        #expect(PlayingNow.shared.model?.showing == true)
        PlayingNow.shared.model?.selectSubtitles(PlayingNow.shared.model?.subtitles.first?.id ?? 0)
        if ["shaders", "compare", "kept"].contains(name) {
            PlayingNow.shared.model?.setPicture(PictureLook(preset: .own, shaders: ShaderSet.anime4K(size: 1, soft: false)))
        }
        if ["shaders", "compare"].contains(name) {
            for _ in 0..<100 where PlayingNow.shared.model?.canSplit != true { try await Task.sleep(for: .milliseconds(100)) }
            #expect(PlayingNow.shared.model?.canSplit == true)
            if name == "compare" { PlayingNow.shared.model?.setSplit(0.5) }
        }
        try await Task.sleep(for: .seconds(4))
        try TestWindow.keep(window, "wide-player-\(name)")
        // Or the next one would wait for this film.
        if let model = PlayingNow.shared.model { model.close(); PlayingNow.shared.closes(model) }
    }

    private func open(_ view: some View, places: Places, stage: Stage, light: Bool) throws -> NSWindow {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1194, height: 834), styleMask: [.titled, .fullSizeContentView], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.alphaValue = 0
        window.contentView = NSHostingView(rootView: view.measured().themed().environment(Core.shared).environment(Look.shared)
            .environment(stage).environment(places).environment(RecentLinks()).environment(\.colorScheme, light ? .light : .dark))
        window.setContentSize(NSSize(width: 1194, height: 834))
        window.orderFrontRegardless()
        try TestWindow.putAside(window)
        window.alphaValue = 1
        return window
    }
}
#endif
