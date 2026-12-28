#if os(iOS)
import SwiftUI
import Testing
@testable import PPlay

@MainActor @Suite(.serialized) struct FeelReproTests {
    @Test(arguments: ["success", "selection", "impact"]) func leaves(_ name: String) async throws {
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene), shown = Shown()
        let feel: SensoryFeedback = name == "success" ? .success : name == "selection" ? .selection : .impact(weight: .light, intensity: 0.7)
        window.rootViewController = UIHostingController(rootView: Page(shown: shown, feel: feel))
        window.isHidden = false
        defer { window.isHidden = true }
        for round in 0..<60 {
            shown.isThere = true
            try await Task.sleep(for: .milliseconds(30))
            shown.count += 1
            if round % 3 == 1 { await Task.yield() }
            if round % 3 == 2 { try await Task.sleep(for: .milliseconds(5)) }
            shown.isThere = false
            try await Task.sleep(for: .milliseconds(30))
        }
        print("RESULT \(name) asked \(shown.felt) times")
        #expect(Bool(true))
    }

    @Observable final class Shown {
        var isThere = false
        var count = 0
        @ObservationIgnored var felt = 0
    }

    private struct Page: View {
        let shown: Shown
        let feel: SensoryFeedback
        var body: some View {
            if shown.isThere {
                Color.red.sensoryFeedback(feel, trigger: shown.count) { _, _ in
                    shown.felt += 1
                    return true
                }
            }
        }
    }
}
#endif
