import AVFoundation
import MediaAccessibility
import SwiftUI
#if os(macOS)
import IOKit.ps
#else
import UniformTypeIdentifiers
#endif

// What iPhone and iPad do in one way and the Mac in another, so that the rest of the app doesn't have to know.
// What only the Mac has is in App/Mac.

#if os(macOS)
typealias PlatformView = NSView
#else
typealias PlatformView = UIView
#endif

/// The device and the system the app runs on. Main thread only.
enum Device {
    /// The player's own classes don't tell Swift yet that they are only for the main thread. Whoever asks from another one waits for it.
    private static func onMain<Value: Sendable>(_ read: @MainActor @Sendable () -> Value) -> Value {
        Thread.isMainThread ? MainActor.assumeIsolated(read) : DispatchQueue.main.sync { MainActor.assumeIsolated(read) }
    }

    /// iOS lets nothing be drawn and may suspend the app. On the Mac a film goes on behind other apps.
    static var appIsAway: Bool {
        #if os(macOS)
        false
        #else
        onMain { UIApplication.shared.applicationState == .background }
        #endif
    }

    /// The film can be seen and may use everything the system has.
    static var appIsActive: Bool {
        #if os(macOS)
        true
        #else
        onMain { UIApplication.shared.applicationState == .active }
        #endif
    }

    /// The viewer is using PPlay right now.
    static var isInFront: Bool {
        #if os(macOS)
        onMain { NSApp.isActive }
        #else
        onMain { UIApplication.shared.applicationState == .active }
        #endif
    }

    /// Its screen is also on a television, or being recorded.
    static var isMirrored: Bool {
        #if os(macOS)
        false
        #else
        onMain { UIApplication.shared.connectedScenes.contains { ($0 as? UIWindowScene)?.traitCollection.sceneCaptureState == .active } }
        #endif
    }

    /// Reads whether the accessibility settings ask for captions with sounds in them. They can change while PPlay is behind other apps, so
    /// it is called whenever PPlay comes back.
    static func readCaptions() {
        let asked = MACaptionAppearanceCopyPreferredCaptioningMediaCharacteristics(.user).takeRetainedValue() as? [String] ?? []
        PlaybackSettings.deviceWantsSounds = asked.contains(AVMediaCharacteristic.transcribesSpokenDialogForAccessibility.rawValue)
    }

    enum Work { case film, frames }

