import SwiftUI

/// A day's weekday, number and mark, as it stands in a week.
struct DayFace: View {
    let day: Date
    let isChosen: Bool
    let isToday: Bool
    let hasEpisodes: Bool
    /// The month on screen isn't this day's.
    let isOutside: Bool
    let calendar: Calendar
    var showsWeekday = true
    var showsMark = true
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityDifferentiateWithoutColor) private var needsShapes

    var body: some View {
        VStack(spacing: 4) {
            if showsWeekday { Text(CalendarWords.weekday(day, calendar)).lettering(13, .medium).foregroundStyle(colour(theme.text)) }
            // Otherwise only a colour says which day is today.
            Text(CalendarWords.number(day, calendar)).underline(isToday && needsShapes).lettering(showsWeekday ? 19 : 17, .bold)
                .foregroundStyle(colour(isToday ? theme.ink : theme.text))
            if showsMark {
                Circle().fill(!hasEpisodes ? Tone.black.opacity(0) : isChosen ? theme.onAccent : theme.ink).frame(width: 5, height: 5)
            }
        }
        .lineLimit(1)
        .minimumScaleFactor(0.6)
        // Seven have to fit beside each other. Holding one shows it large.
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
    }

    private func colour(_ usual: Tone) -> Tone { isChosen ? theme.onAccent : isOutside ? theme.muted : usual }
}

/// Behind the chosen day.
struct ChosenBack: View {
    @Environment(\.theme) private var theme

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: theme.smallCorner)
        shape.fill(theme.accent).overlay { if let edge = theme.edge { shape.strokeBorder(edge, lineWidth: 2) } }
    }
}

extension View {
    /// What VoiceOver says of a day, and what holding it shows with the largest text.
    func saysDay(_ day: Date, today: Date, episodes: Int, isChosen: Bool, _ calendar: Calendar) -> some View {
        let date = CalendarWords.date(day, calendar)
        return accessibilityLabel(day == today ? tr("Today, \(date)") : date)
            .accessibilityValue(episodes > 0 ? CalendarWords.count(episodes) : "")
            .accessibilityAddTraits(isChosen ? .isSelected : [])
            .accessibilityShowsLargeContentViewer { Text(date) }
    }
}

/// The weeks around a month, one at a time. A swipe moves on, also into the next month. The page makes it anew for each month.
struct WeekPager<Content: View>: View {
    @Binding var day: Date
    let calendar: Calendar
    /// Gets the week, the month that it stands for, and whether it is in view or beside that.
    @ViewBuilder let content: (Week, MonthOfYear, Bool) -> Content
    /// The week in view. A swipe changes it.
    @State private var shown: Date?
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    init(day: Binding<Date>, calendar: Calendar, @ViewBuilder content: @escaping (Week, MonthOfYear, Bool) -> Content) {
        (_day, self.calendar, self.content) = (day, calendar, content)
        _shown = State(initialValue: calendar.week(of: day.wrappedValue).id)
    }

