import Observation
import SwiftUI
import UserNotifications

/// A message from the system, with what it opens when it is tapped.
struct Note: Equatable {
    /// A new one with the same name takes the place of the old one.
    var id: String
    var title: String
    var text: String
    /// `nil` for at once.
    var date: Date?
    /// Without a title, the downloads.
    var opens: TitleRef?
}

/// What Notices needs of the system.
protocol NoteCenter: Sendable {
    /// Asks the viewer, but only the first time. False if they don't want any.
    func ask() async -> Bool
    /// The names of those whose time hasn't come.
    func waiting() async -> [String]
    func put(_ note: Note) async
    func remove(_ ids: [String]) async
}

/// Says when an episode comes out and when a download is here, also while PPlay is closed. Both are off until the viewer wants
/// them. No server is needed: the episodes of the next weeks are given to the system beforehand. Main thread only.
@MainActor @Observable
final class Notices {
    enum Subject: String, CaseIterable {
        case episodes = "TellsNewEpisodes", downloads = "TellsDownloads"
    }

    static let shared = Notices()

    private(set) var wanted: Set<Subject>
    /// The system doesn't let PPlay say anything.
    private(set) var isRefused = false
    /// What was tapped, until the window has opened it.
    var tapped: Tap?

    enum Tap: Equatable { case title(TitleRef), downloads }

    @ObservationIgnored private let center: NoteCenter
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private var planned: (at: Date, for: Set<String>)?

    /// The library or the add-ons may know more after this.
    private static let lasts: TimeInterval = 6 * 60 * 60
    private static let episodes = "episode "

    init(center: NoteCenter = SystemNotes(), defaults: UserDefaults = .standard) {
        (self.center, self.defaults) = (center, defaults)
        wanted = Set(Subject.allCases.filter { defaults.bool(forKey: $0.rawValue) })
    }

    /// - Returns: once the viewer has answered the system's question, if there was one.
    func set(_ subject: Subject, _ isOn: Bool) async {
        if isOn {
            // It moves at once, and back if the system refuses.
            wanted.insert(subject)
            isRefused = await !center.ask()
            if isRefused { wanted.remove(subject) }
        } else { wanted.remove(subject) }
        defaults.set(wanted.contains(subject), forKey: subject.rawValue)
        guard subject == .episodes, !wanted.contains(.episodes) else { return }
        planned = nil
        await center.remove(center.waiting().filter { $0.hasPrefix(Self.episodes) })
    }

    // MARK: Downloads

    func say(_ download: Download) async {
        guard wanted.contains(.downloads) else { return }
        await center.put(Self.note(download))
    }

    static func note(_ download: Download) -> Note {
        // The episodes of one series take each other's place, or a season would fill the screen.
        Note(id: "download \(download.title.id)", title: download.title.name,
             text: download.episode.map { "S\($0.season) E\($0.episode) is downloaded." } ?? "It is downloaded.")
    }

    // MARK: Episodes

    /// Gives the system what comes out this month and the next. Does nothing if that was done lately for the same library.
    /// - Parameter isTaken: the page with the calendar is on screen. The core has only one, and that page comes first.
    func plan(with core: Core, isTaken: () -> Bool) async {
        guard wanted.contains(.episodes), core.phase == .ready, !core.isOffline, !isTaken() else { return }
        if let planned, planned.for == core.saved, Date().timeIntervalSince(planned.at) < Self.lasts { return }
        let library = core.saved, this = MonthOfYear(Date(), .viewers)
        var months: [CalendarMonth] = []
        for month in [this, this.moved(by: 1)] {
            guard let answer = await answer(for: month, from: core, isTaken: isTaken) else { break }
            months.append(answer)
        }
        if !isTaken() { core.send(.closeCalendar) }
        // Half of it would take away what is right.
        guard months.count == 2, !Task.isCancelled else { return }
        await give(Self.notes(months, now: Date(), .viewers))
        planned = (Date(), library)
    }

    func give(_ notes: [Note]) async {
        let ids = Set(notes.map(\.id))
        await center.remove(center.waiting().filter { $0.hasPrefix(Self.episodes) && !ids.contains($0) })
        // It may have been turned off while the core was asked.
        guard wanted.contains(.episodes) else { return }
        for note in notes { await center.put(note) }
    }

    private func answer(for month: MonthOfYear, from core: Core, isTaken: () -> Bool) async -> CalendarMonth? {
        core.send(.openCalendar(year: month.year, month: month.month))
        for _ in 0..<150 {
            try? await Task.sleep(for: .milliseconds(200))
            guard !Task.isCancelled, !isTaken() else { return nil }
            guard let answer = core.calendar, MonthOfYear(year: answer.year, month: answer.month) == month else { continue }
            if answer.state == .ready || answer.state == .empty { return answer }
            if answer.state == .failed { return nil }
        }
        return nil
    }

    /// The system keeps no more than 64.
    private static let most = 50
    /// Nobody wants to be woken for an episode.
    private static let morning = 9, night = 22

