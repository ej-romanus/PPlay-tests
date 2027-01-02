import Observation
import SwiftUI

/// What comes out soon of the series in the library, for whoever isn't looking at the calendar. The core has one month open at a
/// time, so everybody but the calendar's own page asks here. Main thread only.
@MainActor @Observable
final class ComingSoon {
    static let shared: ComingSoon = {
        #if DEBUG
        if CoreNetwork.isDemo { return ComingSoon(file: CoreNetwork.demoFolder.appending(path: "ComingSoon.json")) }
        #endif
        return ComingSoon(file: .appCaches.appending(path: "ComingSoon.json"))
    }()

    /// Of the next weeks, in order. The last launch's, until there is an answer.
    private(set) var episodes: [CalendarMonth.Coming] = []

    @ObservationIgnored private let file: URL
    @ObservationIgnored private var latest: (months: [CalendarMonth], at: Date, library: Set<String>)?
    @ObservationIgnored private var asking: Task<[CalendarMonth]?, Never>?

    /// The library or the add-ons may know more after this.
    private static let lasts: TimeInterval = 6 * 60 * 60
    /// Enough for a launch in some days that has no connection.
    private nonisolated static let ahead = 15
    private static let disk = DispatchQueue(label: "com.pplay.coming", qos: .utility)

    init(file: URL) {
        self.file = file
        if let data = try? Data(contentsOf: file), let saved = try? JSONDecoder().decode([CalendarMonth.Coming].self, from: data) { episodes = saved }
    }

    /// This month and the next. `nil` when the core or the add-ons have no answer.
    /// - Parameter isTaken: the page with the calendar is on screen, and that comes first.
    func months(from core: Core, isTaken: @escaping () -> Bool) async -> [CalendarMonth]? {
        guard core.phase == .ready, !core.isOffline, !isTaken() else { return nil }
        let this = MonthOfYear(Date(), .viewers), library = core.saved
        if let latest, latest.library == library, let first = latest.months.first, MonthOfYear(year: first.year, month: first.month) == this,
           Date().timeIntervalSince(latest.at) < Self.lasts { return latest.months }
        if let asking { return await asking.value }
        let task = Task { await ask(for: [this, this.moved(by: 1)], from: core, isTaken: isTaken) }
        asking = task
        let months = await task.value
        asking = nil
        if let months { take(months, library: library) }
        return months
    }

    /// What there is to show before the core has an answer. The last launch's only has the next days.
    func known(library: Set<String>, now: Date, _ calendar: Calendar) -> [CalendarMonth] {
        if let latest, latest.library == library, now.timeIntervalSince(latest.at) < Self.lasts { return latest.months }
        let wanted = episodes.filter { library.contains($0.title) }
        return Dictionary(grouping: wanted) { MonthOfYear($0.released, calendar) }
            .map { CalendarMonth(year: $0.key.year, month: $0.key.month, state: .loading, episodes: $0.value) }
    }

    /// The calendar's own page asked, so Home needn't.
    func take(_ months: [CalendarMonth], library: Set<String>) {
        latest = (months, Date(), library)
        keep(Self.soon(months, now: Date(), .viewers))
    }

    /// Half of it would be taken for all of it.
    private func ask(for months: [MonthOfYear], from core: Core, isTaken: () -> Bool) async -> [CalendarMonth]? {
        var found: [CalendarMonth] = []
        for month in months {
            guard let answer = await answer(for: month, from: core, isTaken: isTaken) else { break }
            found.append(answer)
        }
        if !isTaken() { core.send(.closeCalendar) }
        return found.count == months.count ? found : nil
    }

    private func answer(for month: MonthOfYear, from core: Core, isTaken: () -> Bool) async -> CalendarMonth? {
        core.send(.openCalendar(year: month.year, month: month.month))
        for _ in 0..<150 {
            try? await Task.sleep(for: .milliseconds(200))
            guard !isTaken() else { return nil }
            guard let answer = core.calendar, MonthOfYear(year: answer.year, month: answer.month) == month else { continue }
            if answer.state == .ready || answer.state == .empty { return answer }
            if answer.state == .failed { return nil }
        }
        return nil
    }

    private func keep(_ next: [CalendarMonth.Coming]) {
        guard next != episodes else { return }
        episodes = next
        Self.disk.async { [file] in
            guard let data = try? JSONEncoder().encode(next) else { return }
            try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? data.write(to: file, options: .atomic)
        }
    }

