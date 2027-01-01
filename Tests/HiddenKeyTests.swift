#if os(macOS)
import SwiftUI
import Testing
@testable import PPlay

/// Keys that nothing on screen has: Escape goes back, Return plays, the arrows turn a page.
@Suite(.serialized) @MainActor struct HiddenKeyTests {
    @Observable final class Said {
        var heard: [String] = []
        var isFree = true
    }

    private struct Page: View {
        let said: Said

        var body: some View {
            ZStack {
                Color.clear.background { HiddenKey(.cancelAction) { said.heard.append("below") }.disabled(!said.isFree) }
                Color.clear.background { HiddenKey(.leftArrow) { said.heard.append("left") } }
            }
        }
    }

    @Test func theWindowHearsThem() async throws {
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 200, height: 200), styleMask: .borderless, backing: .buffered, defer: false), said = Said()
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: Page(said: said))
        defer { window.close() }

        func press(_ characters: String, _ code: UInt16) async throws -> Bool {
            try await Task.sleep(for: .milliseconds(500))
            window.contentView?.layoutSubtreeIfNeeded()
            let flags: NSEvent.ModifierFlags = code == 123 ? [.function, .numericPad] : []
            let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code))
            return window.performKeyEquivalent(with: event)
        }

        #expect(try await press("\u{1B}", 53))
        #expect(try await press("\u{F702}", 123))
        #expect(said.heard == ["below", "left"])
        said.isFree = false
        _ = try await press("\u{1B}", 53)
        #expect(said.heard.count == 2)
    }
}
#endif