    /// The screen stays on while a film plays, or while frames are collected from two.
    static func stayAwake(_ on: Bool, for work: Work = .film) {
        if on { atWork.insert(work) } else { atWork.remove(work) }
        let on = !atWork.isEmpty
        #if os(macOS)
        guard on == (film == nil) else { return }
        if let film { ProcessInfo.processInfo.endActivity(film) }
        film = on ? ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .idleDisplaySleepDisabled], reason: "A film is playing") : nil
        #else
        onMain { UIApplication.shared.isIdleTimerDisabled = on }
        #endif
    }

    // Swift only takes our word for it that these are for the main thread, because the player's own classes don't say yet that they are.
    nonisolated(unsafe) private(set) static var atWork: Set<Work> = []
    #if os(macOS)
    nonisolated(unsafe) private static var film: NSObjectProtocol?
    #else
    nonisolated(unsafe) private static var opening = UIBackgroundTaskIdentifier.invalid
    #endif

    /// Out of sight, iOS suspends an app within seconds unless it plays something. This asks for about half a minute more.
    static func finishesOpening(_ on: Bool) {
        #if !os(macOS)
        guard on == (opening == .invalid) else { return }
        if on {
            opening = onMain { UIApplication.shared.beginBackgroundTask { finishesOpening(false) } }
        } else {
            let ended = opening
            onMain { UIApplication.shared.endBackgroundTask(ended) }
            opening = .invalid
        }
        #endif
    }

    /// Someone hears what is on the screen, so nothing on it may go away by itself.
    static var readsScreenAloud: Bool {
        #if os(macOS)
        onMain { NSWorkspace.shared.isVoiceOverEnabled }
        #else
        onMain { UIAccessibility.isVoiceOverRunning }
        #endif
    }

    /// Someone finds a button by listening, or by waiting until it is its turn. That takes longer than a look.
    static var needsTime: Bool {
        #if os(macOS)
        readsScreenAloud
        #else
        readsScreenAloud || onMain { UIAccessibility.isSwitchControlRunning }
        #endif
    }

    /// Only the Mac leaves the rest of the screen alive below an open menu.
    static var menuIsOpen: Bool {
        #if os(macOS)
        RunLoop.main.currentMode == .eventTracking
        #else
        false
        #endif
    }

    /// For what can hold a key: it stays on this device, for ten minutes. The Mac only has a mark for that, which apps that keep
    /// what was copied go by.
    static func copyPrivately(_ text: String) {
        #if os(macOS)
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        NSPasteboard.general.setString("", forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType"))
        #else
        UIPasteboard.general.setItems([[UTType.utf8PlainText.identifier: text]],
                                      options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(600)])
        #endif
    }

    #if os(iOS)
    /// A trackpad or a mouse can be there. An iPhone has none.
    static let canHavePointer = UIDevice.current.userInterfaceIdiom == .pad
    #endif

    /// Whether one clicks here instead of tapping, for the words that say so.
    #if os(macOS)
    static let isClicked = true
    #else
    static let isClicked = false
    #endif

    #if os(macOS)
    static let isMac = true
    #else
    static let isMac = false
    #endif

    /// From 0 to 1, or less than 0 where the system doesn't say. `nil` on a Mac, which often has none.
    static var battery: (level: Double, isCharging: Bool)? {
        #if os(macOS)
        nil
        #else
        onMain {
            let device = UIDevice.current
            device.isBatteryMonitoringEnabled = true
            return (Double(device.batteryLevel), device.batteryState == .charging || device.batteryState == .full)
        }
        #endif
    }

    /// Whether power comes out of the wall. A Mac says that even if it has no battery.
    static var isPlugged: Bool {
        #if os(macOS)
        let sources = IOPSCopyPowerSourcesInfo().takeRetainedValue()
        return IOPSGetProvidingPowerSourceType(sources).takeUnretainedValue() as String == "AC Power"
        #else
        battery?.isCharging ?? false
        #endif
    }

    /// The tests run inside the app.
    static let isTesting = ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil
}

extension View {
    /// A sheet on the Mac is as small as what is in it allows, and lists allow anything.
    /// - Parameter isGrown: whether this has grown with the words already, because it was measured or fitted to the window.
    func sheetSize(width: CGFloat, height: CGFloat, isGrown: Bool = false) -> some View {
        #if os(macOS)
        modifier(SheetSize(width: width, height: height, isGrown: isGrown))
        #else
        self
        #endif
    }
}

#if os(macOS)
/// Larger where its words are.
private struct SheetSize: ViewModifier {
    let width, height: Double
    let isGrown: Bool
    @Environment(\.letters) private var letters

    func body(content: Content) -> some View {
        let growth = isGrown ? 1 : letters
        content.frame(width: (width * growth).rounded(), height: (height * growth).rounded())
    }
}
#endif

extension URL {
    /// Debug builds and tests on a Mac stay away from what the real app keeps there. MPVConfigManager says the same.
    private static let folder = Bundle.main.bundleIdentifier?.hasSuffix(".debug") == true ? "PPlay Debug" : "PPlay"

    static let appSupport = applicationSupportDirectory.appending(path: folder, directoryHint: .isDirectory)

    /// For what can be fetched again. On the Mac every program's are together in the usual place.
    static var appCaches: URL {
        #if os(macOS)
        cachesDirectory.appending(path: folder, directoryHint: .isDirectory)
        #else
        cachesDirectory
        #endif
    }
}
