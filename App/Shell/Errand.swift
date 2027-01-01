import AppIntents
import SwiftUI

/// Something that is asked of PPlay from outside its window: a message that was tapped, Siri, Spotlight or a shortcut.
enum Errand: Equatable {
    case title(TitleRef), downloads, search, calendar
    /// Plays what the viewer was last at.
    case goOn
    /// Plays this title from where they stopped, or shows it if they are no longer in the middle of it.
    case goOnWith(TitleRef)
    /// A film of the viewer's own.
    case file(URL)
}

extension Errand {
    /// What was tapped in a widget.
    init(_ link: WidgetLink) {
        switch link {
        case .goOn(let type, let id): self = .goOnWith(TitleRef(type: type, id: id, name: ""))
        case .title(let type, let id): self = .title(TitleRef(type: type, id: id, name: ""))
        case .calendar: self = .calendar
        }
    }
}

/// Keeps the last one until there is a window that can do it.
@MainActor @Observable
final class Errands {
    static let shared = Errands()
    var next: Errand?
}

struct RunsErrands: ViewModifier {
    /// Closes the film and the sheets first.
    let clear: (@escaping () -> Void) -> Void
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage
    @Environment(RecentLinks.self) private var recents

    private struct Turn: Equatable {
        var errand: Errand?
        var isReady: Bool
    }

    func body(content: Content) -> some View {
        content.onChange(of: Turn(errand: Errands.shared.next, isReady: core.phase == .ready), initial: true) { _, now in
            guard now.isReady, let errand = now.errand else { return }
            Errands.shared.next = nil
            // It plays already, or is paused.
            if errand == .goOn, stage.showing != nil { return }
            if case .goOnWith(let title) = errand, stage.showing?.title?.id == title.id { return }
            clear { run(errand) }
        }
    }

    private func run(_ errand: Errand) {
        switch errand {
        case .title(let title): places.open(title)
        case .downloads: places.open(.downloads)
        case .search: places.choose(.search)
        case .calendar: places.show(.calendar)
        case .goOn:
            guard let first = core.continueWatching.first else { return places.choose(only: nil) }
            goOn(with: first)
        case .file(let file): stage.play(file: file, recents)
        case .goOnWith(let title):
            guard let kept = core.continueWatching.first(where: { $0.id == title.id && $0.type == title.type }) else { return places.open(title) }
            goOn(with: kept)
        }
    }

    private func goOn(with title: KeptTitle) {
        let kept = HomeKept(title: title)
        stage.play(kept.next, about: kept.film, with: core)
    }
}

// MARK: Siri, Spotlight and Shortcuts

/// These work without anyone setting them up.
struct PPlayShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: GoOnIntent(), phrases: ["Continue watching in \(.applicationName)", "Continue \(.applicationName)"],
                    shortTitle: "Continue watching", systemImageName: "play.fill")
        AppShortcut(intent: WatchTitleIntent(), phrases: ["Watch \(\.$title) in \(.applicationName)", "Play \(\.$title) in \(.applicationName)"],
                    shortTitle: "Watch a title", systemImageName: "film")
        AppShortcut(intent: SearchIntent(), phrases: ["Search in \(.applicationName)", "Find something in \(.applicationName)"],
                    shortTitle: "Search", systemImageName: "magnifyingglass")
        AppShortcut(intent: DownloadsIntent(), phrases: ["Open my downloads in \(.applicationName)"],
                    shortTitle: "Downloads", systemImageName: "arrow.down.circle")
        AppShortcut(intent: CalendarIntent(), phrases: ["Show new episodes in \(.applicationName)"],
                    shortTitle: "New episodes", systemImageName: "calendar")
    }
}
