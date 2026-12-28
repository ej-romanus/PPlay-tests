#if os(macOS)
import SwiftUI

/// Where the menu bar leads: PPlay's own settings, a link to open, the pages and what to do with them.
struct PlaceCommands: Commands {
    var body: some Commands {
        CommandGroup(after: .appInfo) { UpdateItem() }
        CommandGroup(replacing: .appSettings) { GoTo(tr("Settings…"), ",") { $0.choose(.settings) } }
        CommandGroup(replacing: .newItem) {
            GoTo(tr("Open Link…"), "o") { $0.open(.link) }
            GoTo(tr("Add an Add-on…"), nil) { $0.addAddon() }
        }
        CommandGroup(after: .textEditing) { GoTo(tr("Find…"), "f") { $0.choose(.search) } }
        CommandGroup(replacing: .toolbar) {
            GoTo(tr("Reload"), "r") { _ in Core.shared.refresh() }
            Divider()
        }
        CommandMenu("Go") {
            GoTo(tr("Back"), "[", when: { MainWindow.shared.canGoBack }) { $0.goBack() }
            Divider()
            // The same keys as in the bar at the top.
            ForEach(Array((TopChoice.all + [.place(.addons), .place(.settings)]).enumerated()), id: \.element) { index, choice in
                GoTo(choice.name, KeyEquivalent(Character("\(index + 1)"))) { $0.choose(choice) }
            }
            Divider()
            GoTo(tr("Downloads"), "d") { $0.open(.downloads) }
            GoTo(tr("What You’ve Watched"), nil) { $0.openPast() }
            GoTo(tr("Account"), nil) { $0.open(.account) }
            GoTo("Letterboxd", nil) { $0.open(.letterboxd) }
        }
        CommandGroup(replacing: .help) { GoTo(tr("Acknowledgements"), nil) { $0.open(.acknowledgements) } }
    }
}

/// Something that the pages do. Not while a film or a sheet is over them.
private struct GoTo: View {
    let name: String
    let key: KeyEquivalent?
    let isPossible: @MainActor () -> Bool
    let act: (Places) -> Void
    @Environment(\.openWindow) private var openWindow

    init(_ name: String, _ key: KeyEquivalent?, when isPossible: @escaping @MainActor () -> Bool = { MainWindow.shared.showsPages }, act: @escaping (Places) -> Void) {
        (self.name, self.key, self.isPossible, self.act) = (name, key, isPossible, act)
    }

    var body: some View {
        Button(name) {
            // It may be closed, or behind the small window.
            openWindow(id: "main")
            if let places = MainWindow.shared.places { act(places) }
        }
        .keyboardShortcut(key.map { KeyboardShortcut($0) })
        .disabled(!isPossible())
    }
}
#endif
