import Foundation

/// A month as the core counts them.
struct MonthOfYear: Hashable {
    var year: Int
    var month: Int

    init(year: Int, month: Int) { (self.year, self.month) = (year, month) }

    init(_ day: Date, _ calendar: Calendar) {
        self.init(year: calendar.component(.year, from: day), month: calendar.component(.month, from: day))
    }

    func moved(by months: Int) -> MonthOfYear {
        let count = year * 12 + month - 1 + months
        return MonthOfYear(year: count / 12, month: count % 12 + 1)
    }

    func first(_ calendar: Calendar) -> Date {
        // At noon, because in some places a clock change leaves out midnight.
        let noon = calendar.date(from: DateComponents(year: year, month: month, day: 1, hour: 12))
        return calendar.startOfDay(for: noon ?? .distantPast)
    }
}

struct Week: Identifiable, Equatable {
    /// Each at its start.
    var days: [Date]
    /// Its first day.
    var id: Date
}

extension Calendar {
    /// The viewer's own week, time zone and language. The core's months are the Gregorian ones.
    static var viewers: Calendar { viewers(like: .current) }

    static func viewers(like current: Calendar) -> Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.locale = current.locale ?? .current
        calendar.timeZone = current.timeZone
        calendar.firstWeekday = current.firstWeekday
        return calendar
    }

    /// So many days later, whatever the clock does in between.
    func day(_ day: Date, plus days: Int) -> Date {
        let noon = startOfDay(for: day).addingTimeInterval(12 * 3600)
        return startOfDay(for: date(byAdding: .day, value: days, to: noon) ?? noon)
    }

    func week(of day: Date) -> Week {
        let first = self.day(day, plus: -((component(.weekday, from: day) - firstWeekday + 7) % 7))
        return Week(days: (0..<7).map { self.day(first, plus: $0) }, id: first)
    }

    /// Whole weeks, so the first and the last can have days of other months.
    func weeks(of month: MonthOfYear) -> [Week] {
        var weeks = [week(of: month.first(self))]
        let end = month.moved(by: 1).first(self)
        while let last = weeks.last {
            let next = day(last.id, plus: 7)
            guard next < end else { break }
            weeks.append(week(of: next))
        }
        return weeks
    }

    /// The weeks of a month with one more on each side. Those two lie wholly in other months.
    func weeksAround(_ month: MonthOfYear) -> [Week] {
        let weeks = weeks(of: month)
        guard let first = weeks.first, let last = weeks.last else { return weeks }
        return [week(of: day(first.id, plus: -7))] + weeks + [week(of: day(last.id, plus: 7))]
    }

    /// The month whose week this is, when it stands beside those of `month`.
    func month(of week: Week, beside month: MonthOfYear) -> MonthOfYear {
        guard let first = week.days.first, let last = week.days.last else { return month }
        if last < month.first(self) { return MonthOfYear(last, self) }
        return first < month.moved(by: 1).first(self) ? month : MonthOfYear(first, self)
    }

    /// The same weekday of another week, or the nearest one that is still in the month.
    func day(like day: Date, in week: Week, of month: MonthOfYear) -> Date {
        let same = week.days[(component(.weekday, from: day) - firstWeekday + 7) % 7]
        if MonthOfYear(same, self) == month { return same }
        let others = week.days.filter { MonthOfYear($0, self) == month }
        return (same < month.first(self) ? others.first : others.last) ?? same
    }
}

/// What comes out of one series on one day.
struct ComingGroup: Identifiable, Equatable {
    var first: CalendarMonth.Coming
    var others: [CalendarMonth.Coming] = []

    var id: String { first.id }
    var count: Int { others.count + 1 }

    /// Each series once, where its first episode stands.
    static func all(of episodes: [CalendarMonth.Coming]) -> [ComingGroup] {
        var groups: [ComingGroup] = []
        for episode in episodes {
            if let place = groups.firstIndex(where: { $0.first.title == episode.title }) { groups[place].others.append(episode) }
            else { groups.append(ComingGroup(first: episode)) }
        }
        return groups
    }
}

/// What comes out on each of the viewer's own days.
struct ComingDays: Equatable {
    struct Day: Identifiable, Equatable {
        var date: Date
        var episodes: [CalendarMonth.Coming]
        var id: Date { date }
    }

    /// Those with episodes, in order.
    private(set) var days: [Day] = []

