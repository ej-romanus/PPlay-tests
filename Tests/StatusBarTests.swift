#if os(iOS)
import SwiftUI
import Testing
@testable import PPlay

/// The clock and the app's name at the top are gone for as long as a film is open, and back after it.
@MainActor @Suite(.serialized) struct StatusBarTests {
    private struct Start: View {
        let stage: Stage

        var body: some View {
            Color.gray.ignoresSafeArea()
                .fullScreenCover(item: Binding { stage.showing } set: { if $0 == nil { stage.close() } }) { FilmCover(showing: $0) }
                .measured()
                .themed()
                .environment(Core.shared).environment(Look.shared).environment(stage).environment(Places())
        }
    }

    @Test func aFilmHidesItFromItsFirstMomentToItsLast() async throws {
        UserDefaults.standard.register(defaults: ["silent": true])
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let stage = Stage(), window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(rootView: Start(stage: stage))
        window.makeKeyAndVisible()
        defer {
            stage.close()
            window.isHidden = true
            window.rootViewController = nil
        }
        func isHidden() -> Bool { scene.statusBarManager?.isStatusBarHidden == true }
        func comes(_ hidden: Bool) async throws -> Bool {
            let began = ContinuousClock.now
            while isHidden() != hidden, ContinuousClock.now - began < .seconds(3) { try await Task.sleep(for: .milliseconds(20)) }
            return isHidden() == hidden
        }
        func play() {
            let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/talk.mkv")
            stage.play(PlayerItem(url: film, title: "A film"), onVideo: { _ in }, onProgress: { _, _ in })
        }

        try #require(await comes(false), "it was hidden before the film")
        // The second one takes the place of the first.
        for number in 1...2 {
            play()
            try await Task.sleep(for: .seconds(1))
            try #require(await comes(true), "film \(number)")
            // The controls come with the first picture, and go after four seconds.
            for _ in 0..<60 {
                #expect(isHidden(), "film \(number)")
                try await Task.sleep(for: .milliseconds(100))
            }
        }
        stage.close()
        #expect(try await comes(false), "it didn't come back after the film")
    }
}
#endif
