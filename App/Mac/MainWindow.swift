#if os(macOS)
import SwiftUI

/// The app's own window, for what SwiftUI can't do with it.
@MainActor @Observable
final class MainWindow {
    static let shared = MainWindow()

    @ObservationIgnored private(set) weak var window: NSWindow?
    private(set) var fillsScreen = false
    private(set) var hasSheet = false
    /// What the window shows, for the menu bar.
    private(set) var stage: Stage?
    private(set) var places: Places?
    private(set) var recents: RecentLinks?
    @ObservationIgnored private var toolbar: NSKeyValueObservation?
    @ObservationIgnored private var toolbarShows: NSKeyValueObservation?
    @ObservationIgnored private var observers: [NSObjectProtocol] = []
    @ObservationIgnored private var isPlacing = false

    /// Opens it again when it was closed.
    @ObservationIgnored var open: () -> Void = {}

    func toggleFullScreen() { window?.toggleFullScreen(nil) }

    /// Neither a film nor a sheet is over the pages.
    var showsPages: Bool { places != nil && stage?.covers != true && !hasSheet }
    var canGoBack: Bool { showsPages && places.map { !$0.isAtStart(of: $0.current) } == true }

    func shows(_ places: Places, _ stage: Stage, _ recents: RecentLinks) { (self.places, self.stage, self.recents) = (places, stage, recents) }

    fileprivate func found(_ next: NSWindow) {
        guard next !== window else { return }
        window = next
        next.collectionBehavior.insert(.fullScreenPrimary)
        fillsScreen = next.styleMask.contains(.fullScreen)
        observers.forEach(NotificationCenter.default.removeObserver)
        hasSheet = next.attachedSheet != nil
        observers = [
            on(NSWindow.willEnterFullScreenNotification) { $0.fillsScreen = true },
            on(NSWindow.willExitFullScreenNotification) { $0.fillsScreen = false },
            on(NSWindow.willBeginSheetNotification) { $0.hasSheet = true },
            on(NSWindow.didEndSheetNotification) { $0.hasSheet = false },
        ] + [NSWindow.didResizeNotification, NSWindow.didExitFullScreenNotification, NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification]
            .map { on($0) { $0.placeButtons() } }
        // AppKit moves them at other times too, such as when the title changes.
        if let close = next.standardWindowButton(.closeButton) {
            observers += [close, close.superview?.superview].compactMap { $0 }.map { view in
                view.postsFrameChangedNotifications = true
                return on(NSView.frameDidChangeNotification, of: view) { $0.placeButtonsTwice() }
            }
        }
        placeButtons()
        // SwiftUI can bring a toolbar at any time. It would lie over PPlay's own bar and take its clicks.
        toolbar = next.observe(\.toolbar, options: .initial) { [weak self] _, _ in
            MainActor.assumeIsolated { self?.watchToolbar() }
        }
    }

    private func watchToolbar() {
        toolbarShows = window?.toolbar?.observe(\.isVisible, options: .initial) { [weak self] _, _ in
            // Not while it is still changing.
            Task { @MainActor in
                if let self, self.window?.toolbar?.isVisible == true { self.window?.toolbar?.isVisible = false }
            }
        }
    }

    /// AppKit moves the close button first and the others after it, so once more when it is done.
    private func placeButtonsTwice() {
        guard !isPlacing else { return }
        placeButtons()
        RunLoop.main.perform(inModes: [.common]) { [weak self] in MainActor.assumeIsolated { self?.placeButtons() } }
    }

    private func placeButtons() {
        guard let window, !isPlacing else { return }
        isPlacing = true
        TitleBar.placeButtons(of: window)
        isPlacing = false
    }

    private func on(_ name: Notification.Name, of view: NSView? = nil, _ action: @escaping @MainActor (MainWindow) -> Void) -> NSObjectProtocol {
        // Without a queue it comes at once, before anything is drawn.
        NotificationCenter.default.addObserver(forName: name, object: view ?? window, queue: nil) { [weak self] _ in
            MainActor.assumeIsolated { if let self { action(self) } }
        }
    }
}

/// Put behind what is in the window.
struct WindowFinder: NSViewRepresentable {
    final class Finder: NSView {
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if let window { MainWindow.shared.found(window) }
        }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }
    }

    func makeNSView(context: Context) -> Finder { Finder() }
    func updateNSView(_ view: Finder, context: Context) {}
}
#endif
