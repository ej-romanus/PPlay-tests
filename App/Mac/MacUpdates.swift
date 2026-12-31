#if os(macOS)
import Observation
import SwiftUI
import _Updates

/// Keeps the Mac app up to date by itself. Sparkle looks every few hours whether there is a newer version, loads it while
/// PPlay goes on, and puts it in PPlay's place when PPlay quits. Only versions signed with PPlay's own key are taken: see
/// scripts/update.py, which releases them.
@MainActor @Observable
final class MacUpdates: NSObject, SPUUpdaterDelegate {
    static let shared = MacUpdates()

    /// The number of a newer version that is loaded and waits for PPlay to quit.
    private(set) var ready: String?
    @ObservationIgnored private var install: (() -> Void)?
    @ObservationIgnored private lazy var sparkle = SPUStandardUpdaterController(startingUpdater: false, updaterDelegate: self, userDriverDelegate: nil)

    /// macOS runs an app that was opened where it was downloaded from a hidden place, and nothing can be replaced there.
    static func isHidden(_ place: String = Bundle.main.bundlePath) -> Bool { place.contains("/AppTranslocation/") }

    func start() {
        // Xcode's own builds stay as they are.
        #if !DEBUG
        sparkle.startUpdater()
        #endif
    }

    /// Asked for by the viewer, so it also says when there is nothing newer.
    func check() { sparkle.checkForUpdates(nil) }

    /// Quits PPlay, which saves first, and opens the new version.
    func restart() { install?() }

    func wait(for version: String, install: @escaping () -> Void) { (ready, self.install) = (version, install) }

    /// Changes to the new version now that nobody would notice. See QuietMoment.
    private func restartQuietly() {
        QuietMoment.leave()
        restart()
    }

    func updater(_ updater: SPUUpdater, willInstallUpdateOnQuit item: SUAppcastItem, immediateInstallationBlock: @escaping () -> Void) -> Bool {
        wait(for: item.versionString, install: immediateInstallationBlock)
        QuietMoment.shared.wait { [weak self] in self?.restartQuietly() }
        return true
    }
}

/// In the app's own menu.
struct UpdateItem: View {
    private let updates = MacUpdates.shared

    var body: some View {
        if updates.ready == nil { Button("Check for Updates…") { updates.check() } } else { Button("Restart to Update") { updates.restart() } }
    }
}

/// On the page of this version.
struct UpdateLine: View {
    private let updates = MacUpdates.shared

    var body: some View {
        Card {
            Button { updates.ready == nil ? updates.check() : updates.restart() } label: {
                if let ready = updates.ready { Line(text: tr("Restart to update"), icon: .refresh, value: ready) } else { Line(text: tr("Check for updates"), icon: .refresh) }
            }
            .buttonStyle(.press)
        }
        Remark(MacUpdates.isHidden() ? tr("PPlay can’t update itself from where it is now. Quit it, move it to your Applications folder and open it there.")
            : tr("PPlay loads a new version by itself, and changes to it when you quit or while you don’t use it."))
    }
}

/// On Home, once a new version is there, or when none can come.
struct UpdateCard: View {
    private let updates = MacUpdates.shared

    var body: some View {
        if updates.ready != nil {
            ShortCard(icon: .refresh, title: tr("A new version is ready"), text: tr("PPlay changes to it when you quit, or while you don’t use it."), act: (tr("Restart"), { updates.restart() }))
        } else if MacUpdates.isHidden() {
            ShortCard(icon: .refresh, title: tr("Move PPlay to Applications"), text: tr("Quit it, drag it there and open it again. Then it updates itself."))
        }
    }
}
#endif
