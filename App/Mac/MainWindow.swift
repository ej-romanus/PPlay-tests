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
    /// Closed by the viewer while the film plays on in the small window, which needs this one's views.
    @ObservationIgnored private var isHidden = false
    @ObservationIgnored private var isClosing = false
    /// What the red button did.
    @ObservationIgnored private var closes: (target: AnyObject?, action: Selector)?

    /// Brings it to the front, from wherever it is.
    func show() {
        guard isHidden, let window else { return open() }
        isHidden = false
        window.makeKeyAndOrderFront(nil)
    }

    /// The red button and Command-W. The small window was opened to have this one out of the way, so its film plays on.
    @objc func close() {
        guard let window else { return }
        if PlayingNow.shared.isAside {
            isHidden = true
            // A screen of its own would stay behind, empty.
            if fillsScreen { window.toggleFullScreen(nil) } else { window.orderOut(nil) }
            return
        }
        guard !isClosing, let closes else { return window.close() }
        isClosing = true
        NSApp.sendAction(closes.action, to: closes.target, from: window.standardWindowButton(.closeButton))
        isClosing = false
    }

    func toggleFullScreen() { window?.toggleFullScreen(nil) }

    static func canFit(_ shape: Double) -> Bool { shape > 0.2 && shape < 5 }

    /// Gives the window the film's shape, so that nothing black is left around it.
    func fit(_ shape: Double) {
        guard let window, !fillsScreen, Self.canFit(shape), let space = (window.screen ?? .main)?.visibleFrame else { return }
        window.setFrame(Self.frame(window.frame, for: shape, in: space), display: true, animate: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
    }

    /// As wide as it was, as long as there is room for its height, and with its upper left corner where it was.
    static func frame(_ frame: CGRect, for shape: Double, in space: CGRect, least: CGSize = CGSize(width: 800, height: 500)) -> CGRect {
        var size = CGSize(width: min(frame.width, space.width), height: 0)
        size.height = size.width / shape
        if size.height > space.height { size = CGSize(width: space.height * shape, height: space.height) }
        size = CGSize(width: min(space.width, max(least.width, size.width)).rounded(), height: min(space.height, max(least.height, size.height)).rounded())
        return CGRect(x: max(space.minX, min(frame.minX, space.maxX - size.width)), y: min(space.maxY - size.height, max(space.minY, frame.maxY - size.height)),
                      width: size.width, height: size.height)
    }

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
            on(NSWindow.didExitFullScreenNotification) { if $0.isHidden { $0.window?.orderOut(nil) } },
            on(NSWindow.willBeginSheetNotification) { $0.hasSheet = true },
            on(NSWindow.didEndSheetNotification) { $0.hasSheet = false },
        ] + [NSWindow.didResizeNotification, NSWindow.didExitFullScreenNotification, NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification]
            .map { on($0) { $0.placeButtons() } }
        // AppKit moves them at other times too, such as when the title changes.
        if let close = next.standardWindowButton(.closeButton) {
            if let action = close.action, action != #selector(Self.close) {
                closes = (close.target, action)
                (close.target, close.action) = (self, #selector(Self.close))
            }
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
