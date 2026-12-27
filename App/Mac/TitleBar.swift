#if os(macOS)
import SwiftUI

/// The window has no title bar to see. PPlay's own bar goes up to its edge, with close, minimise and zoom in the middle of it.
enum TitleBar {
    /// What the bar keeps free for the three buttons, beside its margin. In full screen they aren't there.
    @MainActor static var buttons: Double { MainWindow.shared.fillsScreen ? 0 : 60 }
    /// Below them. The film's controls begin there.
    @MainActor static var below: Double { MainWindow.shared.fillsScreen ? 0 : 40 }
    /// From the window's edge to the first button.
    private static let edge = 20.0

    /// Puts the buttons where they belong. AppKit has them 14 points from the top, and moves them back whenever it lays the
    /// window out again. They are in two views of its own, which it lets nobody say anything about. If those ever change,
    /// the buttons stay where AppKit wants them.
    @MainActor static func placeButtons(of window: NSWindow) {
        guard !window.styleMask.contains(.fullScreen),
              let close = window.standardWindowButton(.closeButton), let minimise = window.standardWindowButton(.miniaturizeButton),
              let zoom = window.standardWindowButton(.zoomButton), let bar = close.superview, let holder = bar.superview, let frame = holder.superview,
              minimise.superview === bar, zoom.superview === bar else { return }
        let height = Measures.topBar, place = NSRect(x: 0, y: frame.bounds.height - height, width: frame.bounds.width, height: height)
        if holder.frame != place { holder.frame = place }
        let step = minimise.frame.minX - close.frame.minX, isTurned = window.windowTitlebarLayoutDirection == .rightToLeft
        guard abs(step) > close.frame.width / 2 else { return }
        for (index, button) in [close, minimise, zoom].enumerated() {
            let way = Double(index) * abs(step), x = isTurned ? bar.bounds.width - edge - way - button.frame.width : edge + way
            let corner = NSPoint(x: x, y: ((bar.bounds.height - button.frame.height) / 2).rounded())
            if button.frame.origin != corner { button.setFrameOrigin(corner) }
        }
    }
}

/// Where the bar is empty, it moves the window, and a double click does what the viewer set for title bars.
struct WindowGrip: NSViewRepresentable {
    final class Grip: NSView {
        override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

        override func mouseDown(with event: NSEvent) {
            guard event.clickCount == 2 else {
                window?.performDrag(with: event)
                return
            }
            switch UserDefaults.standard.string(forKey: "AppleActionOnDoubleClick") {
            case "Minimize": window?.performMiniaturize(nil)
            case "None": break
            default: window?.performZoom(nil)
            }
        }
    }

    func makeNSView(context: Context) -> Grip { Grip() }
    func updateNSView(_ grip: Grip, context: Context) {}
}
#endif
