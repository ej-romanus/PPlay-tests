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

    func updater(_ updater: SPUUpdater, willInstallUpdateOnQuit item: SUAppcastItem, immediateInstallationBlock: @escaping () -> Void) -> Bool {
        wait(for: item.versionString, install: immediateInstallationBlock)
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
            : tr("PPlay loads a new version by itself, and changes to it the next time it quits."))
    }
}

/// On Home, once a new version is there, or when none can come.
struct UpdateCard: View {
    private let updates = MacUpdates.shared
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        if let words {
            HStack(spacing: 12) {
                HStack(spacing: 12) {
                    IconView(.refresh).foregroundStyle(theme.ink)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(words.title).lettering(15, .semibold)
                        Text(words.text).lettering(13).foregroundStyle(theme.muted)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
                if updates.ready != nil {
                    Button { updates.restart() } label: {
                        Text("Restart").lettering(15, .bold).foregroundStyle(theme.ink)
                            .padding(.horizontal, 14).frame(minHeight: 44)
                            .background(theme.selected, in: .rect(cornerRadius: theme.smallCorner))
                    }
                    .buttonStyle(.press)
                }
            }
            .padding(.leading, 16).padding(.trailing, 8).padding(.vertical, 8)
            .frame(maxWidth: 560, minHeight: 60)
            .background(theme.surface, in: RoundedRectangle(cornerRadius: min(theme.corner, 30)))
            .padding(.horizontal, measures.margin)
        }
    }

    private var words: (title: String, text: String)? {
        if updates.ready != nil { return (tr("A new version is ready"), tr("It’s there the next time you open PPlay.")) }
        return MacUpdates.isHidden() ? (tr("Move PPlay to Applications"), tr("Quit it, drag it there and open it again. Then it updates itself.")) : nil
    }
}
#endif
