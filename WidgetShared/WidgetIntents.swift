import AppIntents

// What Siri, Spotlight, Shortcuts and the buttons in Control Center ask of PPlay. These are in the app and in its widgets, because
// a button there needs to know them, but the system always runs them in the app.

struct GoOnIntent: AppIntent {
    static let title: LocalizedStringResource = "Continue watching"
    static let description = IntentDescription("Plays what you were last watching, from where you stopped.")
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        #if !PPLAY_WIDGETS
        Errands.shared.next = .goOn
        #endif
        return .result()
    }
}

struct SearchIntent: AppIntent {
    static let title: LocalizedStringResource = "Search films and series"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        #if !PPLAY_WIDGETS
        Errands.shared.next = .search
        #endif
        return .result()
    }
}

struct DownloadsIntent: AppIntent {
    static let title: LocalizedStringResource = "Open downloads"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        #if !PPLAY_WIDGETS
        Errands.shared.next = .downloads
        #endif
        return .result()
    }
}

struct CalendarIntent: AppIntent {
    static let title: LocalizedStringResource = "See new episodes"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        #if !PPLAY_WIDGETS
        Errands.shared.next = .calendar
        #endif
        return .result()
    }
}
