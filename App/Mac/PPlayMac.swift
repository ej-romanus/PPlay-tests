#if os(macOS)
import SwiftUI

@main
struct PPlayMac: App {
    @NSApplicationDelegateAdaptor private var life: MacLife

    var body: some Scene {
        // One window, so that there is one film. The small window is separate and stays when this one shows something else.
        Window("PPlay", id: "main") {
            StartView()
                .environment(Core.shared)
                .frame(minWidth: 800, minHeight: 500)
                // The bar at the top takes the title bar's place.
                .ignoresSafeArea(.container, edges: .top)
                .background(WindowFinder())
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1280, height: 800)
        .commands {
            PlaceCommands()
            PlaybackCommands()
        }
    }
}

/// From when the app starts until it quits.
final class MacLife: NSObject, NSApplicationDelegate {
    /// Until then nothing but a click brings the window up, see QuietMoment.
    private var staysBehind: Date?

    func applicationWillFinishLaunching(_ notification: Notification) {
        ScrollBars.keepThin()
        guard Device.isTesting else { return }
        // The tests start the app too. They must not take the screen or the speakers from whoever is using the Mac.
        NSApp.setActivationPolicy(.prohibited)
        var settings: [String: Any] = ["silent": true, "demoReset": true]
        settings["open"] = ProcessInfo.processInfo.environment["PPLAY_FILM"]        // see MacFilmTests
        UserDefaults.standard.register(defaults: settings)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        watchMouse()
        watchKeys()
        guard Device.isTesting else {
            Device.readCaptions()
            NoteTaps.shared.listen()
            Reports.shared.listen()
            MacUpdates.shared.start()
            DockProgress.shared.start()
            if QuietMoment.cameQuietly() {
                staysBehind = Date(timeIntervalSinceNow: 5)
                QuietMoment.stayBehind()
            }
            return Core.shared.start()
        }
        NSApp.windows.forEach { $0.orderOut(nil) }
        #if DEBUG
        if CoreNetwork.isDemo { Core.shared.start() }       // see MacPagesTests
        #endif
    }

    /// The button on the side of a mouse, and three fingers across a trackpad where that is set, go back as in a browser.
    private func watchMouse() {
        NSEvent.addLocalMonitorForEvents(matching: [.otherMouseDown, .swipe]) { event in
            let isBack = event.type == .swipe ? event.deltaX > 0 : event.buttonNumber == 3
            guard isBack, event.window === MainWindow.shared.window, MainWindow.shared.canGoBack else { return event }
            MainWindow.shared.places?.goBack()
            return nil
        }
    }

    /// SwiftUI may only see what the menus can do now when one of them opens, and until then a key does nothing.
    private func watchKeys() {
        NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            guard event.modifierFlags.contains(.command) || PlayingNow.shared.model != nil else { return event }
            for menu in NSApp.mainMenu?.items.compactMap(\.submenu) ?? [] { menu.delegate?.menuNeedsUpdate?(menu) }
            return event
        }
    }

    func applicationDidBecomeActive(_ notification: Notification) {
        guard !Device.isTesting else { return }
        Today.shared.look()
        Device.readCaptions()
        // macOS puts whatever it opens in front, a little after it has started.
        if let staysBehind, Date() < staysBehind, NSEvent.pressedMouseButtons == 0 {
            // Not in the middle of coming to the front, where macOS doesn't listen.
            return DispatchQueue.main.async { QuietMoment.stayBehind() }
        }
        staysBehind = nil
        Core.shared.returned()
        Downloads.shared.wake()
    }

    /// A title that was picked in Spotlight. SwiftUI doesn't hear of those on the Mac.
    func application(_ application: NSApplication, continue activity: NSUserActivity, restorationHandler: @escaping ([any NSUserActivityRestoring]) -> Void) -> Bool {
        guard Spotlight.opens(activity) else { return false }
        MainWindow.shared.show()
        return true
    }

    /// A click on PPlay in the Dock. The small window counts as one that can be seen, but isn't what the viewer wants then.
    func applicationShouldHandleReopen(_ app: NSApplication, hasVisibleWindows: Bool) -> Bool {
        guard let window = MainWindow.shared.window, !window.isVisible, !window.isMiniaturized else { return true }
        MainWindow.shared.show()
        return false
    }

    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? { DockMenu.shared.menu() }

    func applicationShouldTerminateAfterLastWindowClosed(_ app: NSApplication) -> Bool { false }

    /// The last position still has to reach the account.
    func applicationShouldTerminate(_ app: NSApplication) -> NSApplication.TerminateReply {
        PlayingNow.shared.model?.close()
        Watching.current?.close()
        guard !Device.isTesting, Core.shared.phase == .ready else { return .terminateNow }
        Keeping.shared.settle(with: .shared)
        Task {
            await Core.shared.save(within: .seconds(5))
            app.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }
}
#endif