    var body: some View {
        let month = MonthOfYear(day, calendar), weeks = calendar.weeksAround(month), now = weeks.firstIndex { $0.id == shown } ?? 0
        ScrollView(.horizontal) {
            HStack(alignment: .top, spacing: 0) {
                ForEach(Array(weeks.enumerated()), id: \.element.id) { place, week in
                    content(week, calendar.month(of: week, beside: month), abs(place - now) <= 1).containerRelativeFrame(.horizontal)
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.paging)
        // The position's first value doesn't move it before the weeks have a width, so this is where it starts.
        .defaultScrollAnchor(start(in: weeks))
        .scrollPosition(id: $shown)
        .scrollIndicators(.hidden)
        .onChange(of: shown) { _, shown in
            guard let shown, shown != calendar.week(of: day).id, let week = weeks.first(where: { $0.id == shown }),
                  calendar.month(of: week, beside: month) == month else { return }
            day = calendar.day(like: day, in: week, of: month)
        }
        // Another month brings other weeks, which mustn't happen under a finger.
        .modifier(AtRest(moves: shown) { leave(month, weeks) })
        .onChange(of: day) { _, day in
            let week = calendar.week(of: day).id
            if shown != week { withAnimation(reducesMotion ? nil : .easeOut(duration: 0.25)) { shown = week } }
        }
    }

    /// The first and the last of them are another month's.
    private func leave(_ month: MonthOfYear, _ weeks: [Week]) {
        guard let week = weeks.first(where: { $0.id == shown }) else { return }
        let other = calendar.month(of: week, beside: month)
        if other != month { day = calendar.day(like: day, in: week, of: other) }
    }

    /// The chosen day's week among the others: 0 is the first, 1 the last.
    private func start(in weeks: [Week]) -> UnitPoint {
        let id = calendar.week(of: day).id
        guard weeks.count > 1, let index = weeks.firstIndex(where: { $0.id == id }) else { return .leading }
        return UnitPoint(x: Double(index) / Double(weeks.count - 1), y: 0)
    }
}

/// Runs once a scroll view stands still.
private struct AtRest: ViewModifier {
    /// What moves with it, for systems that don't say when it rests.
    let moves: Date?
    let act: () -> Void

    func body(content: Content) -> some View {
        if #available(iOS 18, macOS 15, *) {
            content.onScrollPhaseChange { _, phase in if phase == .idle { act() } }
        } else {
            content.task(id: moves) {
                do { try await Task.sleep(for: .milliseconds(350)) } catch { return }
                act()
            }
        }
    }
}

/// The weeks of a month as rows of seven days.
struct WeekStrip: View {
    @Binding var day: Date
    let today: Date
    let found: ComingDays
    let calendar: Calendar
    @Environment(\.measures) private var measures

    var body: some View {
        WeekPager(day: $day, calendar: calendar) { week, month, _ in
            HStack(spacing: 0) { ForEach(week.days, id: \.self) { button($0, month) } }.padding(.horizontal, measures.margin - 6)
        }
    }

    private func button(_ day: Date, _ month: MonthOfYear) -> some View {
        let isChosen = day == self.day, episodes = found.on(day).count
        return Button { self.day = day } label: {
            DayFace(day: day, isChosen: isChosen, isToday: day == today, hasEpisodes: episodes > 0,
                    isOutside: MonthOfYear(day, calendar) != month, calendar: calendar)
                .frame(maxWidth: 48, minHeight: 68)
                .background { if isChosen { ChosenBack() } }
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(.press)
        .saysDay(day, today: today, episodes: episodes, isChosen: isChosen, calendar)
    }
}

/// The weeks in seven columns, with their episodes in them.
struct WeekColumns: View {
    @Binding var day: Date
    let today: Date
    let found: ComingDays
    let calendar: Calendar
    /// The page's.
    let width: Double
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let side = measures.margin - 8
        let picture = max(40, ((width - 2 * side - 6 * 8) / 7).rounded(.down) - 16)
        let size = CGSize(width: picture, height: (picture * 0.57).rounded())
        WeekPager(day: $day, calendar: calendar) { week, month, isNear in
            HStack(alignment: .top, spacing: 8) {
                // The others only hold the place, until a swipe brings them near.
                if isNear { ForEach(week.days, id: \.self) { column($0, month, size) } } else { Color.clear.frame(minHeight: 372) }
            }
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, side)
        }
    }

    private func column(_ day: Date, _ month: MonthOfYear, _ size: CGSize) -> some View {
        let isChosen = day == self.day, episodes = found.on(day)
        return VStack(alignment: .leading, spacing: 16) {
            Button { self.day = day } label: {
                DayFace(day: day, isChosen: isChosen, isToday: day == today, hasEpisodes: !episodes.isEmpty,
                        isOutside: MonthOfYear(day, calendar) != month, calendar: calendar, showsMark: false)
                    .padding(8)
                    .frame(minWidth: 48, minHeight: 58)
                    .background { if isChosen { ChosenBack() } }
            }
            .buttonStyle(.press)
            .saysDay(day, today: today, episodes: episodes.count, isChosen: isChosen, calendar)
            ForEach(ComingGroup.all(of: episodes)) { ComingCard(coming: $0, size: size) }
        }
        .padding(.horizontal, 8).padding(.vertical, 10)
        .frame(maxWidth: .infinity, minHeight: 372, maxHeight: .infinity, alignment: .topLeading)
        .background { if isChosen { RoundedRectangle(cornerRadius: theme.stillCorner).fill(theme.surface) } }
        .accessibilityElement(children: .contain)
    }
}
