import AppIntents
import SwiftUI

/// Something that is asked of PPlay from outside its window: a message that was tapped, Siri, Spotlight or a shortcut.
enum Errand: Equatable {
    case title(TitleRef), downloads, search, calendar
    /// Plays what the viewer was last at.
    case goOn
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
            guard let kept = core.continueWatching.first.map({ HomeKept(title: $0) }) else { return places.choose(only: nil) }
            stage.play(kept.next, about: kept.film, with: core)
        }
    }
}

// MARK: Siri, Spotlight and Shortcuts

struct GoOnIntent: AppIntent {
    static let title: LocalizedStringResource = "Continue watching"
    static let description = IntentDescription("Plays what you were last watching, from where you stopped.")
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        Errands.shared.next = .goOn
        return .result()
    }
}

struct SearchIntent: AppIntent {
    static let title: LocalizedStringResource = "Search films and series"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        Errands.shared.next = .search
        return .result()
    }
}

struct DownloadsIntent: AppIntent {
    static let title: LocalizedStringResource = "Open downloads"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        Errands.shared.next = .downloads
        return .result()
    }
}

struct CalendarIntent: AppIntent {
    static let title: LocalizedStringResource = "See new episodes"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        Errands.shared.next = .calendar
        return .result()
    }
}

/// These work without anyone setting them up.
struct PPlayShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: GoOnIntent(), phrases: ["Continue watching in \(.applicationName)", "Continue \(.applicationName)"],
                    shortTitle: "Continue watching", systemImageName: "play.fill")
        AppShortcut(intent: SearchIntent(), phrases: ["Search in \(.applicationName)", "Find something in \(.applicationName)"],
                    shortTitle: "Search", systemImageName: "magnifyingglass")
        AppShortcut(intent: DownloadsIntent(), phrases: ["Open my downloads in \(.applicationName)"],
                    shortTitle: "Downloads", systemImageName: "arrow.down.circle")
        AppShortcut(intent: CalendarIntent(), phrases: ["Show new episodes in \(.applicationName)"],
                    shortTitle: "New episodes", systemImageName: "calendar")
    }
}
