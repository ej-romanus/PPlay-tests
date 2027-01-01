#if os(macOS)
import SwiftUI

/// Where the menu bar leads: PPlay's own settings, a link to open, the pages and what to do with them.
struct PlaceCommands: Commands {
    var body: some Commands {
        CommandGroup(after: .appInfo) { UpdateItem() }
        CommandGroup(replacing: .appSettings) { GoTo(tr("Settings…"), ",") { $0.choose(.settings) } }
        CommandGroup(replacing: .newItem) {
            GoTo(tr("Open File…"), "o") { _ in FilePanel.open() }
            GoTo(tr("Open Link…"), "l") { $0.open(.link) }
            RecentItems()
            Divider()
            GoTo(tr("Add an Add-on…"), nil) { $0.addAddon() }
        }
        CommandGroup(replacing: .saveItem) { CloseItem() }
        CommandGroup(after: .textEditing) { GoTo(tr("Find…"), "f") { $0.find() } }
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
            GoTo(tr("Queue"), nil) { $0.openQueue() }
            GoTo(tr("What You’ve Watched"), nil) { $0.openPast() }
            GoTo(tr("Account"), nil) { $0.open(.account) }
            GoTo("Letterboxd", nil) { $0.open(.letterboxd) }
        }
        CommandGroup(replacing: .help) {
            GoTo(tr("Tips"), nil) { $0.open(.tips) }
            GoTo(tr("Share PPlay…"), nil) { $0.open(.share) }
            GoTo(tr("This Version"), nil) { $0.open(.version) }
            Divider()
            GoTo(tr("Acknowledgements"), nil) { $0.open(.acknowledgements) }
        }
    }
}

private struct CloseItem: View {
    var body: some View {
        Button("Close") {
            let front = NSApp.keyWindow
            if front === MainWindow.shared.window { MainWindow.shared.close() } else { front?.performClose(nil) }
        }
        .keyboardShortcut("w")
    }
}

/// The links and files opened lately.
private struct RecentItems: View {
    var body: some View {
        let recents = MainWindow.shared.recents, links = recents?.links.prefix(10) ?? []
        Menu("Open Recent") {
            ForEach(links) { link in
                Button(link.title) {
                    MainWindow.shared.show()
                    if let recents, let stage = MainWindow.shared.stage { stage.play(link, from: recents) }
                }
            }
            Divider()
            Button("Clear Menu") { recents?.clear() }
        }
        .disabled(links.isEmpty || !MainWindow.shared.showsPages)
    }
}

@MainActor
enum FilePanel {
    static func open() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = FilmFile.types
        panel.begin { answer in
            if answer == .OK, let file = panel.url { Errands.shared.next = .file(file) }
        }
    }
}

/// What a right-click on PPlay in the Dock offers.
@MainActor
final class DockMenu: NSObject {
    static let shared = DockMenu()

    func menu() -> NSMenu {
        let menu = NSMenu()
        if let model = PlayingNow.shared.model {
            add(model.paused ? tr("Play") : tr("Pause"), #selector(toggle), to: menu)
        } else if let kept = Core.shared.continueWatching.first {
            add(tr("Continue \(kept.name)"), #selector(goOn), to: menu)
        }
        add(tr("Search"), #selector(search), to: menu)
        add(tr("New Episodes"), #selector(calendar), to: menu)
        add(tr("Downloads"), #selector(downloads), to: menu)
        return menu
    }

    private func add(_ name: String, _ action: Selector, to menu: NSMenu) { menu.addItem(withTitle: name, action: action, keyEquivalent: "").target = self }

    @objc private func toggle() { PlayingNow.shared.model?.togglePlay() }
    @objc private func goOn() { run(.goOn) }
    @objc private func search() { run(.search) }
    @objc private func calendar() { run(.calendar) }
    @objc private func downloads() { run(.downloads) }

    private func run(_ errand: Errand) {
        // The window may be closed, and only it can do any of this.
        NSApp.activate()
        MainWindow.shared.show()
        Errands.shared.next = errand
    }
}

/// Something that the pages do. Not while a film or a sheet is over them.
private struct GoTo: View {
    let name: String
    let key: KeyEquivalent?
    let isPossible: @MainActor () -> Bool
    let act: (Places) -> Void

    init(_ name: String, _ key: KeyEquivalent?, when isPossible: @escaping @MainActor () -> Bool = { MainWindow.shared.showsPages }, act: @escaping (Places) -> Void) {
        (self.name, self.key, self.isPossible, self.act) = (name, key, isPossible, act)
    }

    var body: some View {
        Button(name) {
            // It may be closed, or behind the small window.
            MainWindow.shared.show()
            if let places = MainWindow.shared.places { act(places) }
        }
        .keyboardShortcut(key.map { KeyboardShortcut($0) })
        .disabled(!isPossible())
    }
}
#endif
