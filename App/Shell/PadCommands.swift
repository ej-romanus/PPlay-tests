#if os(iOS)
import SwiftUI

/// The pages in front, for the menu bar of an iPad.
@MainActor @Observable
final class FrontPages {
    static let shared = FrontPages()

    private(set) var places: Places?
    private(set) var stage: Stage?

    func shows(_ places: Places, _ stage: Stage) { (self.places, self.stage) = (places, stage) }

    /// Neither a film nor the sheet for a new add-on is over them. Of other sheets only the window knows.
    var isFree: Bool { places != nil && stage?.covers != true && places?.addsAddon != true }

    fileprivate func act(_ action: (Places) -> Void) {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        guard isFree, let places, windows.first(where: \.isKeyWindow)?.rootViewController?.presentedViewController == nil else { return }
        action(places)
    }
}

/// What an iPad's menu bar has, and what a held Command key lists. The words and the keys are the Mac's. The film's keys are the player's own.
struct PadCommands: Commands {
    var body: some Commands {
        // The system has settings with these keys itself, and stops the app if a second item has them too.
        CommandGroup(replacing: .appSettings) { GoTo(tr("Settings…"), ",") { $0.choose(.settings) } }
        CommandGroup(replacing: .newItem) {
            GoTo(tr("Open Link…"), "l") { $0.open(.link) }
            GoTo(tr("Add an Add-on…"), nil) { $0.addAddon() }
        }
        // After `textEditing` the system's own Find would come along, and take the keys.
        CommandGroup(after: .pasteboard) { GoTo(tr("Find…"), "f") { $0.find() } }
        CommandGroup(replacing: .toolbar) { GoTo(tr("Reload"), "r") { _ in Core.shared.refresh() } }
        CommandMenu("Go") {
            // The bars and the pages have these keys already.
            GoTo(tr("Back"), nil) { if !$0.isAtStart(of: $0.current) { $0.goBack() } }
            Divider()
            ForEach(TopChoice.all, id: \.self) { choice in GoTo(choice.name, nil) { $0.choose(choice) } }
            Divider()
            GoTo(tr("Downloads"), "d") { $0.open(.downloads) }
            GoTo(tr("Queue"), nil) { $0.openQueue() }
            GoTo(tr("What You’ve Watched"), nil) { $0.openPast() }
        }
    }
}

private struct GoTo: View {
    let name: String
    let key: KeyEquivalent?
    let act: (Places) -> Void

    init(_ name: String, _ key: KeyEquivalent?, act: @escaping (Places) -> Void) { (self.name, self.key, self.act) = (name, key, act) }

    var body: some View {
        Button(name) { FrontPages.shared.act(act) }
            .keyboardShortcut(key.map { KeyboardShortcut($0) })
            .disabled(!FrontPages.shared.isFree)
    }
}
#endif
