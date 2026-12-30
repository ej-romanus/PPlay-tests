#if os(macOS)
import AppKit
import Testing
@testable import PPlay

/// For the tests that look at real windows. Those stand almost entirely beside the screen, so whoever uses the Mac isn't disturbed.
@MainActor enum TestWindow {
    /// Where the pictures go.
    static let pictures = ProcessInfo.processInfo.environment["PPLAY_PICTURES"].map { URL(filePath: $0, directoryHint: .isDirectory) }

    /// The app's own.
    static func main() async throws -> NSWindow {
        try await wait(10, "the app's window") { MainWindow.shared.window != nil }
        return try #require(MainWindow.shared.window)
    }

    /// AppKit pushes a window back onto the screen when it comes to the front, so until it is aside nobody may see it.
    static func show(_ window: NSWindow) throws {
        window.alphaValue = 0
        window.orderFrontRegardless()
        try putAside(window)
        window.alphaValue = 1
    }

    /// At the edge of the last screen, because beside the first one there may be another, where all of it would be seen.
    static var corner: NSPoint {
        get throws {
            let edge = try #require(NSScreen.screens.max { $0.frame.maxX < $1.frame.maxX }).frame
            return NSPoint(x: edge.maxX - 1, y: edge.minY + 60)
        }
    }

    /// One point of it stays on the screen, or macOS stops drawing it. The viewer's own pointer does nothing there.
    static func putAside(_ window: NSWindow) throws {
        let corner = try corner
        window.ignoresMouseEvents = true
        window.setFrameOrigin(corner)
        if window.frame.minX < corner.x { window.orderOut(nil) }
        try #require(window.isVisible, "The window would be in the way")
    }

    static func wait(_ seconds: Double, _ what: Comment, until done: () -> Bool) async throws {
        let end = ContinuousClock.now + .seconds(seconds)
        while !done() {
            try #require(ContinuousClock.now < end, what)
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    /// An app may always look at its own windows, but the call for it is no longer in the SDK.
    static func keep(_ window: NSWindow, _ name: String) throws {
        typealias Look = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
        guard let pictures else { return }
        let call = try #require(dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage"))
        let onlyThis: UInt32 = 1 << 3, withoutShadow: UInt32 = 1
        let picture = try #require(unsafeBitCast(call, to: Look.self)(.null, onlyThis, UInt32(window.windowNumber), withoutShadow)?.takeRetainedValue(), "No picture of \(name)")
        let png = try #require(NSBitmapImageRep(cgImage: picture).representation(using: .png, properties: [:]))
        try png.write(to: pictures.appending(path: name + ".png"))
    }
}
#endif