    /// The core sends a day more on both sides of a month, because it doesn't know the viewer's time zone. Those days
    /// aren't whole, so they are left out.
    init(_ months: [CalendarMonth], _ calendar: Calendar) {
        var found: [Date: [CalendarMonth.Coming]] = [:]
        for month in months {
            let own = MonthOfYear(year: month.year, month: month.month)
            for episode in month.episodes where MonthOfYear(episode.released, calendar) == own {
                found[calendar.startOfDay(for: episode.released), default: []].append(episode)
            }
        }
        days = found.sorted { $0.key < $1.key }.map { date, episodes in
            let inOrder = episodes.enumerated().sorted { ($0.element.released, $0.offset) < ($1.element.released, $1.offset) }
            return Day(date: date, episodes: inOrder.map(\.element))
        }
    }

    func groups(on day: Date) -> [ComingGroup] { ComingGroup.all(of: on(day)) }

    func on(_ day: Date) -> [CalendarMonth.Coming] { days.first { $0.date == day }?.episodes ?? [] }

    /// From the first one up to the second, without that one.
    func between(_ start: Date, _ end: Date) -> [Day] { days.filter { !($0.date < start) && $0.date < end } }
}

enum CalendarWords {
    private static func style(_ calendar: Calendar) -> Date.FormatStyle {
        Date.FormatStyle(locale: calendar.locale ?? .current, calendar: calendar, timeZone: calendar.timeZone)
    }

    /// "Today", "Tomorrow" or "Sunday 27 December", in the order of the viewer's language.
    static func day(_ day: Date, today: Date, _ calendar: Calendar) -> String {
        switch day {
        case calendar.day(today, plus: -1): tr("Yesterday")
        case calendar.day(today, plus: 0): tr("Today")
        case calendar.day(today, plus: 1): tr("Tomorrow")
        default: date(day, calendar)
        }
    }

    static func date(_ day: Date, _ calendar: Calendar) -> String { day.formatted(style(calendar).weekday(.wide).day().month(.wide)).asHeading }

    /// "Fri"
    static func weekday(_ day: Date, _ calendar: Calendar) -> String { day.formatted(style(calendar).weekday(.abbreviated)) }

    /// "Friday"
    static func weekdayName(_ day: Date, _ calendar: Calendar) -> String { day.formatted(style(calendar).weekday(.wide)).asHeading }

    /// Only the number. Japanese would write the word for "day" behind it, for which a week has no room.
    static func number(_ day: Date, _ calendar: Calendar) -> String { "\(calendar.component(.day, from: day))" }

    /// "December", or "January 2027" in another year than this.
    static func month(_ month: MonthOfYear, today: Date, _ calendar: Calendar) -> String {
        let names = calendar.standaloneMonthSymbols
        let name = names.indices.contains(month.month - 1) ? names[month.month - 1] : ""
        return month.year == calendar.component(.year, from: today) ? name : month.first(calendar).formatted(style(calendar).month(.wide).year())
    }

    /// "S2 E1, Reply"
    static func detail(_ episode: CalendarMonth.Coming) -> String {
        let number = AnimeCounts.shared.number(title: episode.title, season: episode.season, episode: episode.episode)
        return [number, name(episode)].compactMap { $0 }.joined(separator: ", ")
    }

    /// "S2 E1 and E2" or "S2, 5 episodes" where more of a series come out on one day.
    static func detail(_ group: ComingGroup) -> String {
        guard let other = group.others.first else { return detail(group.first) }
        let first = group.first, season = first.season.flatMap { season in group.others.allSatisfy { $0.season == season } ? season : nil }
        if group.count == 2, season != nil, let next = other.episode, let number = AnimeCounts.shared.number(title: first.title, season: first.season, episode: first.episode) {
            return Words.list([number, "E\(next)"])
        }
        return [season.map { "S\($0)" }, count(group.count)].compactMap { $0 }.joined(separator: ", ")
    }

    static func spoken(_ group: ComingGroup) -> String {
        group.others.isEmpty ? spoken(group.first) : "\(group.first.name), \(count(group.count))"
    }

    /// The same in full words, for VoiceOver.
    static func spoken(_ episode: CalendarMonth.Coming) -> String {
        let number = episode.season.flatMap { season in episode.episode.map { tr("season \(season) episode \($0)") } }
        return [episode.name, number, name(episode)].compactMap { $0 }.joined(separator: ", ")
    }

    private static func name(_ episode: CalendarMonth.Coming) -> String? {
        if PlaybackSettings.hidesSpoilers, episode.episode != nil { return nil }
        guard let name = episode.episodeName?.trimmingCharacters(in: .whitespacesAndNewlines), !name.isEmpty else { return nil }
        // The number says as much.
        if let number = episode.episode, episode.season != nil, name.lowercased() == "episode \(number)" { return nil }
        return name
    }

    static func count(_ episodes: Int) -> String { tr("\(count: episodes) episodes") }
}
