import SwiftUI
import Testing
@testable import PPlay

/// Keys that nothing on screen has: Escape goes back, Return plays, the arrows turn a page.
@Suite(.serialized) @MainActor struct HiddenKeyTests {
    @Observable final class Said {
        var heard: [String] = []
        var isFree = true
        var hasPage = false
    }

    private struct Page: View {
        let said: Said

        var body: some View {
            ZStack {
                Color.clear.background { HiddenKey(.cancelAction) { said.heard.append("below") }.disabled(!said.isFree) }
                Color.clear.background { HiddenKey(.leftArrow) { said.heard.append("left") } }
                if said.hasPage { Color.clear.background { HiddenKey(.cancelAction) { said.heard.append("above") } } }
            }
        }
    }

    #if os(iOS)
    @Test func thePageInFrontHearsThem() async throws {
        let before = KeyPoint.hasKeyboard
        KeyPoint.hasKeyboard = { true }
        defer { KeyPoint.hasKeyboard = before }
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene), said = Said()
        window.rootViewController = UIHostingController(rootView: Page(said: said))
        window.makeKeyAndVisible()
        defer { window.isHidden = true }

        func press(_ input: String) async throws {
            // Until SwiftUI has put it there and it has the keyboard.
            try await Task.sleep(for: .milliseconds(1000))
            let point = try #require(KeyPoint.heard.last { $0.window === window && $0.isFirstResponder }, "Nobody listens")
            guard let command = point.keyCommands?.first(where: { $0.input == input }) else { return said.heard.append("nobody") }
            #expect(command.wantsPriorityOverSystemBehavior)
            point.pressed(command)
        }

        try await press(UIKeyCommand.inputEscape)
        try await press(UIKeyCommand.inputLeftArrow)
        said.hasPage = true
        try await press(UIKeyCommand.inputEscape)
        said.hasPage = false
        try await press(UIKeyCommand.inputEscape)
        said.isFree = false
        try await press(UIKeyCommand.inputEscape)
        #expect(said.heard == ["below", "left", "above", "below", "nobody"])

        // What is being written keeps the keyboard, and gives it back.
        said.isFree = true
        let field = UITextField(frame: CGRect(x: 0, y: 100, width: 100, height: 40))
        window.rootViewController?.view.addSubview(field)
        #expect(field.becomeFirstResponder())
        said.hasPage = true
        try await Task.sleep(for: .milliseconds(1000))
        #expect(field.isFirstResponder)
        field.resignFirstResponder()
        try await press(UIKeyCommand.inputEscape)
        #expect(said.heard.last == "above")
    }
    #else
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
    #endif
}