    /// One for each series and day. What comes out at night is told in the morning.
    static func notes(_ months: [CalendarMonth], now: Date, _ calendar: Calendar) -> [Note] {
        var seen: Set<String> = [], notes: [Note] = [], counts: [String: Int] = [:]
        // The months overlap by a day. A season of 0 has the specials.
        let coming = months.flatMap(\.episodes).filter { now < $0.released && $0.season != 0 && seen.insert($0.id).inserted }
        for episode in coming.sorted(by: { $0.released < $1.released }) {
            let date = told(episode.released, calendar), day = calendar.startOfDay(for: date)
            let id = "\(episodes)\(episode.title) \(Int(day.timeIntervalSince1970))"
            counts[id, default: 0] += 1
            if let place = notes.firstIndex(where: { $0.id == id }) {
                notes[place].text = "\(counts[id, default: 0]) new episodes are out."
            } else {
                let detail = CalendarWords.detail(episode)
                notes.append(Note(id: id, title: episode.name, text: detail.isEmpty ? "A new episode is out." : "\(detail) is out.", date: date, opens: episode.ref))
            }
        }
        return Array(notes.prefix(most))
    }

    private static func told(_ released: Date, _ calendar: Calendar) -> Date {
        let hour = calendar.component(.hour, from: released), day = calendar.startOfDay(for: released)
        if hour >= morning, hour < night { return released }
        let next = hour < morning ? day : calendar.day(day, plus: 1)
        return calendar.date(bySettingHour: morning, minute: 0, second: 0, of: next) ?? released
    }
}

// MARK: The system

struct SystemNotes: NoteCenter {
    private static let title = "title"

    func ask() async -> Bool { (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])) ?? false }

    func waiting() async -> [String] { await UNUserNotificationCenter.current().pendingNotificationRequests().map(\.identifier) }

    func remove(_ ids: [String]) async { UNUserNotificationCenter.current().removePendingNotificationRequests(withIdentifiers: ids) }

    func put(_ note: Note) async {
        let content = UNMutableNotificationContent()
        (content.title, content.body, content.sound) = (note.title, note.text, .default)
        content.threadIdentifier = note.opens?.id ?? "downloads"
        if let title = note.opens, let data = try? JSONEncoder().encode(title) { content.userInfo = [Self.title: data] }
        // By how long it still takes, so that it stays the same moment in another time zone.
        let trigger = note.date.map { UNTimeIntervalNotificationTrigger(timeInterval: max(1, $0.timeIntervalSinceNow), repeats: false) }
        try? await UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: note.id, content: content, trigger: trigger))
    }

    static func tap(_ content: UNNotificationContent) -> Notices.Tap {
        (content.userInfo[title] as? Data).flatMap { try? JSONDecoder().decode(TitleRef.self, from: $0) }.map { .title($0) } ?? .downloads
    }
}

/// Hears what was tapped. The system wants to know it before the app has started all the way.
final class NoteTaps: NSObject, UNUserNotificationCenterDelegate {
    static let shared = NoteTaps()

    func listen() { UNUserNotificationCenter.current().delegate = self }

    // Not the ones with `async`: the system wants its answer on the main thread, and those give it on any.

    /// Also while PPlay is on screen, but never with a sound over a film.
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                withCompletionHandler answer: @escaping (UNNotificationPresentationOptions) -> Void) {
        DispatchQueue.main.async { answer([.banner, .list]) }
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                withCompletionHandler done: @escaping () -> Void) {
        let isTap = response.actionIdentifier == UNNotificationDefaultActionIdentifier, tap = SystemNotes.tap(response.notification.request.content)
        DispatchQueue.main.async {
            MainActor.assumeIsolated { if isTap { Notices.shared.tapped = tap } }
            done()
        }
    }
}

/// Plans the messages of the next weeks once the app is quiet, and opens what was tapped.
struct PlansNotices: ViewModifier {
    let places: Places
    /// Closes what is in the way.
    let clear: (@escaping () -> Void) -> Void
    @Environment(Core.self) private var core
    @Environment(\.scenePhase) private var scene

    private struct Asked: Equatable {
        var isWanted, isReady, isActive: Bool
        var library: Set<String>
    }

    func body(content: Content) -> some View {
        let notices = Notices.shared
        content
            .task(id: Asked(isWanted: notices.wanted.contains(.episodes), isReady: core.phase == .ready, isActive: scene == .active, library: core.saved)) {
                guard !Device.isTesting, scene == .active, notices.wanted.contains(.episodes) else { return }
                do { try await Task.sleep(for: .seconds(15)) } catch { return }
                await notices.plan(with: core) { places.current == .calendar }
            }
            .onChange(of: notices.tapped, initial: true) { _, tapped in
                guard let tapped else { return }
                notices.tapped = nil
                clear {
                    switch tapped {
                    case .title(let title): places.open(title)
                    case .downloads: places.open(.downloads)
                    }
                }
            }
    }
}