    /// From today on. The months overlap by a day, and a season of 0 has the specials.
    nonisolated static func soon(_ months: [CalendarMonth], now: Date, _ calendar: Calendar) -> [CalendarMonth.Coming] {
        var seen: Set<String> = []
        let today = calendar.startOfDay(for: now), end = calendar.day(now, plus: ahead)
        return months.flatMap(\.episodes)
            .filter { !($0.released < today) && $0.released < end && $0.season != 0 && seen.insert($0.id).inserted }
            .sorted { ($0.released, $0.id) < ($1.released, $1.id) }
    }
}

/// The next episode of a series, or all of those that come out on one day.
struct ComingUp: Identifiable, Equatable {
    var episode: CalendarMonth.Coming
    /// At its start.
    var day: Date
    var count = 1

    var id: String { episode.title }

    /// Each series once, for today and the six days after it, in which every weekday is there once.
    /// - Parameter library: the ids in it. What was taken out since then is left out.
    static func week(_ episodes: [CalendarMonth.Coming], library: Set<String>, now: Date, _ calendar: Calendar) -> [ComingUp] {
        let today = calendar.startOfDay(for: now), end = calendar.day(now, plus: 7)
        var found: [ComingUp] = []
        for episode in episodes where library.contains(episode.title) && !(episode.released < today) && episode.released < end {
            let day = calendar.startOfDay(for: episode.released)
            if let place = found.firstIndex(where: { $0.id == episode.title }) {
                if found[place].day == day { found[place].count += 1 }
            } else { found.append(ComingUp(episode: episode, day: day)) }
        }
        return found
    }

    /// "Today", "Tomorrow" or "Wednesday"
    func when(now: Date, _ calendar: Calendar) -> String {
        switch day {
        case calendar.day(now, plus: 0): tr("Today")
        case calendar.day(now, plus: 1): tr("Tomorrow")
        default: CalendarWords.weekdayName(day, calendar)
        }
    }

    /// "S2 E5", "3 episodes" or, for its first, "Season 2"
    var what: String {
        if count > 1 { return tr("\(count: count) episodes") }
        if episode.episode == 1, let season = episode.season { return tr("Season \(season)") }
        return AnimeCounts.shared.number(title: episode.title, season: episode.season, episode: episode.episode) ?? tr("New episode")
    }
}

/// Home's row of them.
struct ComingUpRow: View {
    let coming: [ComingUp]
    @Environment(Places.self) private var places

    var body: some View {
        // The titles stay the same at midnight, and only these words change.
        let now = Today.shared.start
        HomeSection(name: tr("Coming this week"), open: { places.choose(.calendar) }) {
            Strip { ForEach(coming) { ComingUpCard(coming: $0, when: $0.when(now: now, .viewers)) } }
        }
    }
}

private struct ComingUpCard: View {
    let coming: ComingUp
    /// "Today"
    let when: String
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let episode = coming.episode, size = measures.poster
        let poster = Poster(id: episode.title, type: episode.type, name: episode.name, poster: episode.poster, shape: .poster)
        TitleCard(title: TitleRef(poster), preview: poster, art: { TitlePicture(title: TitleRef(poster), size: size) }) {
            VStack(alignment: .leading, spacing: 6) {
                PosterView(title: TitleRef(poster), size: size)
                VStack(alignment: .leading, spacing: 1) {
                    Text(when).lettering(14, .semibold).foregroundStyle(theme.text)
                    Text(coming.what).lettering(13).foregroundStyle(theme.muted)
                }
                .lineLimit(1)
            }
            .frame(width: size.width, alignment: .leading)
        }
        .accessibilityLabel("\(poster.name), \(coming.what), \(when)")
        .titleMenu(poster)
    }
}

/// Asks what is coming once the app is quiet, for Home's row.
struct AsksWhatIsComing: ViewModifier {
    @Environment(Places.self) private var places
    @Environment(Core.self) private var core
    @Environment(\.scenePhase) private var scene

    private struct Asked: Equatable {
        var isWanted, isReady, isOffline, isActive: Bool
        var library: Set<String>
    }

    func body(content: Content) -> some View {
        let asked = Asked(isWanted: HomeShelf.shared.order.showsComing, isReady: core.phase == .ready, isOffline: core.isOffline, isActive: scene == .active,
                          library: core.saved)
        content
            .task(id: asked) {
                guard !Device.isTesting, asked.isWanted, asked.isReady, asked.isActive, !asked.isOffline, !asked.library.isEmpty else { return }
                // Home's own rows and pictures come first.
                do { try await Task.sleep(for: .seconds(3)) } catch { return }
                _ = await ComingSoon.shared.months(from: core) { places.current == .calendar }
            }
    }
}
