import SwiftUI

/// When new episodes of the viewer's series come out: a week at the top, and what comes from the chosen day on.
struct CalendarPage: View {
    let isOnScreen: Bool

    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var today = Calendar.viewers.startOfDay(for: Date())
    /// The chosen day. The month on screen is the one it is in.
    @State private var day = Calendar.viewers.startOfDay(for: Date())
    /// The core has one month open. What it said about the others stays.
    @State private var kept: [MonthOfYear: CalendarMonth] = [:]
    /// Those it told about since the page came on screen.
    @State private var fresh: Set<MonthOfYear> = []
    /// What Home knew already, for as long as the core has no answer.
    @State private var remembered: [MonthOfYear: CalendarMonth] = [:]

    private struct Asked: Equatable {
        var isOnScreen: Bool
        var month: MonthOfYear
    }

    var body: some View {
        let calendar = Calendar.viewers, month = MonthOfYear(day, calendar)
        // One that is still on its way can have episodes already.
        let early = core.calendar.flatMap { kept[Self.month(of: $0)] == nil ? $0 : nil }
        let shown = kept[month] ?? early.flatMap { Self.month(of: $0) == month ? $0 : nil }
        let earlier = remembered.filter { kept[$0.key] == nil && (early.map(Self.month) != $0.key || early?.episodes.isEmpty == true) }
        let found = ComingDays(Array(kept.values) + [early].compactMap { $0 } + earlier.values, calendar)
        let isEmpty = found.between(month.first(calendar), month.moved(by: 1).first(calendar)).isEmpty
        // Seven columns need the room, and text that fits into them.
        let isWide = measures.kind == .wide && !textSize.isAccessibilitySize
        NamedPage(name: CalendarWords.month(month, today: today, calendar).asHeading, limit: isWide ? 1400 : 960) {
            CalendarButtons(day: $day, today: today, found: found, calendar: calendar, movesByWeek: isWide, isOnScreen: isOnScreen)
        } content: {
            if isWide {
                WeekColumns(day: $day, today: today, found: found, calendar: calendar, width: min(1400, measures.page)).id(month)
            } else {
                WeekStrip(day: $day, today: today, found: found, calendar: calendar).id(month)
            }
            if isEmpty {
                CalendarAnswer(state: shown?.state, month: CalendarWords.month(month, today: today, calendar), tryAgain: askAgain)
            }
            if !isEmpty, shown?.state == .failed { Remark(tr("The calendar didn’t load, so this is from earlier.")) }
            if !isEmpty || shown?.state == .ready || shown?.state == .empty {
                ComingList(day: day, today: today, found: found, calendar: calendar, isWide: isWide)
                next(month, calendar)
            }
        }
        .refreshesWithMark { await core.refreshAndWait { askAgain() } }
        .onChange(of: core.calendar, initial: true) { _, answer in if let answer { take(answer) } }
        .onChange(of: Asked(isOnScreen: isOnScreen, month: month), initial: true) { _, now in
            if now.isOnScreen {
                lookAtClock()
                if kept.isEmpty {
                    let known = ComingSoon.shared.known(library: core.saved, now: Date(), .viewers)
                    remembered = Dictionary(known.map { (Self.month(of: $0), $0) }) { first, _ in first }
                }
                open(now.month)
                // The core may have this month open already, and then nothing changes.
                if let answer = core.calendar, Self.month(of: answer) == now.month { take(answer) }
            } else {
                fresh = []
                core.send(.closeCalendar)
            }
        }
        .onChange(of: core.isOffline) { _, isOffline in
            if !isOffline, isOnScreen, shown == nil || shown?.state == .failed { askAgain() }
        }
        .onChange(of: Today.shared.start) { lookAtClock() }
    }

    private func next(_ month: MonthOfYear, _ calendar: Calendar) -> some View {
        let next = month.moved(by: 1)
        return Button(tr("Go to \(CalendarWords.month(next, today: today, calendar))")) { day = next.first(calendar) }
            .buttonStyle(.theme(.quiet, height: 48))
            .padding(.horizontal, measures.margin)
            .padding(.top, 6)
    }

    // MARK: Asking the core

    private static func month(of answer: CalendarMonth) -> MonthOfYear { MonthOfYear(year: answer.year, month: answer.month) }

    private func open(_ month: MonthOfYear) { core.send(.openCalendar(year: month.year, month: month.month)) }

    private func take(_ answer: CalendarMonth) {
        guard answer.state == .ready || answer.state == .empty else { return }
        let calendar = Calendar.viewers, month = Self.month(of: answer), now = MonthOfYear(day, calendar)
        kept[month] = answer
        fresh.insert(month)
        let this = MonthOfYear(today, calendar)
        if let first = kept[this], let second = kept[this.moved(by: 1)], fresh.isSuperset(of: [this, this.moved(by: 1)]) {
            ComingSoon.shared.take([first, second], library: core.saved)
        }
        guard isOnScreen, fresh.contains(now) else { return }
        // A week can reach into the next month, and so does the list. From the first week a swipe leads into the month before.
        let isFirst = calendar.weeks(of: now).first?.days.contains(day) == true
        let beside = [now.moved(by: 1)] + (isFirst ? [now.moved(by: -1)] : [])
        if let next = beside.first(where: { !fresh.contains($0) }) { open(next) }
    }

    private func askAgain() {
        let month = MonthOfYear(day, .viewers)
        fresh = []
        // The core keeps its answers for as long as the calendar is open.
        core.send(.closeCalendar)
        open(month)
    }

    /// The app can be open for days. Whoever was at today stays there.
    private func lookAtClock() {
        let calendar = Calendar.viewers, now = calendar.startOfDay(for: Date())
        // In another time zone the same day starts at another moment.
        let same = day == today ? now : calendar.startOfDay(for: day.addingTimeInterval(12 * 3600))
        if today != now { today = now }
        if day != same { day = same }
    }
}

/// In the place of episodes.
private struct CalendarAnswer: View {
    let state: LoadState?
    let month: String
    let tryAgain: () -> Void
    @Environment(\.isOffline) private var isOffline
    @Environment(\.measures) private var measures

    var body: some View {
        switch state {
        case .failed:
            Notice(icon: .cloud, title: isOffline ? tr("You’re offline") : tr("The calendar didn’t load"),
                   text: isOffline ? tr("Connect to the internet, then try again.") : tr("None of your add-ons said when new episodes come out.")) {
                Button("Try again", action: tryAgain).buttonStyle(.theme(.main, height: 50, fills: true))
            }
            .padding(.horizontal, measures.margin).padding(.top, 50)
        case .ready, .empty:
            Notice(icon: .calendar, title: tr("Nothing new in \(month)"), text: tr("New episodes of the series in your library show up here.")) {}
                .padding(.horizontal, measures.margin).padding(.vertical, 40)
        case nil, .waiting, .loading: ComingBlanks()
        }
    }
}
