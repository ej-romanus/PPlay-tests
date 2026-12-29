#if os(iOS)
import SwiftUI
import Testing
@testable import PPlay

@MainActor @Suite(.serialized) struct FeelTests {
    /// SwiftUI's own stopped the app on iPadOS 27.2 when the view it belongs to had just gone (28 December 2026).
    @Test func nothingUsesSwiftUIsOwnFeedback() throws {
        let app = URL(filePath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appending(path: "App")
        let files = try #require(FileManager.default.enumerator(at: app, includingPropertiesForKeys: nil)).compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" }
        try #require(files.count > 100)
        for file in files { #expect(try !String(contentsOf: file, encoding: .utf8).contains("sensoryFeedback("), "\(file.lastPathComponent)") }
    }

    /// Each is felt just as its view goes, as when one goes back.
    @Test(arguments: [Feel.done, .step, .press, .hold]) func isFeltWhileItsViewGoes(_ feel: Feel) async throws {
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene), shown = Shown()
        window.rootViewController = UIHostingController(rootView: Page(shown: shown, feel: feel))
        window.isHidden = false
        defer { window.isHidden = true }
        for _ in 0..<20 {
            shown.isThere = true
            try await Task.sleep(for: .milliseconds(30))
            shown.count += 1
            shown.isThere = false
            try await Task.sleep(for: .milliseconds(30))
        }
        shown.isThere = true
        try await Task.sleep(for: .milliseconds(100))
        let before = shown.felt
        shown.count += 1
        try await Task.sleep(for: .milliseconds(100))
        #expect(shown.felt == before + 1)
    }

    @Observable final class Shown {
        var isThere = false
        var count = 0
        @ObservationIgnored var felt = 0
    }

    private struct Page: View {
        let shown: Shown
        let feel: Feel

        var body: some View {
            if shown.isThere {
                Color.red.feels(feel, when: shown.count) { _, _ in
                    shown.felt += 1
                    return true
                }
            }
        }
    }
}
#endif
